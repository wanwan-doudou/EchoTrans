use crate::{
    config::{Config, ConfigStore},
    domain::*,
    engines::{self, Input, Picture},
    language,
    mt::Machine,
    orchestrator::{Record, Sessions, Surface, Ticket},
    platform::{
        diagnostics::DiagnosticsState,
        hotkey::{self, Bindings},
        snip::{self, Capture},
    },
    storage::{self, CacheKey, Cached, Storage},
    transport::{Failure, Transport},
};
use std::{
    path::Path,
    sync::{
        Mutex, MutexGuard, RwLock,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

pub struct Core {
    pub config: ConfigStore,
    pub sessions: Sessions,
    pub capture: Option<Capture>,
    pub http: Transport,
    pub pinned: bool,
}
pub struct Service {
    core: Mutex<Core>,
    pub storage: Storage,
    pub machine: Machine,
    pub diagnostics: DiagnosticsState,
    pub bindings: RwLock<Bindings>,
    pub own_clipboard: AtomicU32,
    last_copy: Mutex<Option<(u32, String, Instant)>>,
}
impl Service {
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let config = ConfigStore::open(dir);
        let b = &config.current.behavior;
        let http = Transport::new(b)?;
        let storage = Storage::open(
            &dir.join("history.sqlite3"),
            b.incognito,
            b.history_retention_days,
        )?;
        let bindings = RwLock::new(Bindings::parse(&config.current.shortcuts)?);
        Ok(Self {
            core: Mutex::new(Core {
                config,
                sessions: Sessions::default(),
                capture: None,
                http,
                pinned: false,
            }),
            storage,
            machine: Machine::default(),
            diagnostics: Default::default(),
            bindings,
            own_clipboard: AtomicU32::new(0),
            last_copy: Mutex::new(None),
        })
    }
    pub fn lock(&self) -> Result<MutexGuard<'_, Core>, String> {
        self.core.lock().map_err(|_| "会话状态锁异常".into())
    }
    pub fn duplicate_copy(&self, seq: u32, text: &str) -> bool {
        let mut last = self.last_copy.lock().unwrap_or_else(|e| e.into_inner());
        let hash = storage::digest(text.as_bytes());
        let now = Instant::now();
        if last.as_ref().is_some_and(|(n, h, t)| {
            *n == seq && *h == hash && now.duration_since(*t) < Duration::from_millis(350)
        }) {
            return true;
        }
        *last = Some((seq, hash, now));
        false
    }
    pub fn reserve(
        &self,
        w: Surface,
        target: Option<LanguageCode>,
        scenario: Option<&str>,
        overlay: bool,
    ) -> Result<(Ticket, SnipBehavior), String> {
        let mut c = self.lock()?;
        let ticket = Ticket::new(self.storage.access());
        let cfg = &c.config.current;
        let behavior = cfg.behavior.snip_behavior;
        let scenario = image_scenario(cfg, scenario)?;
        let snapshot = TranslationSnapshotDto {
            request_id: ticket.id.clone(),
            source_kind: if overlay {
                SourceKind::Snip
            } else {
                SourceKind::Workbench
            },
            source_text: if overlay {
                "屏幕截屏 · 视觉识别翻译".into()
            } else {
                "图片视觉识别".into()
            },
            image_preview_data_url: None,
            detected_lang: LanguageCode::Auto,
            target_lang: target.unwrap_or(cfg.behavior.default_target_lang),
            scenario_id: scenario.id.clone(),
            status: RequestStatus::Capturing,
            incognito: cfg.behavior.incognito,
            history_id: None,
            starred: false,
            truncated: false,
            original_char_count: 0,
            created_at_ms: now_ms(),
            lanes: Lanes {
                machine: None,
                ai: LaneSnapshotDto::new(LaneId::Ai, cfg.model_label(true)),
            },
        };
        if c.capture.as_ref().is_some_and(|s| overlay || s.owner == w)
            && let Some(old) = c.capture.take()
        {
            c.sessions.get(old.owner).cancel(Some(&old.ticket.id), None);
        }
        c.sessions.get(w).begin(ticket.clone(), snapshot, None);
        if overlay {
            c.capture = Some(Capture {
                owner: w,
                ticket: ticket.clone(),
                frame: None,
            });
        }
        Ok((ticket, behavior))
    }
    pub fn capture_failed(&self, id: &str, e: Failure) -> bool {
        let Ok(mut c) = self.lock() else { return false };
        if c.capture.as_ref().is_some_and(|s| s.ticket.id == id) {
            c.capture = None;
        }
        c.sessions.worker(id).is_some_and(|s| {
            s.finish(
                id,
                LaneId::Ai,
                Err(e),
                false,
                &self.storage,
                &self.diagnostics,
            )
        })
    }
    pub fn sync_config(&self, c: &mut Core, old: &Config) -> Result<(), String> {
        let current = &c.config.current;
        let b = &current.behavior;
        *self.bindings.write().map_err(|_| "快捷键状态锁异常")? =
            Bindings::parse(&current.shortcuts)?;
        self.storage.set_private(b.incognito)?;
        if b.history_retention_days != old.behavior.history_retention_days
            || b.incognito != old.behavior.incognito
        {
            self.storage.prune(b.history_retention_days)?;
        }
        if old.routing.enable_machine && !current.routing.enable_machine {
            for w in [Surface::Popup, Surface::Settings] {
                c.sessions.get(w).cancel(None, Some(LaneId::Machine));
            }
        }
        let prefs = c.config.preferences();
        c.sessions.popup.preferences(prefs.clone());
        c.sessions.settings.preferences(prefs);
        Ok(())
    }
}
fn image_scenario<'a>(c: &'a Config, id: Option<&str>) -> Result<&'a ScenarioDto, String> {
    let mut scenario = c
        .scenarios
        .iter()
        .find(|s| s.id == id.unwrap_or(&c.behavior.default_scenario_id))
        .ok_or("场景不存在")?;
    if !scenario.supports_image && id.is_none() {
        scenario = c
            .scenarios
            .iter()
            .find(|s| s.id == "translate")
            .ok_or("翻译场景不存在")?;
    }
    if !scenario.supports_image {
        return Err("该场景不支持图片".into());
    }
    Ok(scenario)
}
pub(crate) struct Job {
    http: Transport,
    ticket: Ticket,
    ai: Result<Input, Failure>,
    machine: bool,
    source: String,
    target: LanguageCode,
    cached: Option<Cached>,
    paused: Option<String>,
}
fn plan(
    c: &Core,
    storage: &Storage,
    ticket: &Ticket,
    s: &TranslationSnapshotDto,
    scenario: &ScenarioDto,
    image: Option<Picture>,
    bypass: bool,
) -> Result<(Record, Job), String> {
    let cfg = &c.config.current;
    let (provider, model) = cfg.route(image.is_some());
    let machine = s.lanes.machine.is_some();
    let target = s.target_lang;
    let mut system = if scenario.id == "ocr" {
        scenario.system_prompt.clone()
    } else if image.is_some() && target == LanguageCode::Auto {
        format!(
            "{}\n根据图片正文选择目标语言：中文译为英文，其他语言译为简体中文。",
            scenario.system_prompt
        )
    } else {
        format!(
            "{}\n本次请求的最终目标语言为 {}。请以此指定语言为准。",
            scenario.system_prompt,
            target.as_str()
        )
    };
    if image.is_some() {
        system.push_str("\n输出正文前单独加一行 [[source:语言码]]，语言码选自 zh-CN、zh-TW、en、ja、ko、fr、de、es、ru，无法识别时填 auto。下一行起按原格式输出正文。");
    }
    let source = image.as_ref().map_or_else(
        || s.source_text.clone(),
        |i| storage::digest(i.data.as_bytes()),
    );
    let temperature = scenario
        .temperature
        .unwrap_or_else(|| provider.map_or(0.3, |p| p.temperature));
    let reasoning_effort = effective_reasoning_effort(scenario, provider);
    let cache_key = provider.filter(|p| p.enabled && !s.truncated).map(|p| {
        CacheKey {
            source: &source,
            kind: s.source_kind,
            target,
            scenario: &scenario.id,
            provider: p,
            reasoning_effort,
            model: &model,
            prompt: &system,
            temperature,
            machine,
        }
        .hash()
    });
    let meta = Record {
        access: ticket.access,
        scenario: scenario.name.clone(),
        provider: provider.map_or("", |p| p.name.as_str()).into(),
        model: model.clone(),
        cache_key,
    };
    let paused = c.config.message.clone().filter(|_| c.config.paused());
    let cached = if let Some(k) = &meta.cache_key
        && paused.is_none()
    {
        storage.lookup(k, ticket.access, bypass)?
    } else {
        None
    };
    let ai = (|| {
        let p = provider
            .filter(|p| p.enabled)
            .ok_or_else(|| Failure::config("请在设置中选择已启用的服务商与模型"))?;
        let secret = c.config.secret(&p.id).map_err(Failure::config)?;
        Ok(Input {
            provider: p.clone(),
            model,
            secret,
            temperature,
            reasoning_effort,
            system,
            text: if image.is_some() {
                "请处理此图片。".into()
            } else {
                s.source_text.clone()
            },
            image,
        })
    })();
    Ok((
        meta,
        Job {
            http: c.http.clone(),
            ticket: ticket.clone(),
            ai,
            machine,
            source: s.source_text.clone(),
            target,
            cached,
            paused,
        },
    ))
}

fn effective_reasoning_effort(
    scenario: &ScenarioDto,
    provider: Option<&Provider>,
) -> ReasoningEffort {
    provider.map_or(ReasoningEffort::None, |p| {
        scenario.reasoning_effort.unwrap_or(p.reasoning_effort)
    })
}

pub struct TextRequest {
    pub text: String,
    pub target: Option<LanguageCode>,
    pub scenario: Option<String>,
    pub bypass: bool,
    pub kind: SourceKind,
}
impl Service {
    pub(crate) fn submit(&self, w: Surface, req: TextRequest) -> Result<(Job, bool), String> {
        let TextRequest {
            text,
            target,
            scenario,
            bypass,
            kind,
        } = req;
        let mut c = self.lock()?;
        let ticket = Ticket::new(self.storage.access());
        let id = ticket.id.clone();
        let cfg = &c.config.current;
        let src = language::prepare(text, target.unwrap_or(cfg.behavior.default_target_lang))?;
        let scenario = cfg
            .scenarios
            .iter()
            .find(|s| {
                s.id == scenario
                    .as_deref()
                    .unwrap_or(&cfg.behavior.default_scenario_id)
            })
            .ok_or("场景不存在")?;
        let s = TranslationSnapshotDto {
            request_id: id.clone(),
            source_kind: kind,
            source_text: src.text,
            image_preview_data_url: None,
            detected_lang: src.detected,
            target_lang: src.target,
            scenario_id: scenario.id.clone(),
            status: RequestStatus::Running,
            incognito: cfg.behavior.incognito,
            history_id: None,
            starred: false,
            truncated: src.truncated,
            original_char_count: src.original_count,
            created_at_ms: now_ms(),
            lanes: Lanes {
                machine: cfg
                    .routing
                    .enable_machine
                    .then(|| LaneSnapshotDto::new(LaneId::Machine, "微软翻译".into())),
                ai: LaneSnapshotDto::new(LaneId::Ai, cfg.model_label(false)),
            },
        };
        let (meta, job) = plan(&c, &self.storage, &ticket, &s, scenario, None, bypass)?;
        let hide = c.capture.as_ref().is_some_and(|slot| slot.owner == w);
        if hide {
            c.capture = None;
        }
        c.sessions.get(w).begin(ticket, s, Some(meta));
        Ok((job, hide))
    }
}
pub fn start_text(app: &AppHandle, w: Surface, req: TextRequest) -> Result<RequestId, String> {
    let svc = app.state::<Service>();
    let (job, hide) = svc.submit(w, req)?;
    let request_id = job.ticket.id.clone();
    launch(app, job);
    if hide {
        snip::hide(app)?;
    }
    Ok(RequestId { request_id })
}
impl Service {
    pub(crate) fn submit_picture(
        &self,
        w: Surface,
        ticket: &Ticket,
        img: Picture,
        preview: String,
        scenario: Option<String>,
        bypass: bool,
    ) -> Result<Option<Job>, String> {
        let mut c = self.lock()?;
        let session = c.sessions.get(w);
        if !session.live(&ticket.id) {
            return Ok(None);
        }
        let mut s = session.snapshot.clone().ok_or("截图请求不存在")?;
        let cfg = &c.config.current;
        let scenario = image_scenario(cfg, scenario.as_deref().or(Some(&s.scenario_id)))?;
        s.scenario_id = scenario.id.clone();
        if scenario.id == "ocr" {
            s.source_text = if s.source_kind == SourceKind::Snip {
                "屏幕截屏 · 提取文字 (OCR)".into()
            } else {
                "图片文字提取 (OCR)".into()
            };
        }
        s.image_preview_data_url = Some(preview);
        s.status = RequestStatus::Running;
        s.incognito |= cfg.behavior.incognito;
        s.lanes.ai.label = cfg.model_label(true);
        let (meta, job) = plan(&c, &self.storage, ticket, &s, scenario, Some(img), bypass)?;
        c.sessions.get(w).promote(&ticket.id, s, meta);
        Ok(Some(job))
    }
}
pub fn start_picture(
    app: &AppHandle,
    w: Surface,
    ticket: &Ticket,
    img: Picture,
    preview: String,
    scenario: Option<String>,
    bypass: bool,
) -> Result<bool, String> {
    if let Some(job) = app
        .state::<Service>()
        .submit_picture(w, ticket, img, preview, scenario, bypass)?
    {
        launch(app, job);
        Ok(true)
    } else {
        Ok(false)
    }
}
fn launch(app: &AppHandle, job: Job) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<Service>().execute(job).await;
    });
}
impl Service {
    pub(crate) async fn execute(&self, job: Job) {
        let id = &job.ticket.id;
        let running = |lane| {
            if let Ok(mut c) = self.lock()
                && let Some(s) = c.sessions.worker(id)
            {
                s.running(id, lane);
            }
        };
        let delta = |lane, text: &str, reasoning: &str| {
            if let Ok(mut c) = self.lock()
                && let Some(s) = c.sessions.worker(id)
            {
                s.delta(id, lane, text, reasoning);
            }
        };
        let finish = |lane, result: Result<(), Failure>, cached| {
            if let Ok(mut c) = self.lock() {
                let copy = c.config.current.behavior.auto_copy_ai_result
                    && lane == LaneId::Ai
                    && result.is_ok();
                if let Some(s) = c.sessions.worker(id)
                    && s.finish(id, lane, result, cached, &self.storage, &self.diagnostics)
                    && copy
                    && let Some(snap) = &s.snapshot
                {
                    let write = arboard::Clipboard::new()
                        .and_then(|mut clip| clip.set_text(&snap.lanes.ai.text));
                    if write.is_ok() {
                        self.own_clipboard
                            .store(hotkey::sequence(), Ordering::Release);
                    } else {
                        self.diagnostics.event(
                            LogLevel::Warn,
                            "clipboard",
                            Some(id),
                            "write_failed",
                            None,
                        );
                    }
                }
            }
        };
        let machine = async {
            if !job.machine {
                return;
            }
            let lane = LaneId::Machine;
            running(lane);
            let result = if let Some(reason) = &job.paused {
                Err(Failure::config(reason.clone()))
            } else if let Some(text) = job.cached.as_ref().and_then(|v| v.machine.as_deref()) {
                Ok(crate::mt::MachineOutput {
                    text: text.into(),
                    label: "微软翻译",
                })
            } else {
                self.machine
                    .translate(&job.http, &job.source, job.target, &job.ticket.machine)
                    .await
            };
            finish(
                lane,
                result.map(|v| {
                    if let Ok(mut c) = self.lock()
                        && let Some(s) = c.sessions.worker(id)
                    {
                        s.set_label(id, lane, v.label);
                    }
                    delta(lane, &v.text, "");
                }),
                job.cached.is_some(),
            );
        };
        let image_language = |lang: LanguageCode| {
            if let Ok(mut c) = self.lock()
                && let Some(session) = c.sessions.worker(id)
                && let Some(s) = &mut session.snapshot
                && s.image_preview_data_url.is_some()
            {
                s.detected_lang = lang;
                if lang != LanguageCode::Auto && s.target_lang == LanguageCode::Auto {
                    s.target_lang = if s.scenario_id == "ocr" {
                        lang
                    } else {
                        language::target(lang, LanguageCode::Auto)
                    };
                }
            }
        };
        let ai = async {
            let lane = LaneId::Ai;
            running(lane);
            let result = if let Some(reason) = &job.paused {
                Err(Failure::config(reason.clone()))
            } else if let Some(hit) = &job.cached {
                if let Some(lang) = hit.detected_lang {
                    image_language(lang);
                }
                delta(lane, &hit.text, &hit.reasoning);
                Ok(())
            } else {
                match &job.ai {
                    Ok(input) => {
                        let mut header = language::ImageLanguage::new(input.image.is_some());
                        let mut has_body = false;
                        let result =
                            engines::generate(&job.http, input, &job.ticket.ai, false, |t, r| {
                                let (lang, text) = header.consume(t, false);
                                if let Some(l) = lang {
                                    image_language(l);
                                }
                                if !text.is_empty() || !r.is_empty() {
                                    has_body |= !text.trim().is_empty();
                                    delta(lane, &text, r);
                                }
                            })
                            .await;
                        let (_, tail) = header.consume("", true);
                        if !tail.is_empty() {
                            has_body |= !tail.trim().is_empty();
                            delta(lane, &tail, "");
                        }
                        result.and_then(|()| {
                            if has_body {
                                Ok(())
                            } else {
                                Err(Failure::response("模型未返回正文"))
                            }
                        })
                    }
                    Err(e) => Err(e.clone()),
                }
            };
            finish(lane, result, job.cached.is_some());
        };
        tokio::join!(machine, ai);
    }
}

#[cfg(test)]
mod reasoning_tests {
    use super::effective_reasoning_effort;
    use crate::domain::{ReasoningEffort, default_scenarios, provider_presets};

    #[test]
    fn scenario_reasoning_effort_overrides_provider_or_inherits_it() {
        let mut provider = provider_presets().remove(0);
        provider.reasoning_effort = ReasoningEffort::High;
        let mut scenario = default_scenarios().remove(0);

        assert_eq!(
            effective_reasoning_effort(&scenario, Some(&provider)),
            ReasoningEffort::High
        );
        scenario.reasoning_effort = Some(ReasoningEffort::Low);
        assert_eq!(
            effective_reasoning_effort(&scenario, Some(&provider)),
            ReasoningEffort::Low
        );
        assert_eq!(
            effective_reasoning_effort(&scenario, None),
            ReasoningEffort::None
        );
    }
}
