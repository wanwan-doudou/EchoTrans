use crate::{
    config::Config,
    domain::*,
    engines,
    orchestrator::Surface,
    platform::{snip, tray},
    secrets,
    service::{self, Core, Service},
    transport::Transport,
};
use std::time::Instant;
use tauri::{AppHandle, Manager, State, WebviewWindow, ipc::Channel};
use tauri_plugin_autostart::ManagerExt;

type Reply<T> = Result<T, String>;
pub(crate) fn authorize(label: &str, command: &str) -> Reply<()> {
    let allowed = match command {
        "get_ui_preferences" => matches!(label, "popup" | "settings" | "snip"),
        "session_attach"
        | "translate_text"
        | "cancel_translation"
        | "open_workbench"
        | "start_snip"
        | "toggle_history_star" => matches!(label, "popup" | "settings"),
        "set_popup_pinned" => label == "popup",
        "snip_get_frame" | "snip_commit" | "snip_cancel" => label == "snip",
        "translate_image"
        | "get_settings_snapshot"
        | "patch_settings"
        | "upsert_provider"
        | "delete_provider"
        | "probe_provider"
        | "list_provider_models"
        | "reset_default_scenarios"
        | "export_config_json"
        | "import_config_json"
        | "query_history"
        | "delete_history_item"
        | "clear_history"
        | "export_history"
        | "get_diagnostics" => label == "settings",
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err("window_forbidden".into())
    }
}
fn surface(w: &WebviewWindow, cmd: &str) -> Reply<Surface> {
    authorize(w.label(), cmd)?;
    match w.label() {
        "popup" => Ok(Surface::Popup),
        "settings" => Ok(Surface::Settings),
        _ => Err("window_forbidden".into()),
    }
}
#[tauri::command]
pub fn get_ui_preferences(
    window: WebviewWindow,
    state: State<'_, Service>,
) -> Reply<UiPreferencesDto> {
    authorize(window.label(), "get_ui_preferences")?;
    Ok(state.lock()?.config.preferences())
}
#[tauri::command]
pub fn session_attach(
    window: WebviewWindow,
    state: State<'_, Service>,
    channel: Channel<SessionEventEnvelope>,
) -> Reply<Attached> {
    let w = surface(&window, "session_attach")?;
    let mut c = state.lock()?;
    let prefs = c.config.preferences();
    Ok(c.sessions
        .get(w)
        .attach(Box::new(move |e| channel.send(e).is_ok()), prefs))
}
#[tauri::command]
pub fn translate_text(
    app: AppHandle,
    window: WebviewWindow,
    text: String,
    target_lang: Option<LanguageCode>,
    scenario_id: Option<String>,
    bypass_cache: Option<bool>,
    source_kind: Option<SourceKind>,
) -> Reply<RequestId> {
    let w = surface(&window, "translate_text")?;
    service::start_text(
        &app,
        w,
        service::TextRequest {
            text,
            target: target_lang,
            scenario: scenario_id,
            bypass: bypass_cache.unwrap_or(false),
            kind: source_kind.unwrap_or(if w == Surface::Settings {
                SourceKind::Workbench
            } else {
                SourceKind::Selection
            }),
        },
    )
}
#[tauri::command]
pub fn translate_image(
    app: AppHandle,
    window: WebviewWindow,
    image_base64: String,
    mime_type: String,
    target_lang: Option<LanguageCode>,
    scenario_id: Option<String>,
    bypass_cache: Option<bool>,
) -> Reply<RequestId> {
    let w = surface(&window, "translate_image")?;
    let svc = app.state::<Service>();
    let (t, _) = svc.reserve(w, target_lang, scenario_id.as_deref(), false)?;
    let request_id = t.id.clone();
    snip::hide(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let result = (|| {
            if t.root.is_cancelled() {
                return Ok(false);
            }
            let img = snip::decode(&image_base64, &mime_type)?;
            let (picture, preview) = snip::prepare_image(img)?;
            service::start_picture(
                &app,
                w,
                &t,
                picture,
                preview,
                scenario_id,
                bypass_cache.unwrap_or(false),
            )
        })();
        if let Err(e) = result {
            app.state::<Service>()
                .capture_failed(&t.id, crate::transport::Failure::config(e));
        }
    });
    Ok(RequestId { request_id })
}
#[tauri::command]
pub fn cancel_translation(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Service>,
    request_id: Option<String>,
    lane: Option<LaneId>,
) -> Reply<()> {
    let w = surface(&window, "cancel_translation")?;
    let mut c = state.lock()?;
    let discard = c.capture.as_ref().is_some_and(|s| {
        s.owner == w
            && request_id.as_ref().is_none_or(|i| *i == s.ticket.id)
            && lane != Some(LaneId::Machine)
    });
    c.sessions.get(w).cancel(request_id.as_deref(), lane);
    if discard {
        c.capture = None;
        drop(c);
        snip::hide(&app)?;
    }
    Ok(())
}
#[tauri::command]
pub fn set_popup_pinned(
    window: WebviewWindow,
    state: State<'_, Service>,
    pinned: bool,
) -> Reply<()> {
    authorize(window.label(), "set_popup_pinned")?;
    state.lock()?.pinned = pinned;
    Ok(())
}
#[tauri::command]
pub fn open_workbench(
    app: AppHandle,
    window: WebviewWindow,
    tab: Option<String>,
    load_request_id: Option<String>,
) -> Reply<()> {
    authorize(window.label(), "open_workbench")?;
    tray::workbench(&app, tab, load_request_id)
}
#[tauri::command]
pub fn start_snip(app: AppHandle, window: WebviewWindow) -> Reply<()> {
    snip::start(&app, surface(&window, "start_snip")?)
}
#[tauri::command]
pub fn toggle_history_star(
    window: WebviewWindow,
    state: State<'_, Service>,
    id: String,
    starred: bool,
) -> Reply<()> {
    authorize(window.label(), "toggle_history_star")?;
    let mut c = state.lock()?;
    state.storage.star(&id, starred)?;
    for w in [Surface::Popup, Surface::Settings] {
        c.sessions.get(w).mark_star(&id, starred);
    }
    Ok(())
}
#[tauri::command]
pub fn get_settings_snapshot(
    window: WebviewWindow,
    state: State<'_, Service>,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "get_settings_snapshot")?;
    Ok(state.lock()?.config.snapshot())
}

fn change(
    app: &AppHandle,
    svc: &Service,
    c: &mut Core,
    next: Config,
    repair: bool,
) -> Reply<SettingsSnapshotDto> {
    let old = c.config.current.clone();
    let b = &next.behavior;
    let http = if b.proxy_mode != old.behavior.proxy_mode
        || b.manual_proxy_url != old.behavior.manual_proxy_url
    {
        Some(Transport::new(b)?)
    } else {
        None
    };
    let set_autostart = |v| {
        if v {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        }
    };
    let auto_change = b.autostart != old.behavior.autostart;
    if auto_change {
        set_autostart(b.autostart).map_err(|e| format!("更新自启动失败：{e}"))?;
    }
    if let Err(e) = c.config.commit(next, repair) {
        if auto_change {
            set_autostart(old.behavior.autostart)
                .map_err(|r| format!("{e}；还原自启动失败：{r}"))?;
        }
        return Err(e);
    }
    if let Some(http) = http {
        c.http = http;
    }
    svc.sync_config(c, &old)?;
    if !c.config.paused() {
        c.config.prune_secrets()?;
    }
    Ok(c.config.snapshot())
}
pub fn toggle_private(app: &AppHandle) -> Reply<()> {
    let svc = app.state::<Service>();
    let mut c = svc.lock()?;
    let mut next = c.config.current.clone();
    next.behavior.incognito = !next.behavior.incognito;
    change(app, &svc, &mut c, next, false)?;
    Ok(())
}
#[tauri::command]
pub fn patch_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Service>,
    patch: SettingsPatchDto,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "patch_settings")?;
    let mut c = state.lock()?;
    let next = c.config.patched(patch)?;
    change(&app, &state, &mut c, next, false)
}
#[tauri::command]
pub fn upsert_provider(
    window: WebviewWindow,
    state: State<'_, Service>,
    provider: ProviderInputDto,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "upsert_provider")?;
    let mut c = state.lock()?;
    let old = c.config.current.clone();
    c.config.upsert(provider)?;
    state.sync_config(&mut c, &old)?;
    Ok(c.config.snapshot())
}
#[tauri::command]
pub fn delete_provider(
    window: WebviewWindow,
    state: State<'_, Service>,
    provider_id: String,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "delete_provider")?;
    let mut c = state.lock()?;
    let old = c.config.current.clone();
    c.config.delete_provider(&provider_id)?;
    state.sync_config(&mut c, &old)?;
    Ok(c.config.snapshot())
}
#[tauri::command]
pub async fn probe_provider(
    window: WebviewWindow,
    state: State<'_, Service>,
    provider: ProviderInputDto,
    test_model: Option<String>,
) -> Reply<ProviderProbeResultDto> {
    authorize(window.label(), "probe_provider")?;
    let start = Instant::now();
    let (http, secret) = {
        let c = state.lock()?;
        (c.http.clone(), c.config.draft_secret(&provider))
    };
    Ok(engines::probe(&http, provider.provider, secret, test_model, start).await)
}
#[tauri::command]
pub async fn list_provider_models(
    window: WebviewWindow,
    state: State<'_, Service>,
    provider: ProviderInputDto,
) -> Reply<Vec<String>> {
    authorize(window.label(), "list_provider_models")?;
    let (http, secret) = {
        let c = state.lock()?;
        (c.http.clone(), c.config.draft_secret(&provider)?)
    };
    engines::models(&http, &provider.provider, secret)
        .await
        .map_err(|e| e.message)
}
#[tauri::command]
pub fn reset_default_scenarios(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Service>,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "reset_default_scenarios")?;
    let mut c = state.lock()?;
    let mut next = c.config.current.clone();
    let mut builtins = default_scenarios();
    next.scenarios
        .retain(|s| !builtins.iter().any(|b| b.id == s.id));
    builtins.append(&mut next.scenarios);
    next.scenarios = builtins;
    if !next
        .scenarios
        .iter()
        .any(|s| s.id == next.behavior.default_scenario_id)
    {
        next.behavior.default_scenario_id = "translate".into();
    }
    change(&app, &state, &mut c, next, false)
}
#[tauri::command]
pub fn export_config_json(window: WebviewWindow, state: State<'_, Service>) -> Reply<String> {
    authorize(window.label(), "export_config_json")?;
    state.lock()?.config.export()
}
#[tauri::command]
pub fn import_config_json(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Service>,
    raw_json: String,
) -> Reply<SettingsSnapshotDto> {
    authorize(window.label(), "import_config_json")?;
    let mut c = state.lock()?;
    let next = c.config.imported(&raw_json)?;
    change(&app, &state, &mut c, next, true)
}
#[tauri::command]
pub fn query_history(
    window: WebviewWindow,
    state: State<'_, Service>,
    query: HistoryQueryDto,
) -> Reply<HistoryPageDto> {
    authorize(window.label(), "query_history")?;
    state.storage.query(&query)
}
#[tauri::command]
pub fn delete_history_item(
    window: WebviewWindow,
    state: State<'_, Service>,
    id: String,
) -> Reply<()> {
    authorize(window.label(), "delete_history_item")?;
    let mut c = state.lock()?;
    state.storage.delete(&id)?;
    for w in [Surface::Popup, Surface::Settings] {
        c.sessions.get(w).forget_history(Some(&id), true);
    }
    Ok(())
}
#[tauri::command]
pub fn clear_history(
    window: WebviewWindow,
    state: State<'_, Service>,
    include_starred: bool,
) -> Reply<()> {
    authorize(window.label(), "clear_history")?;
    let mut c = state.lock()?;
    state.storage.clear(include_starred)?;
    for w in [Surface::Popup, Surface::Settings] {
        c.sessions.get(w).forget_history(None, include_starred);
    }
    Ok(())
}
#[tauri::command]
pub fn export_history(
    window: WebviewWindow,
    state: State<'_, Service>,
    format: ExportFormat,
    starred_only: bool,
) -> Reply<String> {
    authorize(window.label(), "export_history")?;
    state.storage.export(format, starred_only)
}
#[tauri::command]
pub fn get_diagnostics(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Service>,
) -> Reply<DiagnosticsDto> {
    authorize(window.label(), "get_diagnostics")?;
    let c = state.lock()?;
    let (history_count, cache_count) = state.storage.counts()?;
    let mut health_message = c.config.message.clone();
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or_else(|_| {
        state
            .diagnostics
            .event(LogLevel::Warn, "autostart", None, "state_unavailable", None);
        health_message
            .get_or_insert_with(String::new)
            .push_str(" 无法读取系统自启动状态，显示已保存的设置。");
        c.config.current.behavior.autostart
    });
    let (running, error, recent_logs) = state.diagnostics.snapshot();
    Ok(DiagnosticsDto {
        app_version: env!("CARGO_PKG_VERSION").into(),
        config_path: c.config.path.display().to_string(),
        config_health: c.config.health,
        health_message,
        secret_store_backend: secrets::BACKEND.into(),
        hotkey_listener_running: running,
        hotkey_error: error,
        autostart_enabled,
        proxy_mode: c.config.current.behavior.proxy_mode,
        history_count,
        cache_count,
        recent_logs,
    })
}
#[tauri::command]
pub fn snip_get_frame(
    window: WebviewWindow,
    state: State<'_, Service>,
) -> Reply<Option<SnipFrameDto>> {
    authorize(window.label(), "snip_get_frame")?;
    Ok(state
        .lock()?
        .capture
        .as_ref()
        .and_then(|c| c.frame.as_ref())
        .map(|f| f.dto.clone()))
}
#[tauri::command]
#[allow(clippy::too_many_arguments)] // IPC 契约要求将选区分量直接作为顶层参数。
pub async fn snip_commit(
    app: AppHandle,
    window: WebviewWindow,
    capture_id: String,
    x_norm: f64,
    y_norm: f64,
    w_norm: f64,
    h_norm: f64,
    action: SnipAction,
) -> Reply<()> {
    authorize(window.label(), "snip_commit")?;
    tauri::async_runtime::spawn_blocking(move || {
        snip::commit(
            &app,
            &capture_id,
            snip::Rect {
                x: x_norm,
                y: y_norm,
                w: w_norm,
                h: h_norm,
            },
            action,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn snip_cancel(app: AppHandle, window: WebviewWindow, capture_id: Option<String>) -> Reply<()> {
    authorize(window.label(), "snip_cancel")?;
    snip::cancel(&app, capture_id.as_deref(), false)
}
