use super::{
    TestDir,
    http::{request, respond},
};
use crate::{
    domain::*,
    mt::Machine,
    orchestrator::Surface,
    service::{Service, TextRequest},
};
use serde_json::json;
use std::time::Duration;
use tokio::{net::TcpListener, sync::oneshot, time::timeout};

fn text(bypass: bool) -> TextRequest {
    TextRequest {
        text: "\t 実験の説明書\n".into(),
        target: Some(LanguageCode::Fr),
        scenario: None,
        bypass,
        kind: SourceKind::Workbench,
    }
}
fn configure(svc: &Service, url: &str, machine: bool) {
    let mut core = svc.lock().unwrap();
    let mut c = core.config.current.clone();
    let p = &mut c.providers[0];
    p.base_url = url.into();
    p.default_model = "local".into();
    c.routing.text_provider_id = Some(p.id.clone());
    c.routing.enable_machine = machine;
    core.config.commit(c, false).unwrap();
}
async fn run(svc: &Service, bypass: bool) -> TranslationSnapshotDto {
    let (job, _) = svc.submit(Surface::Settings, text(bypass)).unwrap();
    timeout(Duration::from_secs(5), svc.execute(job))
        .await
        .unwrap();
    svc.lock()
        .unwrap()
        .sessions
        .settings
        .snapshot
        .clone()
        .unwrap()
}
#[tokio::test]
async fn scheduler_cache_bypass_partial_stream_and_private_mode() {
    let dir = TestDir::new();
    let svc = Service::open(dir.path()).unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    configure(&svc, &url, false);
    let server = tokio::spawn(async move {
        for answer in ["first", "broken", "new", "private"] {
            let (mut s, _) = l.accept().await.unwrap();
            let req = request(&mut s).await;
            assert_eq!(req.body["messages"][1]["content"], "\t 実験の説明書\n");
            assert!(
                req.body["messages"][0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("fr")
            );
            if answer == "broken" {
                respond(
                    &mut s,
                    200,
                    "text/event-stream",
                    b"data: {\"choices\":[{\"delta\":{\"content\":\"incomplete\"}}]}\n\n",
                )
                .await;
            } else {
                respond(
                    &mut s,
                    200,
                    "application/json",
                    json!({"choices":[{"message":{"content":answer}}]})
                        .to_string()
                        .as_bytes(),
                )
                .await;
            }
        }
    });
    let first = run(&svc, false).await;
    assert_eq!(first.status, RequestStatus::Succeeded);
    assert!(first.history_id.is_some());
    assert_eq!(first.detected_lang, LanguageCode::Ja);
    let hit = run(&svc, false).await;
    assert!(hit.lanes.ai.from_cache);
    assert_eq!(hit.lanes.ai.text, "first");
    assert_eq!(svc.storage.counts().unwrap(), (2, 1));
    assert_eq!(run(&svc, true).await.status, RequestStatus::Failed);
    assert_eq!(run(&svc, false).await.lanes.ai.text, "first");
    let new = run(&svc, true).await;
    assert!(!new.lanes.ai.from_cache);
    assert_eq!(new.lanes.ai.text, "new");
    let counts = svc.storage.counts().unwrap();
    {
        let mut c = svc.lock().unwrap();
        let old = c.config.current.clone();
        let mut next = old.clone();
        next.behavior.incognito = true;
        c.config.commit(next, false).unwrap();
        svc.sync_config(&mut c, &old).unwrap();
    }
    let private = run(&svc, false).await;
    assert!(private.incognito && private.history_id.is_none());
    assert!(!private.lanes.ai.from_cache);
    assert_eq!(private.lanes.ai.text, "private");
    assert_eq!(svc.storage.counts().unwrap(), counts);
    server.await.unwrap();
}
#[tokio::test]
async fn damaged_or_future_settings_send_neither_mt_nor_ai() {
    for raw in ["broken", r#"{"schema_version":3}"#] {
        let d = TestDir::new();
        std::fs::write(d.path().join("config.json"), raw).unwrap();
        let mut svc = Service::open(d.path()).unwrap();
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        svc.machine = Machine::new(
            format!("{url}/auth").parse().unwrap(),
            format!("{url}/mt").parse().unwrap(),
        );
        configure(&svc, &url, true);
        let snap = run(&svc, false).await;
        assert_eq!(snap.status, RequestStatus::Failed);
        assert_eq!(snap.lanes.machine.unwrap().status, LaneStatus::Failed);
        assert!(
            timeout(Duration::from_millis(50), l.accept())
                .await
                .is_err()
        );
        assert_eq!(svc.storage.counts().unwrap(), (0, 0));
    }
}
#[tokio::test]
async fn running_request_respects_clear_history_and_both_engines_use_same_target() {
    let d = TestDir::new();
    let mut svc = Service::open(d.path()).unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    configure(&svc, &url, true);
    svc.machine = Machine::new(
        format!("{url}/auth").parse().unwrap(),
        format!("{url}/mt").parse().unwrap(),
    );
    let svc = std::sync::Arc::new(svc);
    let (incoming, ready) = oneshot::channel();
    let (resume, go) = oneshot::channel();
    let server = tokio::spawn(async move {
        let mut incoming = Some(incoming);
        let mut go = Some(go);
        let mut joins = Vec::new();
        for _ in 0..3 {
            let (mut s, _) = l.accept().await.unwrap();
            let req = request(&mut s).await;
            if req.headers.starts_with("GET /auth") {
                respond(&mut s, 200, "text/plain", b"fixture-jwt").await;
            } else if req.headers.starts_with("POST /mt?to=fr ") {
                respond(
                    &mut s,
                    200,
                    "application/json",
                    br#"[{"translations":[{"text":"MT"}]}]"#,
                )
                .await;
            } else {
                assert!(req.headers.starts_with("POST /chat/completions "));
                assert!(
                    req.body["messages"][0]["content"]
                        .as_str()
                        .unwrap()
                        .contains("fr")
                );
                incoming.take().unwrap().send(()).unwrap();
                let gate = go.take().unwrap();
                joins.push(tokio::spawn(async move {
                    gate.await.unwrap();
                    respond(
                        &mut s,
                        200,
                        "application/json",
                        br#"{"choices":[{"message":{"content":"AI"}}]}"#,
                    )
                    .await;
                }));
            }
        }
        for j in joins {
            j.await.unwrap();
        }
    });
    let run_service = svc.clone();
    let task = tokio::spawn(async move { run(&run_service, false).await });
    timeout(Duration::from_secs(5), ready)
        .await
        .unwrap()
        .unwrap();
    svc.storage.clear(true).unwrap();
    resume.send(()).unwrap();
    let snap = task.await.unwrap();
    assert_eq!(snap.status, RequestStatus::Succeeded);
    assert_eq!(snap.target_lang, LanguageCode::Fr);
    assert_eq!(snap.lanes.machine.unwrap().text, "\t MT\n");
    assert!(snap.history_id.is_none());
    assert_eq!(svc.storage.counts().unwrap(), (0, 0));
    server.await.unwrap();
}

#[tokio::test]
async fn superseding_a_live_request_closes_its_socket_and_rejects_late_results() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let d = TestDir::new();
    let svc = std::sync::Arc::new(Service::open(d.path()).unwrap());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    configure(&svc, &format!("http://{}", l.local_addr().unwrap()), false);
    let (delta, mut observed) = tokio::sync::mpsc::unbounded_channel();
    {
        let mut c = svc.lock().unwrap();
        let prefs = c.config.preferences();
        c.sessions.popup.attach(
            Box::new(move |e| {
                if matches!(e.payload, SessionEventPayload::LaneDelta { .. }) {
                    delta.send(()).unwrap();
                }
                true
            }),
            prefs,
        );
    }
    let server = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        request(&mut s).await;
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n").await.unwrap();
        let mut b = [0];
        s.read(&mut b).await
    });
    let (job, _) = svc.submit(Surface::Popup, text(false)).unwrap();
    let runner = svc.clone();
    let task = tokio::spawn(async move {
        runner.execute(job).await;
    });
    timeout(Duration::from_secs(5), observed.recv())
        .await
        .unwrap()
        .unwrap();
    let mut next = text(false);
    next.text = "next".into();
    let (_queued, _) = svc.submit(Surface::Popup, next).unwrap();
    assert!(matches!(
        timeout(Duration::from_secs(5), server)
            .await
            .unwrap()
            .unwrap(),
        Ok(0) | Err(_)
    ));
    task.await.unwrap();
    let mut c = svc.lock().unwrap();
    let snap = c.sessions.popup.snapshot.as_ref().unwrap();
    assert_eq!(snap.source_text, "next");
    assert!(snap.lanes.ai.text.is_empty());
    c.sessions.popup.cancel(None, None);
    assert_eq!(svc.storage.counts().unwrap(), (0, 0));
}

#[tokio::test]
async fn deleting_the_vision_provider_during_capture_sends_no_image_to_the_text_endpoint() {
    let dir = TestDir::new();
    let svc = Service::open(dir.path()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    configure(&svc, &url, false);
    {
        let mut core = svc.lock().unwrap();
        let mut cfg = core.config.current.clone();
        let vision = cfg.providers.iter_mut().find(|p| p.id == "ollama").unwrap();
        vision.base_url = url;
        cfg.routing.vision_provider_id = Some(vision.id.clone());
        core.config.commit(cfg, false).unwrap();
    }
    let (ticket, _) = svc.reserve(Surface::Popup, None, None, true).unwrap();
    svc.lock()
        .unwrap()
        .config
        .delete_provider("ollama")
        .unwrap();
    let job = svc
        .submit_picture(
            Surface::Popup,
            &ticket,
            crate::engines::Picture {
                mime: "image/png".into(),
                data: "AQID".into(),
            },
            "data:image/jpeg;base64,fixture".into(),
            None,
            false,
        )
        .unwrap()
        .unwrap();
    tokio::select! {
        result = timeout(Duration::from_secs(5), svc.execute(job)) => result.unwrap(),
        _ = listener.accept() => panic!("停用视觉后仍然发出了图片请求"),
    }
    let core = svc.lock().unwrap();
    let snap = core.sessions.popup.snapshot.as_ref().unwrap();
    assert_eq!(snap.status, RequestStatus::Failed);
    assert_eq!(snap.lanes.ai.error_code.as_deref(), Some("config"));
    assert_eq!(snap.lanes.ai.label, "未配置模型");
    assert_eq!(svc.storage.counts().unwrap(), (0, 0));
}

#[tokio::test]
async fn image_submission_uses_the_current_route_for_requests_labels_history_and_cache_bypass() {
    use crate::engines::Picture;
    let d = TestDir::new();
    let svc = Service::open(d.path()).unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    configure(&svc, &url, false);
    let server = tokio::spawn(async move {
        for answer in ["  Hello", "  Updated"] {
            let (mut s, _) = l.accept().await.unwrap();
            let req = request(&mut s).await;
            assert_eq!(req.body["model"], "vision-current");
            assert_eq!(
                req.body["messages"][1]["content"][1]["image_url"]["url"],
                "data:image/png;base64,AQID"
            );
            let mut stream = String::new();
            for t in ["[[sou", "rce:zh-", "CN]]\r\n", answer] {
                stream.push_str(&format!(
                    "data: {}\n\n",
                    json!({"choices":[{"delta":{"content":t}}]})
                ));
            }
            stream.push_str("data: [DONE]\n\n");
            respond(&mut s, 200, "text/event-stream", stream.as_bytes()).await;
        }
    });
    for (index, (bypass, cached, answer)) in [
        (false, false, "  Hello"),
        (false, true, "  Hello"),
        (true, false, "  Updated"),
        (false, true, "  Updated"),
    ]
    .into_iter()
    .enumerate()
    {
        let (t, _) = svc
            .reserve(Surface::Settings, Some(LanguageCode::Auto), None, false)
            .unwrap();
        if index == 0 {
            let mut c = svc.lock().unwrap();
            let reserved = c.sessions.settings.snapshot.as_ref().unwrap();
            assert_eq!(reserved.lanes.ai.label, "未配置模型");
            let mut next = c.config.current.clone();
            next.routing.vision_provider_id = next.routing.text_provider_id.clone();
            next.routing.vision_model = "vision-current".into();
            c.config.commit(next, false).unwrap();
        }
        let preview = "data:image/jpeg;base64,fixture";
        let job = svc
            .submit_picture(
                Surface::Settings,
                &t,
                Picture {
                    mime: "image/png".into(),
                    data: "AQID".into(),
                },
                preview.into(),
                None,
                bypass,
            )
            .unwrap()
            .unwrap();
        timeout(Duration::from_secs(5), svc.execute(job))
            .await
            .unwrap();
        let c = svc.lock().unwrap();
        let snap = c.sessions.settings.snapshot.as_ref().unwrap();
        assert_eq!(snap.lanes.ai.label, "OpenAI · vision-current");
        assert_eq!(snap.lanes.ai.text, answer);
        let history = svc.storage.query(&HistoryQueryDto::default()).unwrap();
        let item = history
            .items
            .iter()
            .find(|item| Some(&item.id) == snap.history_id.as_ref())
            .unwrap();
        assert_eq!(
            (item.provider_name.as_str(), item.model_id.as_str()),
            ("OpenAI", "vision-current")
        );
        assert_eq!(snap.lanes.ai.from_cache, cached);
        assert_eq!(snap.detected_lang, LanguageCode::ZhCn);
        assert_eq!(snap.target_lang, LanguageCode::En);
        assert!(snap.lanes.machine.is_none());
        assert_eq!(snap.image_preview_data_url.as_deref(), Some(preview));
    }
    server.await.unwrap();
}
