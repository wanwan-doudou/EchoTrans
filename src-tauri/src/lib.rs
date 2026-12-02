mod atomic_file;
mod config;
pub mod domain;
mod engines;
mod ipc;
mod language;
mod mt;
mod orchestrator;
mod platform;
mod secrets;
mod service;
mod storage;
mod transport;

use domain::LogLevel;
use platform::{hotkey, snip, tray};
use service::Service;
use std::time::Duration;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Err(_e) = tray::workbench(app, None, None)
                && let Some(s) = app.try_state::<Service>()
            {
                s.diagnostics
                    .event(LogLevel::Warn, "window", None, "open_failed", None);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            ipc::get_ui_preferences,
            ipc::session_attach,
            ipc::translate_text,
            ipc::translate_image,
            ipc::cancel_translation,
            ipc::set_popup_pinned,
            ipc::open_workbench,
            ipc::start_snip,
            ipc::toggle_history_star,
            ipc::get_settings_snapshot,
            ipc::patch_settings,
            ipc::upsert_provider,
            ipc::delete_provider,
            ipc::probe_provider,
            ipc::list_provider_models,
            ipc::reset_default_scenarios,
            ipc::export_config_json,
            ipc::import_config_json,
            ipc::query_history,
            ipc::delete_history_item,
            ipc::clear_history,
            ipc::export_history,
            ipc::get_diagnostics,
            ipc::snip_get_frame,
            ipc::snip_commit,
            ipc::snip_cancel
        ])
        .setup(|app| {
            let service = Service::open(&app.path().app_config_dir()?)?;
            let open = {
                let c = service.lock()?;
                c.config.paused() || c.config.current.routing.text_provider_id.is_none()
            };
            app.manage(service);
            // 必须在 Service 注册完成后再创建窗口，防止前端在 .setup() 结束前抢跑调用 session_attach。
            for window_config in &app.config().app.windows {
                tauri::WebviewWindowBuilder::from_config(app.handle(), window_config)?.build()?;
            }
            tray::create(app.handle())?;
            hotkey::start(app.handle().clone());
            if open {
                tray::workbench(app.handle(), None, None)?;
            }
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(86400)).await;
                    let s = app.state::<Service>();
                    if let Ok(c) = s.lock()
                        && s.storage
                            .prune(c.config.current.behavior.history_retention_days)
                            .is_err()
                    {
                        s.diagnostics.event(
                            LogLevel::Warn,
                            "storage",
                            None,
                            "retention_failed",
                            None,
                        );
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|win, event| {
            let app = win.app_handle();
            let Some(svc) = app.try_state::<Service>() else {
                return;
            };
            let close = match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    true
                }
                tauri::WindowEvent::Focused(false) => false,
                _ => return,
            };
            let result = match win.label() {
                "snip" => snip::cancel(app, None, !close),
                "popup" => {
                    let Ok(mut c) = svc.lock() else { return };
                    if !close
                        && (c.pinned
                            || !c.config.current.behavior.popup_auto_hide
                            || c.capture
                                .as_ref()
                                .is_some_and(|s| s.owner == orchestrator::Surface::Popup))
                    {
                        return;
                    }
                    c.sessions.popup.cancel(None, None);
                    let discard = c
                        .capture
                        .as_ref()
                        .is_some_and(|s| s.owner == orchestrator::Surface::Popup);
                    if discard {
                        c.capture = None;
                    }
                    drop(c);
                    if discard {
                        let _ = snip::hide(app);
                    }
                    win.hide().map_err(|e| e.to_string())
                }
                "settings" if close => win.hide().map_err(|e| e.to_string()),
                _ => Ok(()),
            };
            if result.is_err() {
                svc.diagnostics
                    .event(LogLevel::Warn, "window", None, "hide_failed", None);
            }
        })
        .run(tauri::generate_context!())
        .expect("EchoTrans 桌面运行时启动失败");
}

#[cfg(test)]
mod tests;
