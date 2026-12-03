use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

macro_rules! wire_enum {
    ($name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $value)] $variant),+ }
        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
        }
    }
}
wire_enum!(ThemeMode { System=>"system", Light=>"light", Dark=>"dark" });
wire_enum!(FontScale { Sm=>"sm", Md=>"md", Lg=>"lg" });
wire_enum!(ProtocolKind { OpenaiChat=>"openai_chat", OpenaiResponses=>"openai_responses", Anthropic=>"anthropic", Gemini=>"gemini", Ollama=>"ollama" });
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReasoningEffort {
    #[default]
    #[serde(rename = "none")]
    None,
    #[serde(rename = "minimal")]
    Minimal,
    #[serde(rename = "low")]
    Low,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "high")]
    High,
    #[serde(rename = "default")]
    Default,
}
impl ReasoningEffort {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Default => "default",
        }
    }
}
wire_enum!(ProxyMode { System=>"system", Direct=>"direct", Manual=>"manual" });
wire_enum!(SnipBehavior { Confirm=>"confirm", Instant=>"instant" });
wire_enum!(SourceKind { Selection=>"selection", Clipboard=>"clipboard", Snip=>"snip", Workbench=>"workbench" });
wire_enum!(LanguageCode { Auto=>"auto", ZhCn=>"zh-CN", ZhTw=>"zh-TW", En=>"en", Ja=>"ja", Ko=>"ko", Fr=>"fr", De=>"de", Es=>"es", Ru=>"ru" });
wire_enum!(ConfigHealthStatus { FreshInstall=>"fresh_install", Loaded=>"loaded", RecoveredFromBackup=>"recovered_from_backup", Corrupted=>"corrupted", UnsupportedFutureVersion=>"unsupported_future_version" });
wire_enum!(LaneId { Machine=>"machine", Ai=>"ai" });
wire_enum!(LaneStatus { Idle=>"idle", Queued=>"queued", Running=>"running", Succeeded=>"succeeded", Failed=>"failed", Cancelled=>"cancelled" });
wire_enum!(RequestStatus { Idle=>"idle", Capturing=>"capturing", Running=>"running", Succeeded=>"succeeded", Partial=>"partial", Failed=>"failed", Cancelled=>"cancelled" });
wire_enum!(SecretAction { Keep=>"keep", Set=>"set", Clear=>"clear" });
wire_enum!(ProbeStage { Config=>"config", Network=>"network", Auth=>"auth", Model=>"model", Response=>"response", Ok=>"ok" });
wire_enum!(SnipAction { Translate=>"translate", Ocr=>"ocr", Copy=>"copy" });
wire_enum!(ExportFormat { Markdown=>"markdown", Json=>"json" });
wire_enum!(LogLevel { Info=>"info", Warn=>"warn", Error=>"error" });

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub temperature: Option<f64>,
    #[serde(default)]
    pub reasoning_effort: Option<ReasoningEffort>,
    pub builtin: bool,
    pub supports_image: bool,
}

pub fn default_scenarios() -> Vec<ScenarioDto> {
    [
        ("translate","精准翻译","保留排版与格式，单词附词性与常用义项，直出译文","你是专业翻译引擎：请按指定目标语言准确自然地翻译原文。单词与短语需给出音标、词性与核心义项；长句与段落忠实原意、符合目标语习惯，保留原有换行、列表与代码格式。只输出译文，不要附加客套说明。",0.3,true),
        ("dictionary","词汇详解","音标、词性释义、高频搭配与双语例句，适合查词学习","你是双语词典与语言导师。对输入单词、短语或短句，使用清晰简洁的 Markdown 输出：1) 音标与词性释义；2) 2-3 个地道双语例句；3) 常见搭配或易混词辨析。保持紧凑易读。",0.3,true),
        ("polish","地道润色","优化为更自然专业的目标语言表达，适合邮件与协作文档","你是母语级文本润色编辑。将原文翻译或改写为自然、得体、简洁的目标语言表达。先输出润色后的最终版本，再在底部用一行简明要点说明核心改写原因。",0.5,false),
        ("explain","术语解读","解读代码片段、报错日志与专业术语，提供清晰背景说明","你是资深技术文档专家。用目标语言简明扼要地解释原文中的代码逻辑、报错原因或专业术语：先给出一句话结论，再列出关键要点与建议，必要时保留关键标识符不硬翻。",0.2,true),
        ("ocr","仅提文字","精准识别截图中的纯文本、表格或代码，不做翻译","请精准提取图片中的全部文字内容，严格保持原有的段落换行、代码缩进与表格结构（表格可用 Markdown 表格表示）。忽略窗口边框与无关装饰元素，不要翻译，不要添加解释。",0.1,true),
    ].into_iter().map(|(id,name,description,prompt,temperature,image)| ScenarioDto {
        id:id.into(), name:name.into(), description:description.into(), system_prompt:prompt.into(),
        temperature:Some(temperature), reasoning_effort:None, builtin:true, supports_image:image,
    }).collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub preset_id: String,
    pub protocol: ProtocolKind,
    pub base_url: String,
    pub default_model: String,
    pub temperature: f64,
    #[serde(default)]
    pub reasoning_effort: ReasoningEffort,
    pub enabled: bool,
}

pub fn provider_presets() -> Vec<Provider> {
    use ProtocolKind::*;
    [
        (
            "openai",
            "OpenAI",
            OpenaiChat,
            "https://api.openai.com/v1",
            "gpt-5.5-mini",
        ),
        (
            "deepseek",
            "DeepSeek",
            OpenaiChat,
            "https://api.deepseek.com/v1",
            "deepseek-v4-flash",
        ),
        (
            "qwen",
            "通义千问 (DashScope)",
            OpenaiChat,
            "https://dashscope.aliyuncs.com/compatible-mode/v1",
            "qwen3.5-plus",
        ),
        (
            "zhipu",
            "智谱 GLM",
            OpenaiChat,
            "https://open.bigmodel.cn/api/paas/v4",
            "glm-5",
        ),
        (
            "kimi",
            "Kimi (Moonshot)",
            OpenaiChat,
            "https://api.moonshot.cn/v1",
            "kimi-k2.5",
        ),
        (
            "anthropic",
            "Anthropic Claude",
            Anthropic,
            "https://api.anthropic.com",
            "claude-sonnet-4-6",
        ),
        (
            "gemini",
            "Google Gemini",
            Gemini,
            "https://generativelanguage.googleapis.com",
            "gemini-2.5-flash",
        ),
        (
            "openrouter",
            "OpenRouter",
            OpenaiChat,
            "https://openrouter.ai/api/v1",
            "openai/gpt-5.5-mini",
        ),
        (
            "ollama",
            "Ollama (本地模型)",
            Ollama,
            "http://127.0.0.1:11434",
            "qwen3:8b",
        ),
        ("custom", "自定义兼容接口", OpenaiChat, "", ""),
    ]
    .into_iter()
    .map(|(id, name, protocol, base, model)| Provider {
        id: id.into(),
        name: name.into(),
        preset_id: id.into(),
        protocol,
        base_url: base.into(),
        default_model: model.into(),
        temperature: 0.3,
        reasoning_effort: ReasoningEffort::None,
        enabled: true,
    })
    .collect()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDto {
    #[serde(flatten)]
    pub provider: Provider,
    pub has_secret: bool,
    pub secret_mask: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInputDto {
    #[serde(flatten)]
    pub provider: Provider,
    pub secret_action: SecretAction,
    pub secret_value: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRoutingDto {
    pub text_provider_id: Option<String>,
    pub text_model: String,
    pub vision_provider_id: Option<String>,
    pub vision_model: String,
    pub enable_machine: bool,
}
impl Default for ModelRoutingDto {
    fn default() -> Self {
        Self {
            text_provider_id: None,
            text_model: String::new(),
            vision_provider_id: None,
            vision_model: String::new(),
            enable_machine: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutsConfigDto {
    pub triple_copy_enabled: bool,
    pub triple_copy_window_ms: u64,
    pub clipboard_fallback_enabled: bool,
    pub snip_hotkey: String,
    pub workbench_hotkey: String,
    pub clipboard_hotkey: String,
}
impl Default for ShortcutsConfigDto {
    fn default() -> Self {
        Self {
            triple_copy_enabled: true,
            triple_copy_window_ms: 600,
            clipboard_fallback_enabled: false,
            snip_hotkey: "Alt+W".into(),
            workbench_hotkey: "Alt+E".into(),
            clipboard_hotkey: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorConfigDto {
    pub theme: ThemeMode,
    pub font_scale: FontScale,
    pub popup_auto_hide: bool,
    pub auto_copy_ai_result: bool,
    pub snip_behavior: SnipBehavior,
    pub incognito: bool,
    pub history_retention_days: u32,
    pub autostart: bool,
    pub proxy_mode: ProxyMode,
    pub manual_proxy_url: String,
    pub default_target_lang: LanguageCode,
    pub default_scenario_id: String,
}
impl Default for BehaviorConfigDto {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            font_scale: FontScale::Md,
            popup_auto_hide: false,
            auto_copy_ai_result: false,
            snip_behavior: SnipBehavior::Confirm,
            incognito: false,
            history_retention_days: 90,
            autostart: false,
            proxy_mode: ProxyMode::System,
            manual_proxy_url: String::new(),
            default_target_lang: LanguageCode::Auto,
            default_scenario_id: "translate".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiPreferencesDto {
    pub theme: ThemeMode,
    pub font_scale: FontScale,
    pub enable_machine: bool,
    pub incognito: bool,
    pub popup_auto_hide: bool,
    pub snip_behavior: SnipBehavior,
    pub default_target_lang: LanguageCode,
    pub default_scenario_id: String,
    pub scenarios: Vec<ScenarioDto>,
    pub active_text_model_label: String,
    pub active_vision_model_label: String,
    pub cloud_paused_reason: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshotDto {
    pub schema_version: u32,
    pub revision: u64,
    pub config_health: ConfigHealthStatus,
    pub health_message: Option<String>,
    pub providers: Vec<ProviderDto>,
    pub routing: ModelRoutingDto,
    pub scenarios: Vec<ScenarioDto>,
    pub shortcuts: ShortcutsConfigDto,
    pub behavior: BehaviorConfigDto,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsPatchDto {
    pub expected_revision: Option<u64>,
    pub routing: Option<ModelRoutingDto>,
    pub shortcuts: Option<ShortcutsConfigDto>,
    pub behavior: Option<BehaviorConfigDto>,
    pub scenarios: Option<Vec<ScenarioDto>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaneSnapshotDto {
    pub lane: LaneId,
    pub label: String,
    pub status: LaneStatus,
    pub text: String,
    pub reasoning: String,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub latency_ms: Option<u64>,
    pub first_token_ms: Option<u64>,
    pub from_cache: bool,
}
impl LaneSnapshotDto {
    pub fn new(lane: LaneId, label: String) -> Self {
        Self {
            lane,
            label,
            status: LaneStatus::Queued,
            text: String::new(),
            reasoning: String::new(),
            error: None,
            error_code: None,
            latency_ms: None,
            first_token_ms: None,
            from_cache: false,
        }
    }
    pub fn terminal(&self) -> bool {
        matches!(
            self.status,
            LaneStatus::Succeeded | LaneStatus::Failed | LaneStatus::Cancelled
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lanes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<LaneSnapshotDto>,
    pub ai: LaneSnapshotDto,
}
impl Lanes {
    pub fn get_mut(&mut self, id: LaneId) -> Option<&mut LaneSnapshotDto> {
        match id {
            LaneId::Machine => self.machine.as_mut(),
            LaneId::Ai => Some(&mut self.ai),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationSnapshotDto {
    pub request_id: String,
    pub source_kind: SourceKind,
    pub source_text: String,
    pub image_preview_data_url: Option<String>,
    pub detected_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub scenario_id: String,
    pub status: RequestStatus,
    pub incognito: bool,
    pub history_id: Option<String>,
    pub starred: bool,
    pub truncated: bool,
    pub original_char_count: usize,
    pub created_at_ms: u64,
    pub lanes: Lanes,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SessionEventPayload {
    RequestStarted {
        snapshot: Box<TranslationSnapshotDto>,
    },
    LaneUpdated {
        lane: LaneSnapshotDto,
    },
    LaneDelta {
        lane: LaneId,
        text_delta: String,
        reasoning_delta: String,
        first_token_ms: Option<u64>,
    },
    LaneFinished {
        lane: LaneSnapshotDto,
    },
    RequestFinished {
        snapshot: Box<TranslationSnapshotDto>,
    },
    PreferencesChanged {
        preferences: UiPreferencesDto,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEventEnvelope {
    pub v: u8,
    pub session_id: String,
    pub request_id: Option<String>,
    pub seq: u64,
    pub payload: SessionEventPayload,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub session_id: String,
    pub watermark: u64,
    pub active_snapshot: Option<TranslationSnapshotDto>,
    pub preferences: UiPreferencesDto,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestId {
    pub request_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItemDto {
    pub id: String,
    pub created_at_ms: u64,
    pub source_kind: SourceKind,
    pub source_text: String,
    pub detected_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub scenario_id: String,
    pub scenario_name: String,
    pub mt_text: Option<String>,
    pub ai_text: String,
    pub reasoning_text: Option<String>,
    pub provider_name: String,
    pub model_id: String,
    pub latency_ms: Option<u64>,
    pub starred: bool,
    pub tags: Vec<String>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQueryDto {
    pub query: Option<String>,
    pub starred_only: Option<bool>,
    pub source_kind: Option<SourceKind>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPageDto {
    pub items: Vec<HistoryItemDto>,
    pub total: u64,
    pub starred_total: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProbeResultDto {
    pub ok: bool,
    pub stage: ProbeStage,
    pub latency_ms: u64,
    pub sample_output: Option<String>,
    pub message: String,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnipFrameDto {
    pub capture_id: String,
    pub request_id: String,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub behavior: SnipBehavior,
    pub preview_data_url: String,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticLog {
    pub timestamp_ms: u64,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsDto {
    pub app_version: String,
    pub config_path: String,
    pub config_health: ConfigHealthStatus,
    pub health_message: Option<String>,
    pub secret_store_backend: String,
    pub hotkey_listener_running: bool,
    pub hotkey_error: Option<String>,
    pub autostart_enabled: bool,
    pub proxy_mode: ProxyMode,
    pub history_count: u64,
    pub cache_count: u64,
    pub recent_logs: Vec<DiagnosticLog>,
}
