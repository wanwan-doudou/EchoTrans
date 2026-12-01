use crate::domain::*;
use std::{collections::VecDeque, sync::Mutex};
#[derive(Default)]
struct State {
    running: bool,
    hotkey_error: Option<String>,
    logs: VecDeque<DiagnosticLog>,
}
#[derive(Default)]
pub struct DiagnosticsState(Mutex<State>);
impl DiagnosticsState {
    pub fn hook(&self, running: bool, error: Option<&str>) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.running = running;
        s.hotkey_error = error.map(str::to_owned);
    }
    pub fn event(
        &self,
        level: LogLevel,
        target: &'static str,
        request: Option<&str>,
        code: &'static str,
        elapsed: Option<u64>,
    ) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.logs.len() == 200 {
            s.logs.pop_front();
        }
        let mut message = code.to_owned();
        if let Some(id) = request {
            message.push_str(&format!(" request={id}"));
        }
        if let Some(ms) = elapsed {
            message.push_str(&format!(" {ms}ms"));
        }
        s.logs.push_back(DiagnosticLog {
            timestamp_ms: now_ms(),
            level,
            target: target.into(),
            message,
        });
    }
    pub fn snapshot(&self) -> (bool, Option<String>, Vec<DiagnosticLog>) {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        (
            s.running,
            s.hotkey_error.clone(),
            s.logs.iter().cloned().collect(),
        )
    }
}
