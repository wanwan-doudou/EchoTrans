use super::{hotkey, tray};
use crate::{
    domain::*,
    engines::Picture,
    orchestrator::{Surface, Ticket},
    service::{self, Service},
    transport::Failure,
};
use arboard::ImageData;
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, GenericImageView, ImageFormat, RgbaImage, imageops::FilterType};
use std::{borrow::Cow, io::Cursor, sync::atomic::Ordering, time::Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

pub struct SnipSession {
    pub dto: SnipFrameDto,
    monitor_pos: (i32, i32),
    image: RgbaImage,
    created_at: Instant,
}
pub struct Capture {
    pub owner: Surface,
    pub ticket: Ticket,
    pub frame: Option<SnipSession>,
}
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn pixels(self, width: u32, height: u32) -> Result<(u32, u32, u32, u32), String> {
        if ![self.x, self.y, self.w, self.h]
            .into_iter()
            .all(f64::is_finite)
            || self.w <= 0.0
            || self.h <= 0.0
        {
            return Err("选区坐标无效".into());
        }
        let lo = |v: f64, n: u32| (v * n as f64).floor().clamp(0.0, n as f64) as u32;
        let hi = |v: f64, n: u32| (v * n as f64).ceil().clamp(0.0, n as f64) as u32;
        let (x, y) = (lo(self.x, width), lo(self.y, height));
        let (w, h) = (
            hi(self.x + self.w, width).saturating_sub(x),
            hi(self.y + self.h, height).saturating_sub(y),
        );
        if w < 5 || h < 5 {
            return Err("选区为空或小于 5 像素".into());
        }
        Ok((x, y, w, h))
    }
}
fn jpeg(img: &DynamicImage) -> Result<String, String> {
    let mut data = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 83)
        .encode_image(&img.to_rgb8())
        .map_err(|e| e.to_string())?;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(data)))
}
pub fn prepare_image(img: DynamicImage) -> Result<(Picture, String), String> {
    let preview = if img.width().max(img.height()) > 480 {
        jpeg(&img.resize(480, 480, FilterType::Triangle))?
    } else {
        jpeg(&img)?
    };
    let bounded = if img.width().max(img.height()) > 2048 {
        img.resize(2048, 2048, FilterType::Triangle)
    } else {
        img
    };
    let mut data = Cursor::new(Vec::new());
    bounded
        .write_to(&mut data, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok((
        Picture {
            mime: "image/png".into(),
            data: STANDARD.encode(data.into_inner()),
        },
        preview,
    ))
}
pub fn decode(raw: &str, mime: &str) -> Result<DynamicImage, String> {
    let format = match mime {
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/png" => ImageFormat::Png,
        _ => return Err("支持 PNG 与 JPEG 图片".into()),
    };
    if raw.len() > 40 * 1024 * 1024 {
        return Err("图片超过大小限制".into());
    }
    let bytes = STANDARD.decode(raw).map_err(|_| "图片 base64 无效")?;
    let (w, h) = image::ImageReader::with_format(Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(|_| "图片头无效")?;
    if u64::from(w) * u64::from(h) > 32_000_000 || w == 0 || h == 0 {
        return Err("图片像素数超出限制".into());
    }
    image::load_from_memory_with_format(&bytes, format).map_err(|_| "图片解码失败".into())
}
fn capture(x: i32, y: i32, id: &str, behavior: SnipBehavior) -> Result<SnipSession, String> {
    let m = xcap::Monitor::from_point(x, y).map_err(|_| "找不到指针所在显示器")?;
    let pos = (
        m.x().map_err(|e| e.to_string())?,
        m.y().map_err(|e| e.to_string())?,
    );
    let scale = m.scale_factor().map_err(|e| e.to_string())?;
    let created_at = Instant::now();
    let img = DynamicImage::ImageRgba8(m.capture_image().map_err(|e| format!("截屏失败：{e}"))?);
    let (width, height) = img.dimensions();
    let preview = jpeg(&img)?;
    Ok(SnipSession {
        dto: SnipFrameDto {
            request_id: id.into(),
            capture_id: uuid::Uuid::new_v4().to_string(),
            width,
            height,
            scale_factor: scale.into(),
            behavior,
            preview_data_url: preview,
        },
        monitor_pos: pos,
        image: img.into_rgba8(),
        created_at,
    })
}
pub fn hide(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let svc = handle.state::<Service>();
        if let Ok(c) = svc.lock()
            && c.capture.as_ref().is_none_or(|s| s.frame.is_none())
        {
            drop(c);
            if let Some(win) = handle.get_webview_window("snip")
                && win.hide().is_err()
            {
                svc.diagnostics
                    .event(LogLevel::Warn, "snip", None, "hide_failed", None);
            }
        }
    })
    .map_err(|e| e.to_string())
}
pub fn start(app: &AppHandle, owner: Surface) -> Result<(), String> {
    let svc = app.state::<Service>();
    let (t, b) = svc.reserve(owner, None, None, true)?;
    let id = t.id.clone();
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        if t.root.is_cancelled() {
            return;
        }
        let setup = (|| {
            let win = handle.get_webview_window("snip").ok_or("截屏窗口不可用")?;
            let pos = handle.cursor_position().map_err(|e| e.to_string())?;
            if win.is_visible().map_err(|e| e.to_string())? {
                win.hide().map_err(|e| e.to_string())?;
            }
            Ok(pos)
        })();
        let pos = match setup {
            Ok(p) => p,
            Err(e) => {
                failure(&handle, owner, &t.id, e);
                return;
            }
        };
        tauri::async_runtime::spawn_blocking(move || {
            if t.root.is_cancelled() {
                return;
            }
            let result = capture(pos.x as i32, pos.y as i32, &t.id, b).and_then(|frame| {
                if t.root.is_cancelled() {
                    return Ok(());
                }
                let ui = handle.clone();
                let request_id = t.id.clone();
                handle
                    .run_on_main_thread(move || {
                        if let Err(e) = show(&ui, &request_id, frame) {
                            failure(&ui, owner, &request_id, e);
                        }
                    })
                    .map_err(|e| e.to_string())
            });
            if let Err(e) = result {
                failure(&handle, owner, &t.id, e);
            }
        });
    });
    if let Err(e) = result {
        failure(app, owner, &id, e.to_string());
        return Err(e.to_string());
    }
    Ok(())
}
fn show(app: &AppHandle, id: &str, frame: SnipSession) -> Result<(), String> {
    let svc = app.state::<Service>();
    let (x, y) = frame.monitor_pos;
    let (w, h) = (frame.dto.width, frame.dto.height);
    {
        let mut core = svc.lock()?;
        let Some(slot) = core
            .capture
            .as_mut()
            .filter(|c| c.ticket.id == id && !c.ticket.root.is_cancelled())
        else {
            return Ok(());
        };
        slot.frame = Some(frame);
    }
    let win = app.get_webview_window("snip").ok_or("截屏窗口不可用")?;
    let result = (|| -> tauri::Result<()> {
        // 多显示器下直接以物理原点与尺寸精确覆盖目标屏，避免透明无边框窗口触发 set_fullscreen 漂移至主屏
        win.set_position(PhysicalPosition::new(x, y))?;
        win.set_size(PhysicalSize::new(w, h))?;
        win.show()?;
        win.set_focus()?;
        app.emit_to("snip", "snip-start", ())?;
        Ok(())
    })();
    result.map_err(|e| e.to_string())
}
fn failure(app: &AppHandle, owner: Surface, id: &str, msg: String) {
    let svc = app.state::<Service>();
    if svc.capture_failed(id, Failure::response(msg)) {
        let _ = hide(app);
        if owner == Surface::Popup {
            let _ = tray::popup(app);
        }
    }
}
pub fn cancel(app: &AppHandle, capture_id: Option<&str>, blur: bool) -> Result<(), String> {
    if blur
        && app
            .get_webview_window("snip")
            .is_some_and(|w| w.is_focused().unwrap_or(false))
    {
        return Ok(());
    }
    let svc = app.state::<Service>();
    let mut c = svc.lock()?;
    let Some(slot) = &c.capture else {
        return Ok(());
    };
    if blur && slot.frame.is_none()
        || capture_id.is_some_and(|id| !slot.frame.as_ref().is_some_and(|f| f.dto.capture_id == id))
    {
        return Ok(());
    }
    let slot = c.capture.take().unwrap();
    c.sessions
        .get(slot.owner)
        .cancel(Some(&slot.ticket.id), None);
    drop(c);
    hide(app)
}
pub fn commit(
    app: &AppHandle,
    capture_id: &str,
    rect: Rect,
    action: SnipAction,
) -> Result<(), String> {
    let svc = app.state::<Service>();
    let (owner, ticket, img, elapsed) = {
        let mut c = svc.lock()?;
        if !c
            .capture
            .as_ref()
            .and_then(|s| s.frame.as_ref())
            .is_some_and(|f| f.dto.capture_id == capture_id)
        {
            return Err("截屏会话已失效".into());
        }
        let mut slot = c.capture.take().unwrap();
        let frame = slot.frame.take().unwrap();
        let elapsed = frame.created_at.elapsed().as_millis() as u64;
        let cropped = rect
            .pixels(frame.dto.width, frame.dto.height)
            .map(|(x, y, w, h)| image::imageops::crop_imm(&frame.image, x, y, w, h).to_image());
        (slot.owner, slot.ticket, cropped, elapsed)
    };
    let result = (|| {
        hide(app)?;
        let img = img?;
        if action == SnipAction::Copy {
            let mut c = svc.lock()?;
            let Some(session) = c.sessions.worker(&ticket.id) else {
                return Ok(());
            };
            let (w, h) = img.dimensions();
            let mut clip = arboard::Clipboard::new().map_err(|_| "无法打开剪贴板")?;
            clip.set_image(ImageData {
                width: w as usize,
                height: h as usize,
                bytes: Cow::Owned(img.into_raw()),
            })
            .map_err(|_| "写入剪贴板图片失败")?;
            svc.own_clipboard
                .store(hotkey::sequence(), Ordering::Release);
            session.delta(&ticket.id, LaneId::Ai, "已复制截图", "");
            session.finish(
                &ticket.id,
                LaneId::Ai,
                Ok(()),
                false,
                &svc.storage,
                &svc.diagnostics,
            );
            svc.diagnostics.event(
                LogLevel::Info,
                "snip",
                Some(&ticket.id),
                "copied",
                Some(elapsed),
            );
            drop(c);
            if owner == Surface::Popup {
                tray::popup(app)?;
            }
            return Ok(());
        }
        let (picture, preview) = prepare_image(DynamicImage::ImageRgba8(img))?;
        let scenario = (action == SnipAction::Ocr).then(|| "ocr".into());
        if service::start_picture(app, owner, &ticket, picture, preview, scenario, false)?
            && owner == Surface::Popup
        {
            tray::popup(app)?;
        }
        Ok(())
    })();
    if let Err(e) = &result {
        failure(app, owner, &ticket.id, String::clone(e));
    }
    result
}
