use super::{snip, tray};
use crate::{
    domain::{LogLevel, ShortcutsConfigDto, SourceKind},
    service::Service,
};
use rdev::{EventType, Key};
use std::{
    collections::HashSet,
    sync::{atomic::Ordering, mpsc},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chord {
    mods: u8,
    key: Key,
}
fn modifier(k: Key) -> u8 {
    match k {
        Key::ControlLeft | Key::ControlRight => 1,
        Key::Alt | Key::AltGr => 2,
        Key::ShiftLeft | Key::ShiftRight => 4,
        Key::MetaLeft | Key::MetaRight => 8,
        _ => 0,
    }
}
fn chord(s: &str) -> Result<Option<Chord>, String> {
    use Key::*;
    if s.trim().is_empty() {
        return Ok(None);
    }
    let mut mods = 0;
    let mut key = None;
    const LETTERS: [Key; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [Key; 10] = [Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    const FUNCTIONS: [Key; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    for part in s.split('+') {
        let p = part.trim().to_ascii_uppercase();
        let m = match p.as_str() {
            "CTRL" | "CONTROL" => 1,
            "ALT" => 2,
            "SHIFT" => 4,
            "META" | "WIN" | "SUPER" | "CMD" => 8,
            _ => 0,
        };
        if m != 0 {
            if mods & m != 0 {
                return Err("快捷键的修饰键重复".into());
            }
            mods |= m;
            continue;
        }
        let k = match p.as_bytes() {
            [c @ b'A'..=b'Z'] => LETTERS[(c - b'A') as usize],
            [c @ b'0'..=b'9'] => DIGITS[(c - b'0') as usize],
            b"SPACE" => Space,
            _ => p
                .strip_prefix('F')
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| (1..=12).contains(n))
                .map(|n| FUNCTIONS[n - 1])
                .ok_or("快捷键主键无效")?,
        };
        if key.replace(k).is_some() {
            return Err("快捷键只能有一个主键".into());
        }
    }
    if mods == 0 {
        return Err("快捷键需要修饰键".into());
    }
    Ok(Some(Chord {
        mods,
        key: key.ok_or("快捷键缺少主键")?,
    }))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    snip: Option<Chord>,
    workbench: Option<Chord>,
    clipboard: Option<Chord>,
    triple: bool,
    pub fallback: bool,
    pub window: Duration,
}
impl Bindings {
    pub fn parse(c: &ShortcutsConfigDto) -> Result<Self, String> {
        if !(250..=1500).contains(&c.triple_copy_window_ms) {
            return Err("三连复制窗口应为 250–1500 毫秒".into());
        }
        let [snip, workbench, clipboard] = [
            chord(&c.snip_hotkey)?,
            chord(&c.workbench_hotkey)?,
            chord(&c.clipboard_hotkey)?,
        ];
        let mut chords = Vec::new();
        for k in [snip, workbench, clipboard].into_iter().flatten() {
            if chords.contains(&k)
                || c.triple_copy_enabled
                    && k == (Chord {
                        mods: 1,
                        key: Key::KeyC,
                    })
            {
                return Err("快捷键冲突".into());
            }
            chords.push(k);
        }
        Ok(Self {
            snip,
            workbench,
            clipboard,
            triple: c.triple_copy_enabled,
            fallback: c.clipboard_fallback_enabled && c.triple_copy_enabled,
            window: Duration::from_millis(c.triple_copy_window_ms),
        })
    }
}
const COPY_UPDATE_WINDOW: Duration = Duration::from_millis(320);
const COPY_POLL_INTERVAL: Duration = Duration::from_millis(20);

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Trigger {
    Selection {
        baseline_seq: u32,
        deadline: Instant,
    },
    Clipboard,
    Workbench,
    Snip,
}
#[derive(Default)]
struct Triple {
    first: Option<(Instant, u32)>,
    count: u8,
}
impl Triple {
    fn tap(&mut self, now: Instant, window: Duration, seq: u32) -> Option<u32> {
        if self
            .first
            .is_none_or(|(t, _)| now.duration_since(t) > window)
        {
            self.first = Some((now, seq));
            self.count = 0;
        }
        self.count += 1;
        if self.count == 3 {
            self.count = 0;
            self.first.take().map(|(_, baseline_seq)| baseline_seq)
        } else {
            None
        }
    }
}
#[derive(Default)]
struct Keyboard {
    down: HashSet<Key>,
    armed: Option<(Instant, u32)>,
    taps: Triple,
    last: Option<Instant>,
}
impl Keyboard {
    fn event(
        &mut self,
        k: Key,
        press: bool,
        now: Instant,
        b: &Bindings,
        clipboard_seq: impl FnOnce() -> u32,
    ) -> Option<Trigger> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) > b.window.max(Duration::from_secs(2)))
        {
            *self = Self::default();
        }
        self.last = Some(now);
        if press {
            if !self.down.insert(k) {
                if k == Key::KeyC {
                    self.armed = None;
                    self.taps = Triple::default();
                }
                return None;
            }
        } else if !self.down.remove(&k) {
            return None;
        }
        let mods = self.down.iter().fold(0, |m, k| m | modifier(*k));
        if modifier(k) != 0 {
            if (press && modifier(k) != 1) || (!press && mods & 1 == 0 && self.armed.is_some()) {
                self.armed = None;
                self.taps = Triple::default();
            }
            return None;
        }
        if !press {
            if k == Key::KeyC
                && let Some((t, seq)) = self.armed.take()
                && mods == 1
                && now.duration_since(t) <= b.window
                && let Some(baseline_seq) = self.taps.tap(now, b.window, seq)
            {
                return Some(Trigger::Selection {
                    baseline_seq,
                    deadline: now + COPY_UPDATE_WINDOW,
                });
            }
            return None;
        }
        if k == Key::KeyC
            && mods == 1
            && b.triple
            && self.down.iter().all(|&v| modifier(v) != 0 || v == k)
        {
            // 按下时目标窗口尚未处理这次复制，抬起时才确认它是完整的一次。
            self.armed = Some((now, clipboard_seq()));
            return None;
        }
        self.armed = None;
        self.taps = Triple::default();
        let key = Some(Chord { mods, key: k });
        if b.snip == key {
            Some(Trigger::Snip)
        } else if b.workbench == key {
            Some(Trigger::Workbench)
        } else if b.clipboard == key {
            Some(Trigger::Clipboard)
        } else {
            None
        }
    }
}
pub fn sequence() -> u32 {
    #[cfg(windows)]
    {
        unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
    }
    #[cfg(not(windows))]
    {
        0
    }
}
enum Signal {
    Key(Trigger),
    #[cfg(windows)]
    Matched {
        seq: u32,
        text: String,
    },
}
pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel();
    let worker = app.clone();
    std::thread::spawn(move || {
        while let Ok(trigger) = rx.recv() {
            let result = match trigger {
                Signal::Key(Trigger::Snip) => {
                    snip::start(&worker, crate::orchestrator::Surface::Popup)
                }
                Signal::Key(Trigger::Workbench) => tray::workbench(&worker, None, None),
                Signal::Key(Trigger::Clipboard) => clipboard(&worker),
                Signal::Key(Trigger::Selection {
                    baseline_seq,
                    deadline,
                }) => selection(&worker, baseline_seq, deadline),
                #[cfg(windows)]
                Signal::Matched { seq, text } => {
                    let svc = worker.state::<Service>();
                    if !svc
                        .bindings
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .fallback
                        || sequence() != seq
                        || is_own_copy(&worker, seq)
                    {
                        continue;
                    }
                    clipboard_text(&worker, text, SourceKind::Selection, seq)
                }
            };
            if result.is_err() {
                worker.state::<Service>().diagnostics.event(
                    LogLevel::Warn,
                    "hotkey",
                    None,
                    "action_failed",
                    None,
                );
            }
        }
    });
    #[cfg(windows)]
    fallback(app.clone(), tx.clone());
    std::thread::spawn(move || {
        let listener = app.clone();
        let mut keyboard = Keyboard::default();
        let mut previous = None;
        app.state::<Service>().diagnostics.hook(true, None);
        let result = rdev::listen(move |e: rdev::Event| {
            let (key, press) = match e.event_type {
                EventType::KeyPress(k) => (k, true),
                EventType::KeyRelease(k) => (k, false),
                _ => return,
            };
            let service = listener.state::<Service>();
            let binds = service.bindings.read().unwrap_or_else(|e| e.into_inner());
            if previous.as_ref() != Some(&*binds) {
                keyboard = Keyboard::default();
                previous = Some(binds.clone());
            }
            if let Some(t) = keyboard.event(key, press, Instant::now(), &binds, sequence) {
                let _ = tx.send(Signal::Key(t));
            }
        });
        let detail = match result {
            Ok(()) => "系统键盘监听已结束".into(),
            Err(e) => format!("系统键盘监听失败：{e:?}"),
        };
        app.state::<Service>()
            .diagnostics
            .hook(false, Some(&detail));
    });
}
#[cfg(any(windows, test))]
#[derive(Default)]
struct CopySequence {
    last: u32,
    digest: Option<String>,
    taps: Triple,
}
#[cfg(any(windows, test))]
impl CopySequence {
    fn skip(&mut self, seq: u32) {
        self.last = seq;
        self.digest = None;
        self.taps = Triple::default();
    }
    fn observe(&mut self, seq: u32, hash: String, now: Instant, window: Duration) -> bool {
        if seq == 0 || seq == self.last {
            return false;
        }
        self.last = seq;
        if self.digest.as_ref() != Some(&hash) {
            self.digest = Some(hash);
            self.taps = Triple::default();
        }
        self.taps.tap(now, window, seq).is_some()
    }
}
#[cfg(windows)]
fn application_owns_clipboard(app: &AppHandle) -> bool {
    use windows_sys::Win32::{
        System::DataExchange::GetClipboardOwner,
        UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowThreadProcessId},
    };
    // WebView2 的复制操作可能来自子窗口；用所属进程与顶层 HWND 识别，覆盖复制后立即失焦的情况。
    let owner = unsafe { GetClipboardOwner() };
    if owner.is_null() {
        return false;
    }
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(owner, &mut process) };
    if process == std::process::id() {
        return true;
    }
    let root = unsafe { GetAncestor(owner, GA_ROOT) };
    app.webview_windows()
        .values()
        .any(|w| w.hwnd().is_ok_and(|h| h.0 == root))
}
fn is_own_copy(app: &AppHandle, seq: u32) -> bool {
    if seq == app.state::<Service>().own_clipboard.load(Ordering::Acquire) {
        return true;
    }
    #[cfg(windows)]
    {
        application_owns_clipboard(app)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn fallback(app: AppHandle, tx: mpsc::Sender<Signal>) {
    std::thread::spawn(move || {
        let mut copies = CopySequence::default();
        let mut watching = false;
        loop {
            std::thread::sleep(Duration::from_millis(45));
            let service = app.state::<Service>();
            let b = service
                .bindings
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if !b.fallback {
                if watching {
                    copies.skip(0);
                    watching = false;
                }
                continue;
            }
            let seq = sequence();
            if !watching {
                watching = true;
                copies.skip(seq);
                continue;
            }
            if seq == 0 || seq == copies.last {
                continue;
            }
            if is_own_copy(&app, seq)
                || ["popup", "settings"].iter().any(|w| {
                    app.get_webview_window(w)
                        .is_some_and(|w| w.is_focused().unwrap_or(false))
                })
            {
                copies.skip(seq);
                continue;
            }
            let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) else {
                continue;
            };
            if sequence() != seq {
                continue;
            }
            if copies.observe(
                seq,
                crate::storage::digest(text.as_bytes()),
                Instant::now(),
                b.window,
            ) {
                let _ = tx.send(Signal::Matched { seq, text });
            }
        }
    });
}
fn read_text() -> Result<String, String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .map_err(|_| "无法读取剪贴板文本".into())
}
pub fn clipboard(app: &AppHandle) -> Result<(), String> {
    clipboard_text(app, read_text()?, SourceKind::Clipboard, sequence())
}

fn fresh_selection(
    baseline_seq: u32,
    deadline: Instant,
    mut sequence: impl FnMut() -> u32,
    is_own: impl Fn(u32) -> bool,
    mut read: impl FnMut() -> Result<String, String>,
) -> Result<Option<(u32, String)>, String> {
    if baseline_seq == 0 {
        return Ok(None);
    }
    while Instant::now() < deadline {
        let seq = sequence();
        if seq != 0 && seq != baseline_seq && !is_own(seq) {
            let text = read();
            // 读取期间剪贴板可能被换掉，只提交同一个外部序号下的文本。
            if sequence() == seq && !is_own(seq) && Instant::now() <= deadline {
                return text.map(|t| Some((seq, t)));
            }
        }
        std::thread::sleep(
            COPY_POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Ok(None)
}
fn selection(app: &AppHandle, baseline_seq: u32, deadline: Instant) -> Result<(), String> {
    let state = app.state::<Service>();
    let result = fresh_selection(
        baseline_seq,
        deadline,
        sequence,
        |seq| is_own_copy(app, seq),
        || {
            // 原生复制在同一把锁内写入并登记 own_clipboard。
            let _guard = state.lock()?;
            read_text()
        },
    )?;
    if let Some((seq, text)) = result {
        clipboard_text(app, text, SourceKind::Selection, seq)?;
    }
    Ok(())
}
fn clipboard_text(app: &AppHandle, text: String, kind: SourceKind, seq: u32) -> Result<(), String> {
    let state = app.state::<Service>();
    if kind == SourceKind::Selection && state.duplicate_copy(seq, &text) {
        return Ok(());
    }
    crate::service::start_text(
        app,
        crate::orchestrator::Surface::Popup,
        crate::service::TextRequest {
            text,
            target: None,
            scenario: None,
            bypass: false,
            kind,
        },
    )?;
    tray::popup(app)
}

#[cfg(test)]
#[path = "hotkey_tests.rs"]
mod tests;
