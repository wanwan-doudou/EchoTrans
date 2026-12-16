use crate::{
    domain::*,
    engines::{self, Input, Picture},
    mt::Machine,
    transport::{self, ERROR_LIMIT, Failure, Transport},
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

pub(super) struct Request {
    pub(super) headers: String,
    pub(super) raw_body: String,
    pub(super) body: Value,
}
pub(super) async fn request(s: &mut TcpStream) -> Request {
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    let end = loop {
        if let Some(pos) = bytes.windows(4).position(|v| v == b"\r\n\r\n") {
            break pos + 4;
        }
        let n = s.read(&mut buf).await.unwrap();
        assert!(n > 0);
        bytes.extend_from_slice(&buf[..n]);
    };
    let headers = String::from_utf8(bytes[..end].to_vec()).unwrap();
    let size: usize = headers
        .lines()
        .filter_map(|s| s.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, v)| v.trim().parse().unwrap());
    while bytes.len() < end + size {
        let n = s.read(&mut buf).await.unwrap();
        assert!(n > 0);
        bytes.extend_from_slice(&buf[..n]);
    }
    let slice = &bytes[end..end + size];
    let raw_body = String::from_utf8_lossy(slice).into_owned();
    let body = if size == 0 {
        Value::Null
    } else {
        serde_json::from_slice(slice).unwrap_or(Value::Null)
    };
    Request {
        headers,
        raw_body,
        body,
    }
}
pub(super) async fn respond(s: &mut TcpStream, status: u16, mime: &str, body: &[u8]) {
    s.write_all(format!("HTTP/1.1 {status} Test\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();
}
async fn server(status: u16, mime: &str, body: String) -> (String, JoinHandle<Request>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let mime = mime.to_owned();
    let h = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let req = request(&mut s).await;
        if mime == "text/event-stream" && body.len() < 4096 {
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").await.unwrap();
            let mut wire = Vec::new();
            // HTTP 分块在每一个字节后结束，覆盖 UTF-8、事件字段和 CRLF 的所有切点。
            for b in body.bytes() {
                wire.extend_from_slice(b"1\r\n");
                wire.push(b);
                wire.extend_from_slice(b"\r\n");
            }
            wire.extend_from_slice(b"0\r\n\r\n");
            s.write_all(&wire).await.unwrap();
        } else {
            respond(&mut s, status, &mime, body.as_bytes()).await;
        }
        req
    });
    (url, h)
}
fn http() -> Transport {
    Transport::new(&BehaviorConfigDto {
        proxy_mode: ProxyMode::Direct,
        ..Default::default()
    })
    .unwrap()
}
fn input(protocol: ProtocolKind, base: String) -> Input {
    let provider = Provider {
        id: "id".into(),
        name: "Provider".into(),
        preset_id: "custom".into(),
        protocol,
        base_url: base,
        default_model: "toy".into(),
        temperature: 0.3,
        reasoning_effort: ReasoningEffort::None,
        enabled: true,
    };
    Input {
        provider,
        system: "system".into(),
        text: "  hello\nworld".into(),
        model: "toy".into(),
        secret: Some("only-test-token".into()),
        temperature: 0.3,
        reasoning_effort: ReasoningEffort::None,
        image: Some(Picture {
            mime: "image/png".into(),
            data: "AQID".into(),
        }),
    }
}
async fn output(input: &Input) -> Result<(String, String), Failure> {
    let (mut text, mut reasoning) = (String::new(), String::new());
    engines::generate(&http(), input, &CancellationToken::new(), false, |t, r| {
        text.push_str(t);
        reasoning.push_str(r);
    })
    .await?;
    Ok((text, reasoning))
}
fn sse(v: Value) -> String {
    format!("data: {v}\n\n")
}
#[tokio::test]
async fn multiline_sse_utf8_cr_lf_thinking_and_code_literals() {
    let mut stream = String::from(
        "\u{feff}: heartbeat\r\nid: 17\rretry: 1000\r\rdata: {\"choices\":\r\ndata: [{\"delta\":{\"reasoning_content\":\"原生\"}}]}\r\n\r\n",
    );
    for s in [
        "<th",
        "ink>思",
        "考</th",
        "ink>  正文\n",
        "`",
        "``rust\n<th",
        "ink>字面</think>\n``",
        "`",
    ] {
        stream.push_str(&sse(json!({"choices":[{"delta":{"content":s}}]})));
    }
    stream.push_str("data: [DONE]\r\r");
    let (url, server) = server(200, "text/event-stream", stream).await;
    let input = input(
        ProtocolKind::OpenaiChat,
        format!("{url}/v1/chat/completions"),
    );
    assert_eq!(
        output(&input).await.unwrap(),
        (
            "  正文\n```rust\n<think>字面</think>\n```".into(),
            "原生思考".into()
        )
    );
    let req = server.await.unwrap();
    assert!(req.headers.starts_with("POST /v1/chat/completions "));
    assert!(
        req.headers
            .to_lowercase()
            .contains("authorization: bearer only-test-token")
    );
    assert_eq!(
        req.body["messages"][1]["content"][1]["image_url"]["url"],
        "data:image/png;base64,AQID"
    );
}
#[tokio::test]
async fn responses_reasoning_completion_fallback_and_failure() {
    let stream = sse(json!({"type":"response.reasoning_summary_text.delta","delta":"why"}))
        + &sse(json!({"type":"response.output_text.delta","delta":"answer"}))
        + &sse(
            json!({"type":"response.completed","response":{"output":[{"content":[{"type":"output_text","text":"answer"}]}]}}),
        );
    let (url, h) = server(200, "text/event-stream", stream).await;
    assert_eq!(
        output(&input(ProtocolKind::OpenaiResponses, url))
            .await
            .unwrap(),
        ("answer".into(), "why".into())
    );
    let req = h.await.unwrap();
    assert!(req.headers.starts_with("POST /responses "));
    assert_eq!(req.body["input"][0]["content"][1]["type"], "input_image");
    for kind in ["response.failed", "response.incomplete"] {
        let (url, h) = server(200, "text/event-stream", sse(json!({"type":kind}))).await;
        assert!(
            output(&input(ProtocolKind::OpenaiResponses, url))
                .await
                .is_err()
        );
        h.await.unwrap();
    }
}
#[tokio::test]
async fn anthropic_sse_headers_thinking_and_vision() {
    let stream = sse(
        json!({"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"think"}}),
    ) + &sse(
        json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"yes"}}),
    ) + &sse(json!({"type":"message_stop"}));
    let (url, h) = server(200, "text/event-stream", stream).await;
    assert_eq!(
        output(&input(ProtocolKind::Anthropic, url)).await.unwrap(),
        ("yes".into(), "think".into())
    );
    let r = h.await.unwrap();
    let headers = r.headers.to_ascii_lowercase();
    assert!(headers.starts_with("post /v1/messages "));
    assert!(headers.contains("x-api-key: only-test-token"));
    assert!(headers.contains("anthropic-version: 2023-06-01"));
    assert_eq!(
        r.body["messages"][0]["content"][1]["source"]["data"],
        "AQID"
    );
}
#[tokio::test]
async fn gemini_sse_auth_thought_and_inline_image() {
    let stream = sse(
        json!({"candidates":[{"content":{"parts":[{"thought":true,"text":"reason"},{"text":"translation"}]},"finishReason":"STOP"}]}),
    );
    let (url, h) = server(200, "text/event-stream", stream).await;
    assert_eq!(
        output(&input(ProtocolKind::Gemini, url)).await.unwrap(),
        ("translation".into(), "reason".into())
    );
    let r = h.await.unwrap();
    assert!(
        r.headers
            .starts_with("POST /v1beta/models/toy:streamGenerateContent?alt=sse ")
    );
    assert!(
        r.headers
            .to_lowercase()
            .contains("x-goog-api-key: only-test-token")
    );
    assert_eq!(
        r.body["contents"][0]["parts"][1]["inline_data"]["data"],
        "AQID"
    );
}
#[tokio::test]
async fn ollama_ndjson_thinking_images_and_unterminated_last_line() {
    let stream = format!(
        "{}\r\n{}",
        json!({"message":{"thinking":"thought","content":"成"},"done":false}),
        json!({"message":{"content":"功"},"done":true})
    );
    let (url, h) = server(200, "application/x-ndjson", stream).await;
    assert_eq!(
        output(&input(ProtocolKind::Ollama, url)).await.unwrap(),
        ("成功".into(), "thought".into())
    );
    let r = h.await.unwrap();
    assert!(r.headers.starts_with("POST /api/chat "));
    assert_eq!(r.body["messages"][1]["images"][0], "AQID");
}
#[tokio::test]
async fn non_stream_json_all_protocols_and_model_lists() {
    use ProtocolKind::*;
    for (protocol, body) in [
        (
            OpenaiChat,
            json!({"choices":[{"message":{"content":"ok"}}]}),
        ),
        (
            OpenaiResponses,
            json!({"output":[{"content":[{"type":"output_text","text":"ok"}]}]}),
        ),
        (
            Anthropic,
            json!({"type":"message","content":[{"type":"text","text":"ok"}]}),
        ),
        (
            Gemini,
            json!({"candidates":[{"content":{"parts":[{"text":"ok"}]}}]}),
        ),
        (Ollama, json!({"message":{"content":"ok"},"done":true})),
    ] {
        let (url, h) = server(200, "application/json", body.to_string()).await;
        assert_eq!(output(&input(protocol, url)).await.unwrap().0, "ok");
        h.await.unwrap();
        let (path, body) = match protocol {
            Gemini => ("/v1beta/models", json!({"models":[{"name":"models/toy"}]})),
            Ollama => ("/api/tags", json!({"models":[{"name":"toy"}]})),
            Anthropic => ("/v1/models", json!({"data":[{"id":"toy"}]})),
            _ => ("/models", json!({"data":[{"id":"toy"}]})),
        };
        let (url, h) = server(200, "application/json", body.to_string()).await;
        assert_eq!(
            engines::models(&http(), &input(protocol, url).provider, None)
                .await
                .unwrap(),
            ["toy"]
        );
        assert!(
            h.await
                .unwrap()
                .headers
                .starts_with(&format!("GET {path} "))
        );
    }
}
#[tokio::test]
async fn cancellation_is_observed_as_a_closed_tcp_connection() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let (read_tx, read_rx) = oneshot::channel();
    let (ready_tx, ready_rx) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        request(&mut s).await;
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n").await.unwrap();
        let data = sse(json!({"choices":[{"delta":{"content":"first"}}]}));
        s.write_all(format!("{:x}\r\n{data}\r\n", data.len()).as_bytes())
            .await
            .unwrap();
        ready_tx.send(()).unwrap();
        let mut b = [0];
        let closed = matches!(s.read(&mut b).await, Ok(0) | Err(_));
        read_tx.send(closed).unwrap();
    });
    let token = CancellationToken::new();
    let stop = token.clone();
    let (delta_tx, delta_rx) = oneshot::channel();
    let task = tokio::spawn(async move {
        let mut tx = Some(delta_tx);
        engines::generate(
            &http(),
            &input(ProtocolKind::OpenaiChat, url),
            &stop,
            false,
            |_, _| {
                if let Some(t) = tx.take() {
                    t.send(()).unwrap();
                }
            },
        )
        .await
    });
    timeout(Duration::from_secs(5), ready_rx)
        .await
        .unwrap()
        .unwrap();
    timeout(Duration::from_secs(5), delta_rx)
        .await
        .unwrap()
        .unwrap();
    token.cancel();
    assert_eq!(
        timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err()
            .code,
        "cancelled"
    );
    assert!(
        timeout(Duration::from_secs(5), read_rx)
            .await
            .unwrap()
            .unwrap()
    );
    server.await.unwrap();
}
#[tokio::test]
async fn error_body_cap_returns_before_the_server_closes() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let h = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        request(&mut s).await;
        s.write_all(b"HTTP/1.1 429 Slow Down\r\nContent-Length: 3200000\r\n\r\n")
            .await
            .unwrap();
        s.write_all(&vec![b'x'; ERROR_LIMIT]).await.unwrap();
        let mut b = [0];
        s.read(&mut b).await
    });
    let e = timeout(
        Duration::from_secs(5),
        output(&input(ProtocolKind::OpenaiChat, url)),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(e.code, "rate_limit");
    assert!(!e.message.contains("xxx"));
    assert!(matches!(
        timeout(Duration::from_secs(5), h).await.unwrap().unwrap(),
        Ok(0) | Err(_)
    ));
}
#[tokio::test]
async fn provider_probe_classifies_all_stages_and_redacts_echoed_key() {
    for (status, body, stage) in [
        (401, "denied", ProbeStage::Auth),
        (404, "model not found", ProbeStage::Model),
        (400, "unknown model", ProbeStage::Model),
        (429, "slow", ProbeStage::Response),
        (200, "{}", ProbeStage::Response),
        (
            200,
            r#"{"choices":[{"message":{"content":"ok only-test-token"}}]}"#,
            ProbeStage::Ok,
        ),
    ] {
        let (url, h) = server(status, "application/json", body.into()).await;
        let i = input(ProtocolKind::OpenaiChat, url);
        let p = engines::probe(
            &http(),
            i.provider,
            Ok(i.secret),
            Some("draft-model".into()),
            Instant::now(),
        )
        .await;
        assert_eq!(p.stage, stage);
        assert_eq!(p.ok, stage == ProbeStage::Ok);
        assert!(
            !p.sample_output
                .unwrap_or_default()
                .contains("only-test-token")
        );
        assert_eq!(h.await.unwrap().body["model"], "draft-model");
    }
    let i = input(ProtocolKind::OpenaiChat, "broken URL".into());
    assert_eq!(
        engines::probe(&http(), i.provider, Ok(None), None, Instant::now())
            .await
            .stage,
        ProbeStage::Config
    );
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    let i = input(ProtocolKind::OpenaiChat, url);
    assert_eq!(
        engines::probe(&http(), i.provider, Ok(None), None, Instant::now())
            .await
            .stage,
        ProbeStage::Network
    );
}
#[tokio::test]
async fn malformed_and_unfinished_streams_are_failures() {
    for body in [
        "data: {invalid}\n\n".to_owned(),
        sse(json!({"choices":[{"delta":{"content":"partial"}}]})),
        format!("data: {}\n\n", "x".repeat(513 * 1024)),
    ] {
        let (url, h) = server(200, "text/event-stream", body).await;
        assert!(output(&input(ProtocolKind::OpenaiChat, url)).await.is_err());
        h.await.unwrap();
    }
}
#[tokio::test]
async fn edge_direct_translatetext_batches_and_restores_layout() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let google_hits = Arc::new(AtomicUsize::new(0));
    let gh = google_hits.clone();
    let h = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut s, _) = l.accept().await.unwrap();
            let req = request(&mut s).await;
            if req.headers.starts_with("POST /google") {
                gh.fetch_add(1, Ordering::SeqCst);
                respond(&mut s, 500, "text/plain", b"unexpected").await;
            } else {
                assert!(req.headers.starts_with("POST /edge?to=zh-Hant "));
                assert_eq!(req.body, json!(["one", "two"]));
                respond(
                    &mut s,
                    200,
                    "application/json",
                    br#"[{"translations":[{"text":"ONE"}]},{"translations":[{"text":"TWO"}]}]"#,
                )
                .await;
            }
        }
    });
    let machine = Machine::new(
        format!("{url}/edge").parse().unwrap(),
        format!("{url}/google").parse().unwrap(),
    );
    let client = http();
    let token = CancellationToken::new();
    let translate = || {
        machine.translate(
            &client,
            "\t one  \r\n  \r\n  two\n",
            LanguageCode::ZhTw,
            &token,
        )
    };
    let (a, b) = tokio::join!(translate(), translate());
    let a = a.unwrap();
    let b = b.unwrap();
    assert_eq!(a.text, "\t ONE  \r\n  \r\n  TWO\n");
    assert_eq!(a.label, "微软翻译");
    assert_eq!(b.text, "\t ONE  \r\n  \r\n  TWO\n");
    h.await.unwrap();
    assert_eq!(google_hits.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn edge_failure_falls_back_to_google_gtx_and_preserves_layout() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let h = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut s, _) = l.accept().await.unwrap();
            let req = request(&mut s).await;
            if req.headers.starts_with("POST /edge?to=zh-Hans ") {
                respond(&mut s, 404, "text/plain", b"not found").await;
            } else {
                assert!(req.headers.starts_with("POST /google?tl=zh-CN "));
                assert!(
                    req.headers
                        .to_ascii_lowercase()
                        .contains("application/x-www-form-urlencoded")
                );
                assert_eq!(req.raw_body, "q=one%0Atwo");
                respond(
                    &mut s,
                    200,
                    "application/json",
                    r#"[[["一\n","one\n",null,null,10],["二","two",null,null,10]],null,"en"]"#
                        .as_bytes(),
                )
                .await;
            }
        }
    });
    let machine = Machine::new(
        format!("{url}/edge").parse().unwrap(),
        format!("{url}/google").parse().unwrap(),
    );
    let out = machine
        .translate(
            &http(),
            "\t one  \r\n  \r\n  two\n",
            LanguageCode::ZhCn,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out.text, "\t 一  \r\n  \r\n  二\n");
    assert_eq!(out.label, "Google 翻译");
    h.await.unwrap();

    // 取消状态绝不触发 Google 兜底请求。
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let err = machine
        .translate(&http(), "hello", LanguageCode::ZhCn, &cancelled)
        .await
        .unwrap_err();
    assert_eq!(err.code, "cancelled");
}
#[test]
fn provider_plain_http_is_limited_to_the_explicit_local_hosts() {
    for host in [
        "localhost",
        "a.localhost",
        "APP.LOCALHOST.",
        "127.0.0.1",
        "[::1]",
    ] {
        assert!(
            transport::provider_url(&format!("http://{host}:8080/v1")).is_ok(),
            "{host}"
        );
    }
    for host in [
        "provider.example",
        "localhost.example",
        "192.168.1.2",
        "127.0.0.2",
        "[::ffff:127.0.0.1]",
    ] {
        assert!(
            transport::provider_url(&format!("http://{host}/v1")).is_err(),
            "{host}"
        );
        assert!(
            transport::provider_url(&format!("https://{host}/v1")).is_ok(),
            "{host}"
        );
    }
}

#[tokio::test]
async fn generation_draft_probe_and_models_reject_remote_http_before_sending() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http = Transport::new(&BehaviorConfigDto {
        proxy_mode: ProxyMode::Manual,
        manual_proxy_url: format!("http://{}", proxy.local_addr().unwrap()),
        ..Default::default()
    })
    .unwrap();
    let i = input(
        ProtocolKind::OpenaiChat,
        "http://provider.example.invalid/v1".into(),
    );
    let verify = async {
        let err = engines::generate(&http, &i, &CancellationToken::new(), false, |_, _| {})
            .await
            .unwrap_err();
        assert_eq!(err.stage, ProbeStage::Config);
        let probe = engines::probe(
            &http,
            i.provider.clone(),
            Ok(i.secret.clone()),
            None,
            Instant::now(),
        )
        .await;
        assert_eq!(probe.stage, ProbeStage::Config);
        assert_eq!(
            engines::models(&http, &i.provider, i.secret)
                .await
                .unwrap_err()
                .stage,
            ProbeStage::Config
        );
    };
    tokio::select! {
        () = verify => {},
        _ = proxy.accept() => panic!("未通过 HTTPS 校验的请求到达了代理"),
    }
}

#[tokio::test]
async fn manual_proxy_skips_loopback() {
    let cfg = BehaviorConfigDto {
        proxy_mode: ProxyMode::Manual,
        manual_proxy_url: "http://127.0.0.1:1".into(),
        ..Default::default()
    };
    let http = Transport::new(&cfg).unwrap();
    let (url, h) = server(200, "application/json", "{}".into()).await;
    let url: reqwest::Url = url.parse().unwrap();
    let req = http.client(&url).get(url);
    transport::send(req, &CancellationToken::new())
        .await
        .unwrap();
    h.await.unwrap();
}

#[tokio::test]
async fn json_without_content_type_and_secrets_split_over_deltas() {
    let (url, h) = server(
        200,
        "text/plain",
        r#"  {"choices":[{"message":{"content":"OK"}}]}"#.into(),
    )
    .await;
    assert_eq!(
        output(&input(ProtocolKind::OpenaiChat, url))
            .await
            .unwrap()
            .0,
        "OK"
    );
    h.await.unwrap();
    let frames = sse(
        json!({"choices":[{"delta":{"content":"echo only-","reasoning_content":"only-test-"}}]}),
    ) + &sse(
        json!({"choices":[{"delta":{"content":"test-token!","reasoning_content":"token"}}]}),
    ) + "data: [DONE]\n\n";
    let (url, h) = server(200, "text/event-stream", frames).await;
    assert_eq!(
        output(&input(ProtocolKind::OpenaiChat, url)).await.unwrap(),
        ("echo •••!".into(), "•••".into())
    );
    h.await.unwrap();
}

#[tokio::test]
async fn indented_code_inline_code_and_fenced_delimiters_stay_literal() {
    let literal = String::from(
        "    <think>indented</think>\n`<think>inline</think>`\n~~~\na literal ~~~ on a line <think>fenced</think>\n~~~\n",
    );
    let body = sse(
        json!({"choices":[{"delta":{"content":literal.clone()+"<think>private</think>done"}}]}),
    ) + "data: [DONE]\n\n";
    let (url, h) = server(200, "text/event-stream", body).await;
    assert_eq!(
        output(&input(ProtocolKind::OpenaiChat, url)).await.unwrap(),
        (literal + "done", "private".into())
    );
    h.await.unwrap();
}

#[test]
fn proxy_bypass_includes_ipv4_ipv6_and_localhost_subdomains() {
    for (host, expected) in [
        ("localhost", true),
        ("app.localhost.", true),
        ("127.20.30.40", true),
        ("[::1]", true),
        ("[::ffff:127.0.0.1]", true),
        ("localhost.example.org", false),
    ] {
        assert_eq!(
            transport::loopback(&format!("http://{host}/").parse().unwrap()),
            expected,
            "{host}"
        );
    }
}

#[tokio::test]
async fn upstream_json_error_messages_are_surfaced_truncated_and_redacted() {
    let (url, h) = server(
        400,
        "application/json",
        json!({"error":{"message":"Unsupported value: 'none' is not supported with 'gpt-6.1-sol'"}})
            .to_string(),
    )
    .await;
    let err = output(&input(ProtocolKind::OpenaiChat, url))
        .await
        .unwrap_err();
    assert_eq!(err.stage, ProbeStage::Response);
    assert!(
        err.message
            .contains("Unsupported value: 'none' is not supported with 'gpt-6.1-sol'")
    );
    h.await.unwrap();

    let long_echo = format!("{}only-test-token trailing", "a".repeat(195));
    let (url, h) = server(
        401,
        "application/json",
        json!({"error":{"message":long_echo}}).to_string(),
    )
    .await;
    let err = output(&input(ProtocolKind::OpenaiChat, url))
        .await
        .unwrap_err();
    assert_eq!(err.stage, ProbeStage::Auth);
    assert!(!err.message.contains("only-test-token"));
    assert!(!err.message.contains("only-"));
    assert!(err.message.contains("•••"));
    assert!(err.message.ends_with('…'));
    h.await.unwrap();

    let (url, h) = server(
        404,
        "text/html",
        "<html><body><h1>404 Not Found</h1></body></html>".into(),
    )
    .await;
    let err = output(&input(ProtocolKind::OpenaiChat, url))
        .await
        .unwrap_err();
    assert_eq!(err.stage, ProbeStage::Model);
    assert_eq!(err.message, "服务返回 HTTP 404（model）");
    h.await.unwrap();

    let (url, h) = server(
        200,
        "text/event-stream",
        sse(json!({"error":{"message":"quota exceeded for only-test-token"}})),
    )
    .await;
    let err = output(&input(ProtocolKind::OpenaiChat, url))
        .await
        .unwrap_err();
    assert!(err.message.contains("quota exceeded for •••"));
    assert!(!err.message.contains("only-test-token"));
    h.await.unwrap();
}
