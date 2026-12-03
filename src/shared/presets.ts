import type { LanguageCode, ProtocolKind, ReasoningEffort, ScenarioDto, SourceKind } from "./types";

export const REASONING_EFFORT_OPTIONS: Array<{ value: ReasoningEffort; label: string; description: string }> = [
  { value: "none", label: "关闭推理", description: "默认，不额外生成思考内容" },
  { value: "minimal", label: "极低", description: "少量推理，响应更快" },
  { value: "low", label: "低", description: "轻量分析" },
  { value: "medium", label: "中", description: "平衡速度与分析" },
  { value: "high", label: "高", description: "更充分分析，响应较慢" },
  { value: "default", label: "跟随服务端默认", description: "不传推理参数" },
];

export const SCENARIO_REASONING_OPTIONS = [
  { value: "", label: "跟随服务商设置", description: "使用服务商的推理强度" },
  ...REASONING_EFFORT_OPTIONS,
];

export interface ProviderPreset {
  id: string;
  name: string;
  protocol: ProtocolKind;
  baseUrl: string;
  defaultModel: string;
  visionModelHint: string;
  requiresKey: boolean;
  note: string;
}

export const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    id: "openai",
    name: "OpenAI",
    protocol: "openai_chat",
    baseUrl: "https://api.openai.com/v1",
    defaultModel: "gpt-5.5-mini",
    visionModelHint: "gpt-5.5",
    requiresKey: true,
    note: "支持 Chat Completions 与 Responses API，多模态识别能力强",
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    protocol: "openai_chat",
    baseUrl: "https://api.deepseek.com/v1",
    defaultModel: "deepseek-v4-flash",
    visionModelHint: "",
    requiresKey: true,
    note: "高性价比极速中英文本翻译，建议搭配专用视觉模型处理截屏",
  },
  {
    id: "qwen",
    name: "通义千问 (DashScope)",
    protocol: "openai_chat",
    baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    defaultModel: "qwen3.5-plus",
    visionModelHint: "qwen3.5-plus",
    requiresKey: true,
    note: "中文语境细腻，兼容 OpenAI 格式且原生支持图片视觉理解",
  },
  {
    id: "zhipu",
    name: "智谱 GLM",
    protocol: "openai_chat",
    baseUrl: "https://open.bigmodel.cn/api/paas/v4",
    defaultModel: "glm-5",
    visionModelHint: "glm-4.5v",
    requiresKey: true,
    note: "国内直连稳定，glm-4.5v 适合截屏与文档图文翻译",
  },
  {
    id: "kimi",
    name: "Kimi (Moonshot)",
    protocol: "openai_chat",
    baseUrl: "https://api.moonshot.cn/v1",
    defaultModel: "kimi-k2.5",
    visionModelHint: "kimi-k2.5",
    requiresKey: true,
    note: "长文本与多模态理解表现均衡",
  },
  {
    id: "anthropic",
    name: "Anthropic Claude",
    protocol: "anthropic",
    baseUrl: "https://api.anthropic.com",
    defaultModel: "claude-sonnet-4-6",
    visionModelHint: "claude-sonnet-4-6",
    requiresKey: true,
    note: "使用原生 Messages API，润色与文学/技术长文质量极佳",
  },
  {
    id: "gemini",
    name: "Google Gemini",
    protocol: "gemini",
    baseUrl: "https://generativelanguage.googleapis.com",
    defaultModel: "gemini-2.5-flash",
    visionModelHint: "gemini-2.5-flash",
    requiresKey: true,
    note: "使用原生 streamGenerateContent，响应迅速且视觉识别出色",
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    protocol: "openai_chat",
    baseUrl: "https://openrouter.ai/api/v1",
    defaultModel: "openai/gpt-5.5-mini",
    visionModelHint: "openai/gpt-5.5",
    requiresKey: true,
    note: "一个密钥聚合多家顶级文本与视觉模型",
  },
  {
    id: "ollama",
    name: "Ollama (本地模型)",
    protocol: "ollama",
    baseUrl: "http://127.0.0.1:11434",
    defaultModel: "qwen3:8b",
    visionModelHint: "qwen2.5vl:7b",
    requiresKey: false,
    note: "100% 本地离线运行，无需 API Key，零云端外发",
  },
  {
    id: "custom",
    name: "自定义兼容接口",
    protocol: "openai_chat",
    baseUrl: "",
    defaultModel: "",
    visionModelHint: "",
    requiresKey: true,
    note: "适配任意自建网关、企业代理或 OpenAI/Anthropic 兼容服务",
  },
];

export const PROTOCOL_OPTIONS: Array<{ value: ProtocolKind; label: string; hint: string }> = [
  { value: "openai_chat", label: "OpenAI Chat Completions", hint: "兼容绝大多数模型网关" },
  { value: "openai_responses", label: "OpenAI Responses API", hint: "OpenAI 新一代事件流协议" },
  { value: "anthropic", label: "Anthropic Messages", hint: "Claude 原生协议与思考块" },
  { value: "gemini", label: "Google Gemini", hint: "Gemini 原生 SSE 协议" },
  { value: "ollama", label: "Ollama Native", hint: "本地 NDJSON 流与 /api/tags" },
];

export const LANGUAGE_OPTIONS: Array<{
  code: LanguageCode;
  label: string;
  shortLabel: string;
  bcp47: string;
}> = [
  { code: "auto", label: "自动互译（中 ↔ 英）", shortLabel: "自动", bcp47: "zh-CN" },
  { code: "zh-CN", label: "简体中文", shortLabel: "简中", bcp47: "zh-CN" },
  { code: "zh-TW", label: "繁體中文", shortLabel: "繁中", bcp47: "zh-TW" },
  { code: "en", label: "English", shortLabel: "英文", bcp47: "en-US" },
  { code: "ja", label: "日本語", shortLabel: "日文", bcp47: "ja-JP" },
  { code: "ko", label: "한국어", shortLabel: "韩文", bcp47: "ko-KR" },
  { code: "fr", label: "Français", shortLabel: "法文", bcp47: "fr-FR" },
  { code: "de", label: "Deutsch", shortLabel: "德文", bcp47: "de-DE" },
  { code: "es", label: "Español", shortLabel: "西文", bcp47: "es-ES" },
  { code: "ru", label: "Русский", shortLabel: "俄文", bcp47: "ru-RU" },
];

export const DEFAULT_SCENARIOS: ScenarioDto[] = [
  {
    id: "translate",
    name: "精准翻译",
    description: "保留排版与格式，单词附词性与常用义项，直出译文",
    systemPrompt:
      "你是专业翻译引擎：请按指定目标语言准确自然地翻译原文。单词与短语需给出音标、词性与核心义项；长句与段落忠实原意、符合目标语习惯，保留原有换行、列表与代码格式。只输出译文，不要附加客套说明。",
    temperature: 0.3,
    reasoningEffort: null,
    builtin: true,
    supportsImage: true,
  },
  {
    id: "dictionary",
    name: "词汇详解",
    description: "音标、词性释义、高频搭配与双语例句，适合查词学习",
    systemPrompt:
      "你是双语词典与语言导师。对输入单词、短语或短句，使用清晰简洁的 Markdown 输出：1) 音标与词性释义；2) 2-3 个地道双语例句；3) 常见搭配或易混词辨析。保持紧凑易读。",
    temperature: 0.3,
    reasoningEffort: null,
    builtin: true,
    supportsImage: true,
  },
  {
    id: "polish",
    name: "地道润色",
    description: "优化为更自然专业的目标语言表达，适合邮件与协作文档",
    systemPrompt:
      "你是母语级文本润色编辑。将原文翻译或改写为自然、得体、简洁的目标语言表达。先输出润色后的最终版本，再在底部用一行简明要点说明核心改写原因。",
    temperature: 0.5,
    reasoningEffort: null,
    builtin: true,
    supportsImage: false,
  },
  {
    id: "explain",
    name: "术语解读",
    description: "解读代码片段、报错日志与专业术语，提供清晰背景说明",
    systemPrompt:
      "你是资深技术文档专家。用目标语言简明扼要地解释原文中的代码逻辑、报错原因或专业术语：先给出一句话结论，再列出关键要点与建议，必要时保留关键标识符不硬翻。",
    temperature: 0.2,
    reasoningEffort: null,
    builtin: true,
    supportsImage: true,
  },
  {
    id: "ocr",
    name: "仅提文字",
    description: "精准识别截图中的纯文本、表格或代码，不做翻译",
    systemPrompt:
      "请精准提取图片中的全部文字内容，严格保持原有的段落换行、代码缩进与表格结构（表格可用 Markdown 表格表示）。忽略窗口边框与无关装饰元素，不要翻译，不要添加解释。",
    temperature: 0.1,
    reasoningEffort: null,
    builtin: true,
    supportsImage: true,
  },
];

export function getLanguageLabel(code: LanguageCode, short = false): string {
  const item = LANGUAGE_OPTIONS.find((lang) => lang.code === code);
  if (!item) return code;
  return short ? item.shortLabel : item.label;
}

export function getSourceKindLabel(kind: SourceKind): string {
  switch (kind) {
    case "selection":
      return "三连复制";
    case "clipboard":
      return "剪贴板";
    case "snip":
      return "截屏识译";
    case "workbench":
      return "工作台";
  }
}

export function formatLatency(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return "";
  if (ms < 1000) return `${Math.round(ms)}ms`;
  return `${(ms / 1000).toFixed(2)}s`;
}

export function formatRelativeTime(timestampMs: number): string {
  const diff = Date.now() - timestampMs;
  if (diff < 60_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`;
  const d = new Date(timestampMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getMonth() + 1}/${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const FUNCTION_KEY_RE = /^F([1-9]|1[0-2])$/i;
const ALPHA_NUM_RE = /^[A-Z0-9]$/;

export function formatHotkeyFromKeyboardEvent(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");

  if (mods.length === 0) return null;

  let mainKey: string | null = null;
  if (e.code.startsWith("Key") && e.code.length === 4) {
    mainKey = e.code.slice(3).toUpperCase();
  } else if (e.code.startsWith("Digit") && e.code.length === 6) {
    mainKey = e.code.slice(5);
  } else if (FUNCTION_KEY_RE.test(e.key)) {
    mainKey = e.key.toUpperCase();
  } else if (e.code === "Space") {
    mainKey = "Space";
  } else if (ALPHA_NUM_RE.test(e.key.toUpperCase())) {
    mainKey = e.key.toUpperCase();
  }

  if (!mainKey) return null;
  return [...mods, mainKey].join("+");
}

export function validateHotkeyString(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return true;
  const parts = trimmed.split("+").map((p) => p.trim()).filter(Boolean);
  if (parts.length < 2) return false;
  const mods = new Set<string>();
  let mainKey: string | null = null;

  for (const part of parts) {
    const lower = part.toLowerCase();
    if (lower === "ctrl" || lower === "control") {
      if (mods.has("ctrl")) return false;
      mods.add("ctrl");
    } else if (lower === "alt") {
      if (mods.has("alt")) return false;
      mods.add("alt");
    } else if (lower === "shift") {
      if (mods.has("shift")) return false;
      mods.add("shift");
    } else {
      if (mainKey !== null) return false;
      const upper = part.toUpperCase();
      if (
        ALPHA_NUM_RE.test(upper) ||
        FUNCTION_KEY_RE.test(upper) ||
        upper === "SPACE"
      ) {
        mainKey = upper;
      } else {
        return false;
      }
    }
  }
  return mods.size > 0 && mainKey !== null;
}
