use super::{hotkey, snip};
use crate::{domain::*, orchestrator::Surface, service::Service};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition,
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

pub fn popup(app: &AppHandle) -> Result<(), String> {
    let w = app.get_webview_window("popup").ok_or("弹窗不可用")?;
    if !w.is_visible().map_err(|e| e.to_string())? {
        if let Ok(p) = app.cursor_position()
            && let (Ok(Some(m)), Ok(size)) = (app.monitor_from_point(p.x, p.y), w.outer_size())
        {
            let pos = m.position();
            let area = m.size();
            let x = (p.x + 16.)
                .min(pos.x as f64 + area.width as f64 - size.width as f64 - 8.)
                .max(pos.x as f64);
            let y = (p.y + 20.)
                .min(pos.y as f64 + area.height as f64 - size.height as f64 - 8.)
                .max(pos.y as f64);
            w.set_position(PhysicalPosition::new(x, y))
                .map_err(|e| e.to_string())?;
        }
        w.show().map_err(|e| e.to_string())?;
    }
    w.set_focus().map_err(|e| e.to_string())
}
pub fn workbench(app: &AppHandle, tab: Option<String>, id: Option<String>) -> Result<(), String> {
    let w = app.get_webview_window("settings").ok_or("工作台不可用")?;
    let source = if let Some(id) = &id {
        let svc = app.state::<Service>();
        let mut c = svc.lock()?;
        c.sessions.handoff(id)?;
        c.sessions
            .settings
            .snapshot
            .as_ref()
            .map(|s| s.source_text.clone())
    } else {
        None
    };
    w.show()
        .and_then(|_| w.unminimize())
        .and_then(|_| w.set_focus())
        .map_err(|e| e.to_string())?;
    if tab.is_some() || id.is_some() {
        app.emit_to(
            "settings",
            "studio-navigate",
            serde_json::json!({"tab":tab,"sourceText":source}),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("workbench", "打开工作台")
        .text("snip", "截屏翻译")
        .text("clipboard", "翻译剪贴板")
        .separator()
        .text("private", "切换无痕模式")
        .text("settings", "设置")
        .separator()
        .text("quit", "退出")
        .build()?;
    let mut tray = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("EchoTrans")
        .on_menu_event(|app, e| {
            let res = match e.id().as_ref() {
                "workbench" => workbench(app, Some("workbench".into()), None),
                "settings" => workbench(app, Some("about".into()), None),
                "snip" => snip::start(app, Surface::Popup),
                "clipboard" => hotkey::clipboard(app),
                "private" => crate::ipc::toggle_private(app),
                "quit" => {
                    app.exit(0);
                    Ok(())
                }
                _ => Ok(()),
            };
            if res.is_err() {
                app.state::<Service>().diagnostics.event(
                    LogLevel::Warn,
                    "tray",
                    None,
                    "action_failed",
                    None,
                );
            }
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let app = tray.app_handle();
                if workbench(app, Some("workbench".into()), None).is_err() {
                    app.state::<Service>().diagnostics.event(
                        LogLevel::Warn,
                        "tray",
                        None,
                        "open_failed",
                        None,
                    );
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
