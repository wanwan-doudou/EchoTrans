import { DEFAULT_SCENARIOS } from "./presets";
import type {
  DiagnosticsDto,
  HistoryItemDto,
  HistoryPageDto,
  HistoryQueryDto,
  LanguageCode,
  LaneId,
  ProviderDto,
  ProviderInputDto,
  ProviderProbeResultDto,
  SessionAttachResult,
  SessionEventEnvelope,
  SettingsPatchDto,
  SettingsSnapshotDto,
  SnipAction,
  SnipFrameDto,
  SourceKind,
  TranslationSnapshotDto,
  UiPreferencesDto,
} from "./types";

function escapeXml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function createDemoPreviewSvg(label: string, subtitle: string): string {
  const safeLabel = escapeXml(label);
  const safeSubtitle = escapeXml(subtitle);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720" viewBox="0 0 1280 720">
    <rect width="1280" height="720" fill="#161920"/>
    <rect x="44" y="42" width="1192" height="636" rx="14" fill="#1f242e" stroke="#2f3746" stroke-width="1.5"/>
    <rect x="44" y="42" width="1192" height="44" rx="14" fill="#252b37"/>
    <circle cx="72" cy="64" r="6" fill="#ef6a5b"/>
    <circle cx="94" cy="64" r="6" fill="#f5b324"/>
    <circle cx="116" cy="64" r="6" fill="#3fc282"/>
    <text x="152" y="69" fill="#9aa3b2" font-family="Segoe UI, sans-serif" font-size="14">${safeLabel}</text>
    <text x="96" y="168" fill="#eef1f6" font-family="Segoe UI, sans-serif" font-size="28" font-weight="600">Zero-Copy Streaming Architecture</text>
    <text x="96" y="218" fill="#9aa3b2" font-family="Segoe UI, sans-serif" font-size="18">${safeSubtitle}</text>
    <rect x="96" y="264" width="660" height="148" rx="10" fill="#15181f" stroke="#2f3746"/>
    <text x="122" y="308" fill="#2cc4e2" font-family="Consolas, monospace" font-size="16">let token = CancellationToken::new();</text>
    <text x="122" y="340" fill="#eef1f6" font-family="Consolas, monospace" font-size="16">orchestrator.dispatch(request_id, lanes, token.child_token());</text>
    <text x="122" y="372" fill="#f5b324" font-family="Consolas, monospace" font-size="16">// Aborts upstream SSE immediately when replaced or dismissed</text>
    <rect x="804" y="264" width="380" height="148" rx="10" fill="#1b2029" stroke="#2f3746"/>
    <text x="832" y="308" fill="#f5b324" font-family="Segoe UI, sans-serif" font-size="15" font-weight="600">Latency Budget</text>
    <text x="832" y="344" fill="#eef1f6" font-family="Consolas, monospace" font-size="16">Edge MT:  140 ms</text>
    <text x="832" y="376" fill="#2cc4e2" font-family="Consolas, monospace" font-size="16">AI TTFT:  320 ms</text>
  </svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function createInitialSettings(): SettingsSnapshotDto {
  const query = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
  const themeParam = query?.get("theme");
  const initialTheme =
    themeParam === "dark" || themeParam === "light" || themeParam === "system"
      ? themeParam
      : "light";

  return {
    schemaVersion: 2,
    revision: 1,
    configHealth: "loaded",
    healthMessage: null,
    providers: [
      {
        id: "prov-deepseek",
        name: "DeepSeek",
        presetId: "deepseek",
        protocol: "openai_chat",
        baseUrl: "https://api.deepseek.com/v1",
        defaultModel: "deepseek-v4-flash",
        temperature: 0.3,
        reasoningEffort: "none",
        hasSecret: true,
        secretMask: "sk-•••8c2e",
        enabled: true,
      },
      {
        id: "prov-qwen",
        name: "通义千问 (视觉)",
        presetId: "qwen",
        protocol: "openai_chat",
        baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        defaultModel: "qwen3.5-plus",
        temperature: 0.3,
        reasoningEffort: "none",
        hasSecret: true,
        secretMask: "sk-•••91af",
        enabled: true,
      },
      {
        id: "prov-ollama",
        name: "Ollama 本地",
        presetId: "ollama",
        protocol: "ollama",
        baseUrl: "http://127.0.0.1:11434",
        defaultModel: "qwen3:8b",
        temperature: 0.3,
        reasoningEffort: "none",
        hasSecret: false,
        secretMask: null,
        enabled: true,
      },
    ],
    routing: {
      textProviderId: "prov-deepseek",
      textModel: "deepseek-v4-flash",
      visionProviderId: "prov-qwen",
      visionModel: "qwen3.5-plus",
      enableMachine: true,
    },
    scenarios: DEFAULT_SCENARIOS.map((s) => ({ ...s })),
    shortcuts: {
      tripleCopyEnabled: true,
      tripleCopyWindowMs: 600,
      clipboardFallbackEnabled: false,
      snipHotkey: "Alt+W",
      workbenchHotkey: "Alt+E",
      clipboardHotkey: "Alt+Q",
    },
    behavior: {
      theme: initialTheme,
      fontScale: "md",
      popupAutoHide: false,
      autoCopyAiResult: false,
      snipBehavior: "confirm",
      incognito: false,
      historyRetentionDays: 90,
      autostart: false,
      proxyMode: "system",
      manualProxyUrl: "",
      defaultTargetLang: "auto",
      defaultScenarioId: "translate",
    },
  };
}

function createInitialHistory(): HistoryItemDto[] {
  const now = Date.now();
  return [
    {
      id: "hist-1",
      createdAtMs: now - 4 * 60_000,
      sourceKind: "selection",
      sourceText: "idempotent",
      detectedLang: "en",
      targetLang: "zh-CN",
      scenarioId: "dictionary",
      scenarioName: "词汇详解",
      mtText: "幂等",
      aiText:
        "**idempotent** `/ˌaɪ.dəmˈpoʊ.tənt/`\n\nadj. 幂等的（在数学与计算机科学中，指同一操作执行一次与连续执行多次产生相同结果）\n\n- **API 设计**：`PUT` 与 `DELETE` 请求应当满足幂等性，重复提交不会产生副作用。\n- **常见搭配**：`idempotent request`（幂等请求）、`idempotency key`（幂等键）",
      reasoningText: "识别为计算机领域高频英文形容词，补充音标、精确技术释义与常见工程搭配。",
      providerName: "DeepSeek",
      modelId: "deepseek-v4-flash",
      latencyMs: 680,
      starred: true,
      tags: ["术语"],
    },
    {
      id: "hist-2",
      createdAtMs: now - 38 * 60_000,
      sourceKind: "snip",
      sourceText: "Zero-Copy Streaming Architecture — Aborts upstream SSE immediately when replaced",
      detectedLang: "en",
      targetLang: "zh-CN",
      scenarioId: "translate",
      scenarioName: "精准翻译",
      mtText: null,
      aiText: "零拷贝流式架构 —— 当请求被新任务取代时立即中止上游 SSE 流。",
      reasoningText: null,
      providerName: "通义千问 (视觉)",
      modelId: "qwen3.5-plus",
      latencyMs: 1120,
      starred: false,
      tags: [],
    },
    {
      id: "hist-3",
      createdAtMs: now - 3 * 3_600_000,
      sourceKind: "workbench",
      sourceText: "取扱説明書をよくお読みの上、正しくお使いください。",
      detectedLang: "ja",
      targetLang: "zh-CN",
      scenarioId: "translate",
      scenarioName: "精准翻译",
      mtText: "请仔细阅读使用说明书，并正确使用。",
      aiText: "请仔细阅读使用说明书后，再按规范正确使用。",
      reasoningText: null,
      providerName: "DeepSeek",
      modelId: "deepseek-v4-flash",
      latencyMs: 540,
      starred: true,
      tags: ["日语"],
    },
  ];
}

function createDemoSnapshot(mode: string | null, settings: SettingsSnapshotDto): TranslationSnapshotDto | null {
  if (mode === "empty") return null;

  const now = Date.now();
  if (mode === "error") {
    return {
      requestId: "req-demo-err",
      sourceKind: "selection",
      sourceText: "Transient network timeout while establishing TLS handshake.",
      imagePreviewDataUrl: null,
      detectedLang: "en",
      targetLang: "zh-CN",
      scenarioId: "translate",
      status: "partial",
      incognito: false,
      historyId: null,
      starred: false,
      truncated: false,
      originalCharCount: 58,
      createdAtMs: now,
      lanes: {
        machine: {
          lane: "machine",
          label: "微软翻译",
          status: "succeeded",
          text: "建立 TLS 握手时出现临时网络超时。",
          reasoning: "",
          error: null,
          errorCode: null,
          latencyMs: 138,
          firstTokenMs: 138,
          fromCache: false,
        },
        ai: {
          lane: "ai",
          label: "DeepSeek · deepseek-v4-flash",
          status: "failed",
          text: "",
          reasoning: "",
          error: "接口鉴权失败（HTTP 401）：请检查服务商 API Key 是否有效或已过期。",
          errorCode: "auth_failed",
          latencyMs: 310,
          firstTokenMs: null,
          fromCache: false,
        },
      },
    };
  }

  if (mode === "snip") {
    return {
      requestId: "req-demo-snip",
      sourceKind: "snip",
      sourceText: "屏幕截屏 · 视觉识别翻译",
      imagePreviewDataUrl: createDemoPreviewSvg("EchoTrans Capture Preview", "Visual OCR + Translation"),
      detectedLang: "en",
      targetLang: "zh-CN",
      scenarioId: "translate",
      status: "succeeded",
      incognito: false,
      historyId: "hist-2",
      starred: false,
      truncated: false,
      originalCharCount: 0,
      createdAtMs: now,
      lanes: {
        ai: {
          lane: "ai",
          label: "通义千问 (视觉) · qwen3.5-plus",
          status: "succeeded",
          text: "### 零拷贝流式架构\n\n当请求被新任务取代或弹窗收起时，后端通过 `CancellationToken` 立即中止上游 SSE 流并释放连接。\n\n| 通道 | 延迟预算 |\n| --- | --- |\n| 微软快译 | 140 ms |\n| AI 首字 | 320 ms |",
          reasoning: "已识别截图中的标题、代码注释与延迟预算表格，按中文技术文档习惯结构化输出。",
          error: null,
          errorCode: null,
          latencyMs: 920,
          firstTokenMs: 290,
          fromCache: false,
        },
      },
    };
  }

  return {
    requestId: "req-demo-1",
    sourceKind: "selection",
    sourceText:
      "Graceful cancellation ensures that replacing a request aborts upstream streams instead of leaking tokens.",
    imagePreviewDataUrl: null,
    detectedLang: "en",
    targetLang: "zh-CN",
    scenarioId: "translate",
    status: "succeeded",
    incognito: settings.behavior.incognito,
    historyId: "hist-1",
    starred: true,
    truncated: false,
    originalCharCount: 104,
    createdAtMs: now,
    lanes: {
      machine: settings.routing.enableMachine
        ? {
            lane: "machine",
            label: "微软翻译",
            status: "succeeded",
            text: "优雅的取消机制确保替换请求时会中止上游流，而不会泄漏令牌。",
            reasoning: "",
            error: null,
            errorCode: null,
            latencyMs: 142,
            firstTokenMs: 142,
            fromCache: false,
          }
        : undefined,
      ai: {
        lane: "ai",
        label: "DeepSeek · deepseek-v4-flash",
        status: "succeeded",
        text: "优雅取消机制可确保在请求被替换时立即中止上游流，避免无谓的 token 消耗。\n\n- **核心收益**：消除旧请求并发竞态与后台静默计费。",
        reasoning: "将 leaking tokens 结合上下文译为“无谓的 token 消耗”，比直译“泄漏令牌”更契合 LLM 工程语境。",
        error: null,
        errorCode: null,
        latencyMs: 640,
        firstTokenMs: 215,
        fromCache: false,
      },
    },
  };
}

class MockEchoTransBackend {
  private settings = createInitialSettings();
  private history = createInitialHistory();
  private listeners = new Map<string, (env: SessionEventEnvelope) => void>();
  private seq = 0;
  private activeSnapshot: TranslationSnapshotDto | null = null;
  private timers = new Set<ReturnType<typeof setTimeout>>();

  constructor() {
    const query = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
    const demo = query?.get("demo") ?? null;
    this.activeSnapshot = createDemoSnapshot(demo, this.settings);
  }

  private clearActiveTimers() {
    for (const timer of this.timers) {
      clearTimeout(timer);
    }
    this.timers.clear();
  }

  private getActiveLabels() {
    const textProv = this.settings.providers.find(
      (p) => p.id === this.settings.routing.textProviderId,
    );
    const visionProv = this.settings.providers.find(
      (p) => p.id === this.settings.routing.visionProviderId,
    );
    return {
      text: textProv
        ? `${textProv.name} · ${this.settings.routing.textModel || textProv.defaultModel}`
        : "未配置文本模型",
      vision: visionProv
        ? `${visionProv.name} · ${this.settings.routing.visionModel || visionProv.defaultModel}`
        : "跟随文本模型",
    };
  }

  getUiPreferences(): UiPreferencesDto {
    const labels = this.getActiveLabels();
    return {
      theme: this.settings.behavior.theme,
      fontScale: this.settings.behavior.fontScale,
      enableMachine: this.settings.routing.enableMachine,
      incognito: this.settings.behavior.incognito,
      popupAutoHide: this.settings.behavior.popupAutoHide,
      snipBehavior: this.settings.behavior.snipBehavior,
      defaultTargetLang: this.settings.behavior.defaultTargetLang,
      defaultScenarioId: this.settings.behavior.defaultScenarioId,
      scenarios: this.settings.scenarios.map((s) => ({ ...s })),
      activeTextModelLabel: labels.text,
      activeVisionModelLabel: labels.vision,
      cloudPausedReason: null,
    };
  }

  private broadcast(requestId: string | null, payload: SessionEventEnvelope["payload"]) {
    this.seq += 1;
    const currentSeq = this.seq;
    for (const [sessionId, listener] of this.listeners.entries()) {
      listener({
        v: 1,
        sessionId,
        requestId,
        seq: currentSeq,
        payload,
      });
    }
  }

  attach(listener: (env: SessionEventEnvelope) => void): SessionAttachResult {
    const sessionId = `mock-session-${Math.random().toString(36).slice(2, 8)}`;
    this.listeners.set(sessionId, listener);
    return {
      sessionId,
      watermark: this.seq,
      activeSnapshot: this.activeSnapshot ? structuredClone(this.activeSnapshot) : null,
      preferences: this.getUiPreferences(),
    };
  }

  detach(sessionId: string) {
    this.listeners.delete(sessionId);
  }

  private detectLang(text: string): LanguageCode {
    if (/[\u3040-\u30ff]/.test(text)) return "ja";
    if (/[\uac00-\ud7af]/.test(text)) return "ko";
    const cjk = (text.match(/[\u4e00-\u9fff]/g) ?? []).length;
    const latin = (text.match(/[A-Za-z]/g) ?? []).length;
    return cjk > latin ? "zh-CN" : "en";
  }

  private buildMockResult(text: string, targetLang: LanguageCode, scenarioId: string): {
    mt: string;
    ai: string;
    reasoning: string;
  } {
    const resolvedTarget =
      targetLang === "auto"
        ? this.detectLang(text) === "zh-CN"
          ? "en"
          : "zh-CN"
        : targetLang;

    if (scenarioId === "dictionary") {
      return {
        mt: resolvedTarget === "en" ? text : `词条速译：${text}`,
        reasoning: `分析「${text.slice(0, 24)}」的词源、高频搭配与语境义项。`,
        ai: `**${text.trim()}**\n\nn. / v. 核心释义（目标语：${resolvedTarget}）\n\n- **例句**：EchoTrans delivers sub-second dual-channel translations without interrupting focus.\n- **搭配**：结合上下文语境精准表达，适合日常阅读与技术写作。`,
      };
    }

    if (scenarioId === "polish") {
      return {
        mt: `基础对照：${text}`,
        reasoning: "优化句式节奏与动词搭配，使语气更凝练专业。",
        ai:
          resolvedTarget === "en"
            ? `Refined expression: ${text.trim()} (polished for clarity and natural cadence).\n\n> 润色要点：收紧冗余修饰语，增强主动语态与技术表达自然度。`
            : `润色表达：${text.trim()}（已优化语序与表达流畅度）。\n\n> 润色要点：调整长定语结构，使中文表达更自然克制。`,
      };
    }

    if (scenarioId === "explain") {
      return {
        mt: `速译参考：${text}`,
        reasoning: "提炼关键技术概念并给出结构化解读。",
        ai: `### 核心解读\n\n针对 \`${text.slice(0, 48)}\`：\n\n1. **本质含义**：清晰界定状态所有权与边界契约，避免异步竞态。\n2. **实践建议**：在关键入口分配唯一请求标识并透传取消令牌。`,
      };
    }

    if (scenarioId === "ocr") {
      return {
        mt: "",
        reasoning: "识别图片版面与文本层级，保留缩进与换行。",
        ai: "Zero-Copy Streaming Architecture\n\n```rust\nlet token = CancellationToken::new();\norchestrator.dispatch(request_id, lanes, token.child_token());\n```",
      };
    }

    const mt =
      resolvedTarget === "en"
        ? `[MT → EN] ${text}`
        : `[机翻 → ${resolvedTarget}] ${text}`;
    const ai =
      resolvedTarget === "en"
        ? `Natural English translation for “${text.trim()}” — clear, faithful, and idiomatic.`
        : `地道中文译文：${text.trim()}（保留原文语义与排版格式，语感自然流畅）。`;
    return {
      mt,
      ai,
      reasoning: `已完成语种路由（→ ${resolvedTarget}），按「精准翻译」场景保真输出。`,
    };
  }

  translateText(params: {
    text: string;
    targetLang?: LanguageCode;
    scenarioId?: string;
    bypassCache?: boolean;
    sourceKind?: SourceKind;
  }): { requestId: string } {
    this.clearActiveTimers();
    const requestId = `req-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const detected = this.detectLang(params.text);
    const targetLang = params.targetLang ?? this.settings.behavior.defaultTargetLang;
    const scenarioId = params.scenarioId ?? this.settings.behavior.defaultScenarioId;
    const labels = this.getActiveLabels();
    const useMachine = this.settings.routing.enableMachine && scenarioId !== "ocr";

    const snapshot: TranslationSnapshotDto = {
      requestId,
      sourceKind: params.sourceKind ?? "workbench",
      sourceText: params.text,
      imagePreviewDataUrl: null,
      detectedLang: detected,
      targetLang,
      scenarioId,
      status: "running",
      incognito: this.settings.behavior.incognito,
      historyId: null,
      starred: false,
      truncated: params.text.length > 8000,
      originalCharCount: params.text.length,
      createdAtMs: Date.now(),
      lanes: {
        machine: useMachine
          ? {
              lane: "machine",
              label: "微软翻译",
              status: "running",
              text: "",
              reasoning: "",
              error: null,
              errorCode: null,
              latencyMs: null,
              firstTokenMs: null,
              fromCache: false,
            }
          : undefined,
        ai: {
          lane: "ai",
          label: labels.text,
          status: "running",
          text: "",
          reasoning: "",
          error: null,
          errorCode: null,
          latencyMs: null,
          firstTokenMs: null,
          fromCache: false,
        },
      },
    };

    this.activeSnapshot = snapshot;
    this.broadcast(requestId, { type: "requestStarted", snapshot: structuredClone(snapshot) });

    const { mt, ai, reasoning } = this.buildMockResult(params.text, targetLang, scenarioId);

    if (useMachine && snapshot.lanes.machine) {
      const tMt = setTimeout(() => {
        if (this.activeSnapshot?.requestId !== requestId || !this.activeSnapshot.lanes.machine) return;
        this.activeSnapshot.lanes.machine = {
          ...this.activeSnapshot.lanes.machine,
          status: "succeeded",
          text: mt,
          latencyMs: 118,
          firstTokenMs: 118,
        };
        this.broadcast(requestId, {
          type: "laneFinished",
          lane: structuredClone(this.activeSnapshot.lanes.machine),
        });
      }, 110);
      this.timers.add(tMt);
    }

    const chunks = ai.match(/.{1,12}/gu) ?? [ai];
    const tReason = setTimeout(() => {
      if (this.activeSnapshot?.requestId !== requestId) return;
      this.activeSnapshot.lanes.ai.reasoning = reasoning;
      this.broadcast(requestId, {
        type: "laneDelta",
        lane: "ai",
        textDelta: "",
        reasoningDelta: reasoning,
        firstTokenMs: 180,
      });
    }, 160);
    this.timers.add(tReason);

    chunks.forEach((chunk, index) => {
      const t = setTimeout(() => {
        if (this.activeSnapshot?.requestId !== requestId) return;
        this.activeSnapshot.lanes.ai.text += chunk;
        if (this.activeSnapshot.lanes.ai.firstTokenMs === null) {
          this.activeSnapshot.lanes.ai.firstTokenMs = 210;
        }
        this.broadcast(requestId, {
          type: "laneDelta",
          lane: "ai",
          textDelta: chunk,
          reasoningDelta: "",
          firstTokenMs: this.activeSnapshot.lanes.ai.firstTokenMs,
        });

        if (index === chunks.length - 1) {
          this.activeSnapshot.lanes.ai.status = "succeeded";
          this.activeSnapshot.lanes.ai.latencyMs = 240 + chunks.length * 36;
          this.activeSnapshot.status = "succeeded";

          if (!this.settings.behavior.incognito) {
            const historyId = `hist-${Date.now()}`;
            const scenarioName =
              this.settings.scenarios.find((s) => s.id === scenarioId)?.name ?? scenarioId;
            this.activeSnapshot.historyId = historyId;
            this.history.unshift({
              id: historyId,
              createdAtMs: Date.now(),
              sourceKind: this.activeSnapshot.sourceKind,
              sourceText: params.text,
              detectedLang: detected,
              targetLang,
              scenarioId,
              scenarioName,
              mtText: useMachine ? mt : null,
              aiText: this.activeSnapshot.lanes.ai.text,
              reasoningText: reasoning || null,
              providerName: labels.text.split(" · ")[0] ?? "AI",
              modelId: this.settings.routing.textModel,
              latencyMs: this.activeSnapshot.lanes.ai.latencyMs,
              starred: false,
              tags: [],
            });
          }

          this.broadcast(requestId, {
            type: "laneFinished",
            lane: structuredClone(this.activeSnapshot.lanes.ai),
          });
          this.broadcast(requestId, {
            type: "requestFinished",
            snapshot: structuredClone(this.activeSnapshot),
          });
        }
      }, 210 + index * 32);
      this.timers.add(t);
    });

    return { requestId };
  }

  translateImage(params: {
    imageBase64: string;
    mimeType: string;
    targetLang?: LanguageCode;
    scenarioId?: string;
  }): { requestId: string } {
    this.clearActiveTimers();
    const requestId = `req-img-${Date.now()}`;
    const scenarioId = params.scenarioId ?? "translate";
    const targetLang = params.targetLang ?? this.settings.behavior.defaultTargetLang;
    const labels = this.getActiveLabels();

    const snapshot: TranslationSnapshotDto = {
      requestId,
      sourceKind: "snip",
      sourceText: scenarioId === "ocr" ? "图片文字提取 (OCR)" : "图片视觉识别翻译",
      imagePreviewDataUrl: `data:${params.mimeType};base64,${params.imageBase64}`,
      detectedLang: "auto",
      targetLang,
      scenarioId,
      status: "running",
      incognito: this.settings.behavior.incognito,
      historyId: null,
      starred: false,
      truncated: false,
      originalCharCount: 0,
      createdAtMs: Date.now(),
      lanes: {
        ai: {
          lane: "ai",
          label: labels.vision,
          status: "running",
          text: "",
          reasoning: "",
          error: null,
          errorCode: null,
          latencyMs: null,
          firstTokenMs: null,
          fromCache: false,
        },
      },
    };
    this.activeSnapshot = snapshot;
    this.broadcast(requestId, { type: "requestStarted", snapshot: structuredClone(snapshot) });

    const { ai, reasoning } = this.buildMockResult("Image content", targetLang, scenarioId);
    const t = setTimeout(() => {
      if (this.activeSnapshot?.requestId !== requestId) return;
      this.activeSnapshot.lanes.ai.reasoning = reasoning;
      this.activeSnapshot.lanes.ai.text = ai;
      this.activeSnapshot.lanes.ai.status = "succeeded";
      this.activeSnapshot.lanes.ai.firstTokenMs = 260;
      this.activeSnapshot.lanes.ai.latencyMs = 680;
      this.activeSnapshot.status = "succeeded";
      this.broadcast(requestId, {
        type: "requestFinished",
        snapshot: structuredClone(this.activeSnapshot),
      });
    }, 380);
    this.timers.add(t);

    return { requestId };
  }

  cancelTranslation(requestId?: string, lane?: LaneId) {
    if (!this.activeSnapshot) return;
    if (requestId && this.activeSnapshot.requestId !== requestId) return;
    this.clearActiveTimers();
    if (!lane || lane === "ai") {
      if (this.activeSnapshot.lanes.ai.status === "running") {
        this.activeSnapshot.lanes.ai.status = "cancelled";
      }
    }
    if ((!lane || lane === "machine") && this.activeSnapshot.lanes.machine?.status === "running") {
      this.activeSnapshot.lanes.machine.status = "cancelled";
    }
    this.activeSnapshot.status = "cancelled";
    this.broadcast(this.activeSnapshot.requestId, {
      type: "requestFinished",
      snapshot: structuredClone(this.activeSnapshot),
    });
  }

  getSettingsSnapshot(): SettingsSnapshotDto {
    return structuredClone(this.settings);
  }

  patchSettings(patch: SettingsPatchDto): SettingsSnapshotDto {
    if (patch.routing) this.settings.routing = { ...patch.routing };
    if (patch.shortcuts) this.settings.shortcuts = { ...patch.shortcuts };
    if (patch.behavior) this.settings.behavior = { ...patch.behavior };
    if (patch.scenarios) this.settings.scenarios = patch.scenarios.map((s) => ({ ...s }));
    this.settings.revision += 1;
    this.broadcast(null, { type: "preferencesChanged", preferences: this.getUiPreferences() });
    return structuredClone(this.settings);
  }

  upsertProvider(input: ProviderInputDto): SettingsSnapshotDto {
    const existing = this.settings.providers.find((p) => p.id === input.id);
    let hasSecret = existing?.hasSecret ?? false;
    let secretMask = existing?.secretMask ?? null;
    if (input.secretAction === "set") {
      const val = (input.secretValue ?? "").trim();
      hasSecret = val.length > 0;
      secretMask = hasSecret
        ? `${val.slice(0, 3)}•••${val.slice(-4)}`
        : null;
    } else if (input.secretAction === "clear") {
      hasSecret = false;
      secretMask = null;
    }

    const dto: ProviderDto = {
      id: input.id,
      name: input.name,
      presetId: input.presetId,
      protocol: input.protocol,
      baseUrl: input.baseUrl,
      defaultModel: input.defaultModel,
      temperature: input.temperature,
      reasoningEffort: input.reasoningEffort,
      enabled: input.enabled,
      hasSecret,
      secretMask,
    };

    const previousDefault = existing?.defaultModel.trim() ?? null;
    const nextDefault = input.defaultModel.trim();
    const idx = this.settings.providers.findIndex((p) => p.id === input.id);
    if (idx >= 0) {
      this.settings.providers[idx] = dto;
    } else {
      this.settings.providers.push(dto);
    }
    if (previousDefault !== null && previousDefault !== nextDefault) {
      if (
        this.settings.routing.textProviderId === input.id &&
        this.settings.routing.textModel.trim() !== "" &&
        this.settings.routing.textModel.trim() === previousDefault
      ) {
        this.settings.routing.textModel = nextDefault;
      }
      if (
        this.settings.routing.visionProviderId === input.id &&
        this.settings.routing.visionModel.trim() !== "" &&
        this.settings.routing.visionModel.trim() === previousDefault
      ) {
        this.settings.routing.visionModel = nextDefault;
      }
    }
    this.settings.revision += 1;
    this.broadcast(null, { type: "preferencesChanged", preferences: this.getUiPreferences() });
    return structuredClone(this.settings);
  }

  deleteProvider(providerId: string): SettingsSnapshotDto {
    this.settings.providers = this.settings.providers.filter((p) => p.id !== providerId);
    if (this.settings.routing.textProviderId === providerId) {
      this.settings.routing.textProviderId = this.settings.providers[0]?.id ?? null;
    }
    if (this.settings.routing.visionProviderId === providerId) {
      this.settings.routing.visionProviderId = null;
    }
    this.settings.revision += 1;
    this.broadcast(null, { type: "preferencesChanged", preferences: this.getUiPreferences() });
    return structuredClone(this.settings);
  }

  async probeProvider(input: ProviderInputDto): Promise<ProviderProbeResultDto> {
    await new Promise((r) => setTimeout(r, 260));
    if (!input.baseUrl.trim()) {
      return {
        ok: false,
        stage: "config",
        latencyMs: 0,
        sampleOutput: null,
        message: "接口地址不能为空",
      };
    }
    if (input.protocol !== "ollama" && input.secretAction === "clear") {
      return {
        ok: false,
        stage: "auth",
        latencyMs: 120,
        sampleOutput: null,
        message: "缺少 API Key，鉴权阶段被拒绝（401）",
      };
    }
    return {
      ok: true,
      stage: "ok",
      latencyMs: 248,
      sampleOutput: "你好，这是一条连通性测试译文。",
      message: `连接成功（${input.protocol}），首字与完整响应正常`,
    };
  }

  async listProviderModels(input: ProviderInputDto): Promise<string[]> {
    await new Promise((r) => setTimeout(r, 180));
    if (input.protocol === "ollama") {
      return ["qwen3:8b", "qwen2.5vl:7b", "deepseek-r1:14b", "llama3.3:latest"];
    }
    if (input.presetId === "deepseek") {
      return ["deepseek-v4-flash", "deepseek-v4", "deepseek-reasoner"];
    }
    if (input.presetId === "anthropic") {
      return ["claude-sonnet-4-6", "claude-haiku-4-5", "claude-opus-4-6"];
    }
    if (input.presetId === "gemini") {
      return ["gemini-2.5-flash", "gemini-2.5-pro"];
    }
    return [input.defaultModel || "gpt-5.5-mini", "gpt-5.5", "qwen3.5-plus", "glm-4.5v"];
  }

  resetDefaultScenarios(): SettingsSnapshotDto {
    this.settings.scenarios = DEFAULT_SCENARIOS.map((s) => ({ ...s }));
    this.settings.revision += 1;
    this.broadcast(null, { type: "preferencesChanged", preferences: this.getUiPreferences() });
    return structuredClone(this.settings);
  }

  queryHistory(query: HistoryQueryDto): HistoryPageDto {
    const q = (query.query ?? "").trim().toLowerCase();
    const filtered = this.history.filter((item) => {
      if (query.starredOnly && !item.starred) return false;
      if (query.sourceKind && item.sourceKind !== query.sourceKind) return false;
      if (!q) return true;
      return (
        item.sourceText.toLowerCase().includes(q) ||
        item.aiText.toLowerCase().includes(q) ||
        (item.mtText?.toLowerCase().includes(q) ?? false)
      );
    });
    const offset = query.offset ?? 0;
    const limit = query.limit ?? 50;
    return {
      items: filtered.slice(offset, offset + limit),
      total: filtered.length,
      starredTotal: this.history.filter((item) => item.starred).length,
    };
  }

  toggleStar(id: string, starred: boolean) {
    const found = this.history.find((item) => item.id === id);
    if (found) found.starred = starred;
    if (this.activeSnapshot?.historyId === id) {
      this.activeSnapshot.starred = starred;
    }
  }

  deleteHistoryItem(id: string) {
    this.history = this.history.filter((item) => item.id !== id);
  }

  clearHistory(includeStarred: boolean) {
    this.history = includeStarred ? [] : this.history.filter((item) => item.starred);
  }

  exportHistory(format: "markdown" | "json", starredOnly: boolean): string {
    const list = starredOnly ? this.history.filter((h) => h.starred) : this.history;
    if (format === "json") {
      return JSON.stringify(list, null, 2);
    }
    return list
      .map(
        (item) =>
          `## ${item.sourceText}\n\n- 场景：${item.scenarioName} | 模型：${item.providerName} · ${item.modelId}\n\n${item.aiText}\n`,
      )
      .join("\n---\n\n");
  }

  getSnipFrame(): SnipFrameDto {
    return {
      captureId: "cap-demo-1",
      requestId: "req-snip-demo-1",
      width: 1920,
      height: 1080,
      scaleFactor: 1.25,
      behavior: this.settings.behavior.snipBehavior,
      previewDataUrl: createDemoPreviewSvg(
        "VS Code — EchoTrans/src-tauri/src/orchestrator.rs",
        "Frozen desktop frame ready for precision selection · menus & video frames stay intact",
      ),
    };
  }

  getDiagnostics(): DiagnosticsDto {
    return {
      appVersion: "2.0.0",
      configPath: "%APPDATA%\\com.echotrans.app\\config.json",
      configHealth: this.settings.configHealth,
      healthMessage: this.settings.healthMessage,
      secretStoreBackend: "windows-dpapi",
      hotkeyListenerRunning: true,
      hotkeyError: null,
      autostartEnabled: this.settings.behavior.autostart,
      proxyMode: this.settings.behavior.proxyMode,
      historyCount: this.history.length,
      cacheCount: 12,
      recentLogs: [
        {
          timestampMs: Date.now() - 20_000,
          level: "info",
          target: "orchestrator",
          message: "request=req-demo-1 lanes=[machine,ai] status=succeeded latency=640ms",
        },
        {
          timestampMs: Date.now() - 120_000,
          level: "info",
          target: "config",
          message: "schema=v2 revision=1 secret_store=windows-dpapi status=loaded",
        },
      ],
    };
  }

  exportConfigJson(): string {
    return JSON.stringify(this.settings, null, 2);
  }

  importConfigJson(rawJson: string): SettingsSnapshotDto {
    const parsed = JSON.parse(rawJson) as Partial<SettingsSnapshotDto>;
    if (parsed.behavior) this.settings.behavior = { ...this.settings.behavior, ...parsed.behavior };
    if (parsed.shortcuts) this.settings.shortcuts = { ...this.settings.shortcuts, ...parsed.shortcuts };
    if (parsed.routing) this.settings.routing = { ...this.settings.routing, ...parsed.routing };
    if (Array.isArray(parsed.scenarios)) this.settings.scenarios = parsed.scenarios;
    this.settings.revision += 1;
    return structuredClone(this.settings);
  }

  handleSnipCommit(_action: SnipAction) {
    // 浏览器预览下直接返回成功
  }
}

export const mockBackend = new MockEchoTransBackend();
