use crate::{
    domain::*,
    platform::diagnostics::DiagnosticsState,
    storage::{Access, Cached, Storage},
    transport::Failure,
};
use std::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Popup,
    Settings,
}
pub type Sink = Box<dyn Fn(SessionEventEnvelope) -> bool + Send + Sync>;
#[derive(Clone)]
pub struct Ticket {
    pub id: String,
    pub root: CancellationToken,
    pub machine: CancellationToken,
    pub ai: CancellationToken,
    pub access: Access,
}
impl Ticket {
    pub fn new(access: Access) -> Self {
        let root = CancellationToken::new();
        Self {
            id: Uuid::new_v4().to_string(),
            machine: root.child_token(),
            ai: root.child_token(),
            root,
            access,
        }
    }
    fn token(&self, id: LaneId) -> &CancellationToken {
        match id {
            LaneId::Machine => &self.machine,
            LaneId::Ai => &self.ai,
        }
    }
}
pub struct Record {
    pub access: Access,
    pub scenario: String,
    pub provider: String,
    pub model: String,
    pub cache_key: Option<String>,
}
pub struct Session {
    id: String,
    seq: u64,
    sink: Option<Sink>,
    pub snapshot: Option<TranslationSnapshotDto>,
    ticket: Option<Ticket>,
    started: Instant,
    record: Option<Record>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            seq: 0,
            sink: None,
            snapshot: None,
            ticket: None,
            started: Instant::now(),
            record: None,
        }
    }
}
impl Session {
    pub fn attach(&mut self, sink: Sink, preferences: UiPreferencesDto) -> Attached {
        self.sink = Some(sink);
        Attached {
            session_id: self.id.clone(),
            watermark: self.seq,
            active_snapshot: self.snapshot.clone(),
            preferences,
        }
    }
    fn emit(&mut self, request_id: Option<String>, payload: SessionEventPayload) {
        self.seq += 1;
        if let Some(send) = &self.sink
            && !send(SessionEventEnvelope {
                v: 1,
                session_id: self.id.clone(),
                request_id,
                seq: self.seq,
                payload,
            })
        {
            self.sink = None;
        }
    }
    pub fn preferences(&mut self, p: UiPreferencesDto) {
        self.emit(
            None,
            SessionEventPayload::PreferencesChanged { preferences: p },
        );
    }
    pub fn live(&self, id: &str) -> bool {
        self.ticket
            .as_ref()
            .is_some_and(|t| t.id == id && !t.root.is_cancelled())
    }
    fn started_event(&mut self) {
        if let Some(s) = self.snapshot.clone() {
            self.emit(
                Some(s.request_id.clone()),
                SessionEventPayload::RequestStarted {
                    snapshot: Box::new(s),
                },
            );
        }
    }
    pub fn begin(
        &mut self,
        ticket: Ticket,
        snapshot: TranslationSnapshotDto,
        record: Option<Record>,
    ) {
        self.cancel(None, None);
        self.started = Instant::now();
        self.ticket = Some(ticket);
        self.snapshot = Some(snapshot);
        self.record = record;
        self.started_event();
    }
    pub fn promote(&mut self, id: &str, snapshot: TranslationSnapshotDto, record: Record) -> bool {
        if !self.live(id) {
            return false;
        }
        self.snapshot = Some(snapshot);
        self.record = Some(record);
        self.started_event();
        true
    }
    pub fn running(&mut self, id: &str, lane: LaneId) {
        if !self.live(id) {
            return;
        }
        if let Some(l) = self.snapshot.as_mut().and_then(|s| s.lanes.get_mut(lane))
            && l.status == LaneStatus::Queued
        {
            l.status = LaneStatus::Running;
            let payload = SessionEventPayload::LaneUpdated { lane: l.clone() };
            self.emit(Some(id.into()), payload);
        }
    }
    pub fn set_label(&mut self, id: &str, lane: LaneId, label: &str) {
        if !self.live(id) {
            return;
        }
        if let Some(l) = self.snapshot.as_mut().and_then(|s| s.lanes.get_mut(lane))
            && !l.terminal()
        {
            l.label = label.into();
        }
    }
    pub fn delta(&mut self, id: &str, lane: LaneId, text: &str, reasoning: &str) {
        if !self.live(id) {
            return;
        }
        if let Some(l) = self.snapshot.as_mut().and_then(|s| s.lanes.get_mut(lane))
            && !l.terminal()
        {
            l.text.push_str(text);
            l.reasoning.push_str(reasoning);
            l.first_token_ms
                .get_or_insert(self.started.elapsed().as_millis() as u64);
            let payload = SessionEventPayload::LaneDelta {
                lane,
                text_delta: text.into(),
                reasoning_delta: reasoning.into(),
                first_token_ms: l.first_token_ms,
            };
            self.emit(Some(id.into()), payload);
        }
    }
    fn terminal(
        &mut self,
        id: &str,
        lane: LaneId,
        result: Result<(), Failure>,
        cached: bool,
    ) -> bool {
        let Some(l) = self.snapshot.as_mut().and_then(|s| s.lanes.get_mut(lane)) else {
            return false;
        };
        if l.terminal() {
            return false;
        }
        match result {
            Ok(()) => l.status = LaneStatus::Succeeded,
            Err(e) if e.code == "cancelled" => l.status = LaneStatus::Cancelled,
            Err(e) => {
                l.status = LaneStatus::Failed;
                l.error = Some(e.message);
                l.error_code = Some(e.code.into());
            }
        }
        l.latency_ms = Some(self.started.elapsed().as_millis() as u64);
        l.from_cache = cached;
        let payload = SessionEventPayload::LaneFinished { lane: l.clone() };
        self.emit(Some(id.into()), payload);
        true
    }
    pub fn finish(
        &mut self,
        id: &str,
        lane: LaneId,
        result: Result<(), Failure>,
        cached: bool,
        db: &Storage,
        diag: &DiagnosticsState,
    ) -> bool {
        if !self.live(id) {
            return false;
        }
        let code = result.as_ref().err().map_or("succeeded", |e| e.code);
        if !self.terminal(id, lane, result, cached) {
            return false;
        }
        diag.event(
            if code == "succeeded" {
                LogLevel::Info
            } else {
                LogLevel::Warn
            },
            lane.as_str(),
            Some(id),
            code,
            Some(self.started.elapsed().as_millis() as u64),
        );
        self.finalize(Some((db, diag)));
        true
    }
    fn finalize(&mut self, store: Option<(&Storage, &DiagnosticsState)>) {
        let Some(s) = &mut self.snapshot else { return };
        let lanes = &s.lanes;
        if !lanes.ai.terminal() || lanes.machine.as_ref().is_some_and(|l| !l.terminal()) {
            return;
        }
        let all = || std::iter::once(&lanes.ai).chain(lanes.machine.iter());
        s.status = if all().all(|l| l.status == LaneStatus::Succeeded) {
            RequestStatus::Succeeded
        } else if all().any(|l| l.status == LaneStatus::Succeeded) {
            RequestStatus::Partial
        } else if all().all(|l| l.status == LaneStatus::Cancelled) {
            RequestStatus::Cancelled
        } else {
            RequestStatus::Failed
        };
        if let Some(meta) = self.record.take()
            && let Some((db, diag)) = store
            && !s.incognito
            && matches!(s.status, RequestStatus::Succeeded | RequestStatus::Partial)
        {
            let id = Uuid::new_v4().to_string();
            let mt = lanes
                .machine
                .as_ref()
                .filter(|l| l.status == LaneStatus::Succeeded)
                .map(|l| l.text.clone());
            let item = HistoryItemDto {
                id: id.clone(),
                created_at_ms: s.created_at_ms,
                source_kind: s.source_kind,
                source_text: s.source_text.clone(),
                detected_lang: s.detected_lang,
                target_lang: s.target_lang,
                scenario_id: s.scenario_id.clone(),
                scenario_name: meta.scenario,
                mt_text: mt.clone(),
                ai_text: if lanes.ai.status == LaneStatus::Succeeded {
                    lanes.ai.text.clone()
                } else {
                    String::new()
                },
                reasoning_text: (lanes.ai.status == LaneStatus::Succeeded
                    && !lanes.ai.reasoning.is_empty())
                .then(|| lanes.ai.reasoning.clone()),
                provider_name: meta.provider,
                model_id: meta.model,
                latency_ms: Some(self.started.elapsed().as_millis() as u64),
                starred: false,
                tags: vec![],
            };
            let cache = meta
                .cache_key
                .as_deref()
                .filter(|_| {
                    s.status == RequestStatus::Succeeded && !s.truncated && !lanes.ai.from_cache
                })
                .map(|k| {
                    (
                        k,
                        Cached {
                            detected_lang: Some(s.detected_lang),
                            text: lanes.ai.text.clone(),
                            reasoning: lanes.ai.reasoning.clone(),
                            machine: mt,
                        },
                    )
                });
            match db.record(&item, cache, meta.access) {
                Ok(true) => s.history_id = Some(id),
                Ok(false) => {}
                Err(_) => diag.event(
                    LogLevel::Error,
                    "storage",
                    Some(&s.request_id),
                    "write_failed",
                    None,
                ),
            }
        }
        if let Some(t) = self.ticket.take() {
            t.root.cancel();
        }
        let snapshot = Box::new(s.clone());
        self.emit(
            Some(snapshot.request_id.clone()),
            SessionEventPayload::RequestFinished { snapshot },
        );
    }
    pub fn cancel(&mut self, id: Option<&str>, lane: Option<LaneId>) {
        let Some(t) = self.ticket.clone() else { return };
        if id.is_some_and(|i| i != t.id) {
            return;
        }
        if let Some(l) = lane {
            t.token(l).cancel();
            self.terminal(&t.id, l, Err(Failure::cancelled()), false);
        } else {
            t.root.cancel();
            for l in [LaneId::Machine, LaneId::Ai] {
                self.terminal(&t.id, l, Err(Failure::cancelled()), false);
            }
        }
        self.finalize(None);
    }
    pub fn mark_star(&mut self, id: &str, starred: bool) {
        if let Some(s) = &mut self.snapshot
            && s.history_id.as_deref() == Some(id)
        {
            s.starred = starred;
            let snapshot = Box::new(s.clone());
            self.emit(
                Some(snapshot.request_id.clone()),
                SessionEventPayload::RequestFinished { snapshot },
            );
        }
    }
    pub fn forget_history(&mut self, id: Option<&str>, include_starred: bool) {
        if let Some(s) = &mut self.snapshot
            && s.history_id.is_some()
            && id.is_none_or(|i| s.history_id.as_deref() == Some(i))
            && (include_starred || !s.starred)
        {
            s.history_id = None;
            s.starred = false;
            let snapshot = Box::new(s.clone());
            self.emit(
                Some(snapshot.request_id.clone()),
                SessionEventPayload::RequestFinished { snapshot },
            );
        }
    }
}
#[derive(Default)]
pub struct Sessions {
    pub popup: Session,
    pub settings: Session,
}
impl Sessions {
    pub fn get(&mut self, w: Surface) -> &mut Session {
        match w {
            Surface::Popup => &mut self.popup,
            Surface::Settings => &mut self.settings,
        }
    }
    pub fn worker(&mut self, id: &str) -> Option<&mut Session> {
        if self.popup.live(id) {
            Some(&mut self.popup)
        } else if self.settings.live(id) {
            Some(&mut self.settings)
        } else {
            None
        }
    }
    pub fn handoff(&mut self, id: &str) -> Result<(), String> {
        if self
            .settings
            .snapshot
            .as_ref()
            .is_some_and(|s| s.request_id == id)
        {
            return Ok(());
        }
        let s = self
            .popup
            .snapshot
            .as_ref()
            .filter(|s| s.request_id == id && s.status != RequestStatus::Capturing)
            .ok_or("译文请求已失效")?
            .clone();
        self.settings.cancel(None, None);
        self.settings.snapshot = Some(s);
        self.settings.ticket = self.popup.ticket.take();
        self.settings.record = self.popup.record.take();
        self.settings.started = self.popup.started;
        if self.settings.ticket.is_some() {
            for lane in [LaneId::Machine, LaneId::Ai] {
                self.popup
                    .terminal(id, lane, Err(Failure::cancelled()), false);
            }
            self.popup.finalize(None);
        }
        self.settings.started_event();
        Ok(())
    }
}
