use super::TestDir;
use crate::{domain::*, ipc::authorize, orchestrator::*, service::Service, transport::Failure};
use serde_json::json;
use std::sync::{Arc, Mutex};

#[test]
fn command_authorization_matrix_is_closed_for_unknown_windows_and_commands() {
    let groups: &[(&[&str], &[&str])] = &[
        (&["get_ui_preferences"], &["popup", "settings", "snip"]),
        (
            &[
                "session_attach",
                "translate_text",
                "cancel_translation",
                "open_workbench",
                "start_snip",
                "toggle_history_star",
            ],
            &["popup", "settings"],
        ),
        (&["set_popup_pinned"], &["popup"]),
        (&["snip_get_frame", "snip_commit", "snip_cancel"], &["snip"]),
        (
            &[
                "translate_image",
                "get_settings_snapshot",
                "patch_settings",
                "upsert_provider",
                "delete_provider",
                "probe_provider",
                "list_provider_models",
                "reset_default_scenarios",
                "export_config_json",
                "import_config_json",
                "query_history",
                "delete_history_item",
                "clear_history",
                "export_history",
                "get_diagnostics",
            ],
            &["settings"],
        ),
    ];
    assert_eq!(groups.iter().map(|(c, _)| c.len()).sum::<usize>(), 26);
    for &(cmds, allowed) in groups {
        for cmd in cmds {
            for w in ["popup", "settings", "snip", "main", ""] {
                assert_eq!(authorize(w, cmd).is_ok(), allowed.contains(&w), "{cmd}/{w}");
            }
        }
    }
    assert!(authorize("settings", "unregistered").is_err());
}
#[test]
fn wire_envelopes_and_public_preferences_use_only_contract_fields() {
    let dir = TestDir::new();
    let svc = Service::open(dir.path()).unwrap();
    let mut c = svc.lock().unwrap();
    let prefs = c.config.preferences();
    let initial = c.sessions.popup.attach(Box::new(|_| true), prefs.clone());
    let v = serde_json::to_value(initial).unwrap();
    assert!(v["activeSnapshot"].is_null());
    assert_eq!(v["watermark"], 0);
    assert!(v["preferences"].get("providers").is_none());
    assert!(v["preferences"].get("proxyMode").is_none());
    let event = SessionEventEnvelope {
        v: 1,
        session_id: "s".into(),
        request_id: Some("r".into()),
        seq: 3,
        payload: SessionEventPayload::LaneDelta {
            lane: LaneId::Ai,
            text_delta: "x".into(),
            reasoning_delta: "t".into(),
            first_token_ms: Some(5),
        },
    };
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        json!({"v":1,"sessionId":"s","requestId":"r","seq":3,"payload":{"type":"laneDelta","lane":"ai","textDelta":"x","reasoningDelta":"t","firstTokenMs":5}})
    );
    let dto = c.config.snapshot();
    let v = serde_json::to_value(&dto).unwrap();
    assert_eq!(v["schemaVersion"], 2);
    assert_eq!(v["configHealth"], "fresh_install");
    let mut draft = v["providers"][0].clone();
    draft.as_object_mut().unwrap().remove("hasSecret");
    draft.as_object_mut().unwrap().remove("secretMask");
    draft["secretAction"] = "keep".into();
    let input: ProviderInputDto = serde_json::from_value(draft).unwrap();
    assert_eq!(input.provider.protocol, ProtocolKind::OpenaiChat);
    assert_eq!(input.provider.reasoning_effort, ReasoningEffort::None);
    assert_eq!(prefs.scenarios.len(), 5);
    assert!(prefs.scenarios.iter().all(|s| s.reasoning_effort.is_none()));
    assert_eq!(provider_presets().len(), 10);
}
#[test]
fn replacement_cancels_http_tokens_and_late_capture_cannot_finish_new_request() {
    let dir = TestDir::new();
    let svc = Service::open(dir.path()).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    {
        let mut c = svc.lock().unwrap();
        let p = c.config.preferences();
        c.sessions.popup.attach(
            Box::new(move |e| {
                sink.lock().unwrap().push(e);
                true
            }),
            p,
        );
    }
    let (old, _) = svc.reserve(Surface::Popup, None, None, true).unwrap();
    let (work, _) = svc.reserve(Surface::Settings, None, None, false).unwrap();
    let (fresh, _) = svc.reserve(Surface::Popup, None, None, true).unwrap();
    assert!(old.root.is_cancelled() && old.ai.is_cancelled() && old.machine.is_cancelled());
    assert!(!work.root.is_cancelled());
    assert!(!svc.capture_failed(&old.id, Failure::response("late")));
    let mut c = svc.lock().unwrap();
    assert_eq!(c.capture.as_ref().unwrap().ticket.id, fresh.id);
    c.sessions.popup.cancel(Some(&old.id), None);
    assert!(!fresh.root.is_cancelled());
    c.sessions
        .popup
        .delta(&fresh.id, LaneId::Ai, "visible", "thought");
    let p = c.config.preferences();
    let attached = c.sessions.popup.attach(Box::new(|_| true), p);
    assert_eq!(
        attached.active_snapshot.unwrap().lanes.ai.reasoning,
        "thought"
    );
    let events = events.lock().unwrap();
    assert_eq!(events.last().unwrap().seq, attached.watermark);
    assert!(events.windows(2).all(|a| a[0].seq + 1 == a[1].seq));
    assert_eq!(
        events
            .iter()
            .filter(|e| e.request_id.as_ref() == Some(&old.id)
                && matches!(e.payload, SessionEventPayload::RequestFinished { .. }))
            .count(),
        1
    );
    assert!(c.sessions.settings.live(&work.id));
}
#[test]
fn single_terminal_per_lane_partial_success_and_workbench_handoff() {
    let dir = TestDir::new();
    let svc = Service::open(dir.path()).unwrap();
    let (t, _) = svc.reserve(Surface::Popup, None, None, false).unwrap();
    let mut c = svc.lock().unwrap();
    let s = c.sessions.popup.snapshot.as_mut().unwrap();
    s.status = RequestStatus::Running;
    s.lanes.machine = Some(LaneSnapshotDto::new(LaneId::Machine, "MT".into()));
    c.sessions.popup.cancel(Some(&t.id), Some(LaneId::Machine));
    assert!(t.machine.is_cancelled());
    assert!(!t.ai.is_cancelled());
    assert!(!c.sessions.popup.finish(
        &t.id,
        LaneId::Machine,
        Ok(()),
        false,
        &svc.storage,
        &svc.diagnostics
    ));
    c.sessions.handoff(&t.id).unwrap();
    c.sessions.popup.cancel(None, None);
    assert!(!t.root.is_cancelled());
    let s = c.sessions.worker(&t.id).unwrap();
    s.running(&t.id, LaneId::Ai);
    s.delta(&t.id, LaneId::Ai, "done", "");
    assert!(s.finish(
        &t.id,
        LaneId::Ai,
        Ok(()),
        false,
        &svc.storage,
        &svc.diagnostics
    ));
    assert!(!s.finish(
        &t.id,
        LaneId::Ai,
        Ok(()),
        false,
        &svc.storage,
        &svc.diagnostics
    ));
    let snap = s.snapshot.as_ref().unwrap();
    assert_eq!(snap.status, RequestStatus::Partial);
    assert!(snap.lanes.ai.first_token_ms.is_some());
    assert_eq!(snap.lanes.ai.text, "done");
}
#[test]
fn ring_buffer_retains_last_two_hundred_structured_events() {
    let d = crate::platform::diagnostics::DiagnosticsState::default();
    for n in 0..250 {
        d.event(LogLevel::Info, "ai", None, "succeeded", Some(n));
    }
    d.hook(false, Some("系统键盘监听已结束"));
    let (running, err, logs) = d.snapshot();
    assert!(!running && err.is_some());
    assert_eq!(logs.len(), 200);
    assert!(logs[0].message.ends_with("50ms"));
    assert!(logs[199].message.ends_with("249ms"));
}

#[test]
fn capabilities_and_packaged_window_configuration_match_ipc_roles() {
    let conf: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"));
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    assert!(csp.contains("script-src \'self\'"));
    assert!(csp.contains("https://ipc.localhost"));
    assert!(!csp.contains("unsafe-eval"));
    for (name, raw) in [
        ("popup", include_str!("../../capabilities/popup.json")),
        ("snip", include_str!("../../capabilities/snip.json")),
        ("settings", include_str!("../../capabilities/settings.json")),
    ] {
        let cap: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert_eq!(cap["windows"], json!([name]));
        let perms = cap["permissions"].as_array().unwrap();
        assert_eq!(
            perms.contains(&json!("core:resources:allow-close")),
            name == "settings"
        );
        for plugin in ["updater:", "process:", "opener:", "autostart:"] {
            assert_eq!(
                perms
                    .iter()
                    .any(|v| v.as_str().unwrap().starts_with(plugin)),
                name == "settings"
            );
        }
        assert!(!perms.iter().any(|v| v == "core:default"));
        let w = conf["app"]["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["label"] == name)
            .unwrap();
        assert_eq!(w["create"], false);
        assert_eq!(w["visible"], false);
        if name == "settings" {
            assert_eq!(w["dragDropEnabled"], false);
        }
    }
}
