use crate::domain::{BehaviorConfigDto, ProbeStage, ProxyMode};
use futures_util::StreamExt;
use reqwest::{Client, RequestBuilder, Response, Url};
use std::{net::IpAddr, time::Duration};
use tokio_util::sync::CancellationToken;

pub const ERROR_LIMIT: usize = 32 * 1024;
pub const BODY_LIMIT: usize = 8 * 1024 * 1024;
const LINE_LIMIT: usize = 512 * 1024;
const EVENT_LIMIT: usize = 2 * 1024 * 1024;

pub fn provider_url(s: &str) -> Result<Url, String> {
    let url = Url::parse(s.trim()).map_err(|_| "服务地址无效")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || has_credentials(&url)
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("服务地址必须是没有凭据、查询参数或片段的 HTTP(S) URL".into());
    }
    // 明文端点的例外只限指定的本机地址，代理绕过还覆盖其他回环 IP。
    if url.scheme() == "http"
        && !url
            .host_str()
            .is_some_and(|host| localhost_name(host) || matches!(host, "127.0.0.1" | "[::1]"))
    {
        return Err("远程服务地址必须使用 HTTPS".into());
    }
    Ok(url)
}
fn has_credentials(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some()
}
fn proxy_url(raw: &str) -> Result<Url, String> {
    let u = Url::parse(raw).map_err(|_| "代理地址无效")?;
    if !matches!(
        u.scheme(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) || u.host_str().is_none()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("代理地址无效".into());
    }
    Ok(u)
}
pub fn validate_proxy(b: &BehaviorConfigDto) -> Result<(), String> {
    if b.manual_proxy_url.is_empty() && b.proxy_mode != ProxyMode::Manual {
        return Ok(());
    }
    if has_credentials(&proxy_url(&b.manual_proxy_url)?) {
        return Err("代理地址不支持在 URL 中保存凭据".into());
    }
    Ok(())
}
pub fn export_proxy_url(raw: &str) -> String {
    let Ok(mut url) = proxy_url(raw) else {
        return String::new();
    };
    if !has_credentials(&url) {
        return raw.into();
    }
    if url.set_password(None).is_err() || url.set_username("").is_err() {
        return String::new();
    }
    url.into()
}
fn localhost_name(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost")
}
pub fn loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|s| {
        localhost_name(s)
            || s.trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| match ip {
                    IpAddr::V4(v) => v.is_loopback(),
                    IpAddr::V6(v) => {
                        v.is_loopback() || v.to_ipv4_mapped().is_some_and(|a| a.is_loopback())
                    }
                })
    })
}
#[derive(Clone)]
pub struct Transport {
    normal: Client,
    direct: Client,
}
impl Transport {
    pub fn new(b: &BehaviorConfigDto) -> Result<Self, String> {
        validate_proxy(b)?;
        let builder = || {
            Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(45))
                .redirect(reqwest::redirect::Policy::none())
        };
        let direct = builder()
            .no_proxy()
            .build()
            .map_err(|e| e.without_url().to_string())?;
        let normal = match b.proxy_mode {
            ProxyMode::Direct => direct.clone(),
            mode => {
                let mut bld = builder();
                if mode == ProxyMode::Manual {
                    bld = bld.no_proxy().proxy(
                        reqwest::Proxy::all(&b.manual_proxy_url).map_err(|_| "代理地址无效")?,
                    );
                }
                bld.build().map_err(|e| e.without_url().to_string())?
            }
        };
        Ok(Self { normal, direct })
    }
    pub fn client(&self, url: &Url) -> &Client {
        if loopback(url) {
            &self.direct
        } else {
            &self.normal
        }
    }
}

const ERROR_MESSAGE_LIMIT: usize = 200;

pub fn error_detail(v: &serde_json::Value, secret: Option<&str>) -> Option<String> {
    let raw = [
        v["error"]["message"].as_str(),
        v["error"].as_str(),
        v["message"].as_str(),
        v["detail"].as_str(),
        v[0]["error"]["message"].as_str(),
    ]
    .into_iter()
    .flatten()
    .find(|s| !s.trim().is_empty())?;
    let redacted = match secret.filter(|s| !s.is_empty()) {
        Some(key) => std::borrow::Cow::Owned(raw.replace(key, "•••")),
        None => std::borrow::Cow::Borrowed(raw),
    };
    let mut cleaned = String::with_capacity(redacted.len().min(ERROR_MESSAGE_LIMIT + 4));
    let mut count = 0;
    let mut pending_space = false;
    for ch in redacted.chars() {
        if ch.is_whitespace() || ch.is_control() {
            if count > 0 {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count >= ERROR_MESSAGE_LIMIT {
                cleaned.push('…');
                break;
            }
            cleaned.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= ERROR_MESSAGE_LIMIT {
            cleaned.push('…');
            break;
        }
        cleaned.push(ch);
        count += 1;
    }
    (!cleaned.is_empty()).then_some(cleaned)
}

#[derive(Debug, Clone)]
pub struct Failure {
    pub stage: ProbeStage,
    pub code: &'static str,
    pub message: String,
}
impl Failure {
    pub fn redact(mut self, secret: Option<&str>) -> Self {
        if let Some(key) = secret.filter(|s| !s.is_empty()) {
            self.message = self.message.replace(key, "•••");
        }
        self
    }
    pub fn config(msg: impl Into<String>) -> Self {
        Self {
            stage: ProbeStage::Config,
            code: "config",
            message: msg.into(),
        }
    }
    pub fn response(msg: impl Into<String>) -> Self {
        Self {
            stage: ProbeStage::Response,
            code: "response",
            message: msg.into(),
        }
    }
    pub fn cancelled() -> Self {
        Self {
            stage: ProbeStage::Network,
            code: "cancelled",
            message: "请求已取消".into(),
        }
    }
    fn network(e: reqwest::Error) -> Self {
        Self {
            stage: ProbeStage::Network,
            code: if e.is_timeout() { "timeout" } else { "network" },
            message: if e.is_timeout() {
                "连接或响应读取超时"
            } else {
                "网络请求失败"
            }
            .into(),
        }
    }
    fn http(status: u16, detail: &[u8], secret: Option<&str>) -> Self {
        let (stage, code) = match status {
            401 | 403 => (ProbeStage::Auth, "auth"),
            404 => (ProbeStage::Model, "model"),
            400 | 422
                if String::from_utf8_lossy(detail)
                    .to_ascii_lowercase()
                    .contains("model") =>
            {
                (ProbeStage::Model, "model")
            }
            429 => (ProbeStage::Response, "rate_limit"),
            _ => (ProbeStage::Response, "http"),
        };
        let summary = serde_json::from_slice::<serde_json::Value>(detail)
            .ok()
            .and_then(|v| error_detail(&v, secret));
        let message = match summary {
            Some(msg) => format!("服务返回 HTTP {status}（{code}）：{msg}"),
            None => format!("服务返回 HTTP {status}（{code}）"),
        };
        Self {
            stage,
            code,
            message,
        }
    }
}
pub async fn send(req: RequestBuilder, token: &CancellationToken) -> Result<Response, Failure> {
    send_with_secret(req, token, None).await
}
pub async fn send_with_secret(
    req: RequestBuilder,
    token: &CancellationToken,
    secret: Option<&str>,
) -> Result<Response, Failure> {
    let resp = tokio::select! {biased;_=token.cancelled()=>return Err(Failure::cancelled()),r=req.send()=>r.map_err(Failure::network)?};
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status().as_u16();
    let bytes = read_body(resp, token, ERROR_LIMIT, true).await?;
    Err(Failure::http(status, &bytes, secret))
}
pub async fn read_body(
    resp: Response,
    token: &CancellationToken,
    limit: usize,
    truncate: bool,
) -> Result<Vec<u8>, Failure> {
    let mut stream = resp.bytes_stream();
    let mut data = Vec::new();
    loop {
        let next = tokio::select! {biased;_=token.cancelled()=>return Err(Failure::cancelled()),c=stream.next()=>c};
        let Some(c) = next else { break };
        let c = c.map_err(Failure::network)?;
        let remaining = limit - data.len();
        if c.len() > remaining && !truncate {
            return Err(Failure::response("响应体超过上限"));
        }
        data.extend_from_slice(&c[..remaining.min(c.len())]);
        if truncate && data.len() == limit {
            break;
        }
    }
    Ok(data)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Format {
    Sse,
    Ndjson,
    Json,
}
pub struct Frame {
    pub event: String,
    pub data: String,
}
struct Framer {
    format: Format,
    line: Vec<u8>,
    swallow_lf: bool,
    data: String,
    event: String,
    first: bool,
}
impl Framer {
    fn new(format: Format) -> Self {
        Self {
            format,
            line: Vec::new(),
            swallow_lf: false,
            data: String::new(),
            event: String::new(),
            first: true,
        }
    }
    fn line(&mut self) -> Result<Option<Frame>, Failure> {
        let bytes = std::mem::take(&mut self.line);
        let s = std::str::from_utf8(&bytes).map_err(|_| Failure::response("响应包含无效 UTF-8"))?;
        let s = if std::mem::take(&mut self.first) {
            s.trim_start_matches('\u{feff}')
        } else {
            s
        };
        if self.format == Format::Ndjson {
            return Ok((!s.trim().is_empty()).then(|| Frame {
                data: s.into(),
                event: String::new(),
            }));
        }
        if s.is_empty() {
            let event = std::mem::take(&mut self.event);
            if self.data.is_empty() {
                return Ok(None);
            }
            self.data.pop();
            return Ok(Some(Frame {
                event,
                data: std::mem::take(&mut self.data),
            }));
        }
        let (field, value) = s.split_once(':').unwrap_or((s, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "data" => {
                if self.data.len() + value.len() + 1 > EVENT_LIMIT {
                    return Err(Failure::response("流事件超过上限"));
                }
                self.data.push_str(value);
                self.data.push('\n');
            }
            "event" => self.event = value.into(),
            _ => {}
        }
        Ok(None)
    }
    fn push(
        &mut self,
        bytes: &[u8],
        mut consume: impl FnMut(Frame) -> Result<bool, Failure>,
    ) -> Result<bool, Failure> {
        for &b in bytes {
            if std::mem::take(&mut self.swallow_lf) && b == b'\n' {
                continue;
            }
            if b == b'\r' || b == b'\n' {
                self.swallow_lf = b == b'\r';
                if let Some(f) = self.line()?
                    && consume(f)?
                {
                    return Ok(true);
                }
            } else {
                if self.line.len() >= LINE_LIMIT {
                    return Err(Failure::response("流单行超过上限"));
                }
                self.line.push(b);
            }
        }
        Ok(false)
    }
}
pub async fn frames(
    resp: Response,
    token: &CancellationToken,
    default: Format,
    mut consume: impl FnMut(Frame) -> Result<bool, Failure>,
) -> Result<(), Failure> {
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    let named_sse = mime == "text/event-stream";
    let format = match mime {
        "text/event-stream" => Format::Sse,
        "application/x-ndjson" | "application/ndjson" => Format::Ndjson,
        "application/json" => Format::Json,
        _ => default,
    };
    if format == Format::Json {
        let bytes = read_body(resp, token, BODY_LIMIT, false).await?;
        json_frame(bytes, &mut consume)?;
        return Ok(());
    }
    let mut stream = resp.bytes_stream();
    let mut parser = Framer::new(format);
    let mut total = 0;
    let mut sniff = format == Format::Sse && !named_sse;
    let mut json = false;
    let mut preamble = Vec::new();
    loop {
        let chunk = tokio::select! {biased;_=token.cancelled()=>return Err(Failure::cancelled()),r=stream.next()=>r};
        let Some(c) = chunk else { break };
        let c = c.map_err(Failure::network)?;
        total += c.len();
        if total > BODY_LIMIT {
            return Err(Failure::response("响应流超过上限"));
        }
        if sniff || json {
            preamble.extend_from_slice(&c);
            if json {
                continue;
            }
            let content = preamble
                .strip_prefix(&[0xef, 0xbb, 0xbf])
                .unwrap_or(&preamble);
            if [0xef, 0xbb, 0xbf].starts_with(content) {
                continue;
            }
            let Some(first) = content.iter().find(|b| !b.is_ascii_whitespace()) else {
                continue;
            };
            sniff = false;
            json = matches!(first, b'{' | b'[');
            if json {
                continue;
            }
            if parser.push(&preamble, &mut consume)? {
                return Ok(());
            }
            preamble.clear();
        } else if parser.push(&c, &mut consume)? {
            return Ok(());
        }
    }
    if json {
        json_frame(preamble, &mut consume)?;
    }
    if format == Format::Ndjson
        && !parser.line.is_empty()
        && let Some(f) = parser.line()?
    {
        consume(f)?;
    }
    Ok(())
}
fn json_frame(
    bytes: Vec<u8>,
    consume: &mut impl FnMut(Frame) -> Result<bool, Failure>,
) -> Result<(), Failure> {
    let data = String::from_utf8(bytes).map_err(|_| Failure::response("响应包含无效 UTF-8"))?;
    let data = if let Some(s) = data.strip_prefix('\u{feff}') {
        s.to_owned()
    } else {
        data
    };
    consume(Frame {
        event: "json".into(),
        data,
    })?;
    Ok(())
}
