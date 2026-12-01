import { Channel, invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { mockBackend } from "./mockBridge";
import type {
  DiagnosticsDto,
  HistoryPageDto,
  HistoryQueryDto,
  LanguageCode,
  LaneId,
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

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export interface SessionState {
  sessionId: string;
  lastSeq: number;
  snapshot: TranslationSnapshotDto | null;
  preferences: UiPreferencesDto;
}

/**
 * 纯函数会话事件归约器：
 * 1) 严格依据单调 seq 去重与防乱序；
 * 2) 严格依据 requestId 拦截迟到的旧通道事件，防止跨请求串流污染 UI。
 */
export function reduceSessionEvent(
  state: SessionState,
  envelope: SessionEventEnvelope,
): SessionState {
  if (envelope.seq <= state.lastSeq) {
    return state;
  }

  const next: SessionState = {
    ...state,
    lastSeq: envelope.seq,
  };

  const payload = envelope.payload;
  switch (payload.type) {
    case "preferencesChanged":
      return {
        ...next,
        preferences: payload.preferences,
      };
    case "requestStarted":
      return {
        ...next,
        snapshot: payload.snapshot,
      };
    case "requestFinished":
      if (state.snapshot && envelope.requestId && state.snapshot.requestId !== envelope.requestId) {
        return next;
      }
      return {
        ...next,
        snapshot: payload.snapshot,
      };
    case "laneUpdated":
    case "laneFinished": {
      if (!state.snapshot || envelope.requestId !== state.snapshot.requestId) {
        return next;
      }
      const lanes = { ...state.snapshot.lanes };
      if (payload.lane.lane === "machine") {
        lanes.machine = payload.lane;
      } else {
        lanes.ai = payload.lane;
      }
      return {
        ...next,
        snapshot: {
          ...state.snapshot,
          lanes,
        },
      };
    }
    case "laneDelta": {
      if (!state.snapshot || envelope.requestId !== state.snapshot.requestId) {
        return next;
      }
      const lanes = { ...state.snapshot.lanes };
      if (payload.lane === "machine") {
        if (!lanes.machine) return next;
        lanes.machine = {
          ...lanes.machine,
          text: lanes.machine.text + payload.textDelta,
          reasoning: lanes.machine.reasoning + payload.reasoningDelta,
          firstTokenMs: lanes.machine.firstTokenMs ?? payload.firstTokenMs,
        };
      } else {
        // 保留代码与 OCR 文本的首行缩进，仅移除模型开头常见的纯换行前导空行
        const nextText = lanes.ai.text
          ? lanes.ai.text + payload.textDelta
          : payload.textDelta.replace(/^(?:\r?\n)+/, "");
        lanes.ai = {
          ...lanes.ai,
          text: nextText,
          reasoning: lanes.ai.reasoning + payload.reasoningDelta,
          firstTokenMs: lanes.ai.firstTokenMs ?? payload.firstTokenMs,
        };
      }
      return {
        ...next,
        snapshot: {
          ...state.snapshot,
          lanes,
        },
      };
    }
  }
}

export const ipc = {
  async getUiPreferences(): Promise<UiPreferencesDto> {
    if (!isTauriRuntime()) return mockBackend.getUiPreferences();
    return invoke<UiPreferencesDto>("get_ui_preferences");
  },

  async attachSession(
    onAttached: (initial: SessionAttachResult) => void,
    onEvent: (envelope: SessionEventEnvelope) => void,
  ): Promise<{ initial: SessionAttachResult; dispose: () => void }> {
    if (!isTauriRuntime()) {
      const initial = mockBackend.attach(onEvent);
      onAttached(initial);
      return {
        initial,
        dispose: () => mockBackend.detach(initial.sessionId),
      };
    }

    const channel = new Channel<SessionEventEnvelope>();
    let disposed = false;
    let attached = false;
    const buffered: SessionEventEnvelope[] = [];

    channel.onmessage = (envelope) => {
      if (disposed) return;
      if (!attached) {
        buffered.push(envelope);
        return;
      }
      onEvent(envelope);
    };

    const initial = await invoke<SessionAttachResult>("session_attach", { channel });
    // 严格先应用初始快照和 watermark，再按顺序回放握手期间到达的新增量，绝不倒置覆盖
    onAttached(initial);
    attached = true;
    buffered.sort((a, b) => a.seq - b.seq);
    for (const env of buffered) {
      if (env.seq > initial.watermark) {
        onEvent(env);
      }
    }
    buffered.length = 0;

    return {
      initial,
      dispose: () => {
        disposed = true;
        channel.onmessage = () => undefined;
      },
    };
  },

  async translateText(params: {
    text: string;
    targetLang?: LanguageCode;
    scenarioId?: string;
    bypassCache?: boolean;
    sourceKind?: SourceKind;
  }): Promise<{ requestId: string }> {
    if (!isTauriRuntime()) return mockBackend.translateText(params);
    return invoke<{ requestId: string }>("translate_text", {
      text: params.text,
      targetLang: params.targetLang ?? null,
      scenarioId: params.scenarioId ?? null,
      bypassCache: params.bypassCache ?? false,
      sourceKind: params.sourceKind ?? null,
    });
  },

  async translateImage(params: {
    imageBase64: string;
    mimeType: string;
    targetLang?: LanguageCode;
    scenarioId?: string;
    bypassCache?: boolean;
  }): Promise<{ requestId: string }> {
    if (!isTauriRuntime()) return mockBackend.translateImage(params);
    return invoke<{ requestId: string }>("translate_image", {
      imageBase64: params.imageBase64,
      mimeType: params.mimeType,
      targetLang: params.targetLang ?? null,
      scenarioId: params.scenarioId ?? null,
      bypassCache: params.bypassCache ?? false,
    });
  },

  async cancelTranslation(requestId?: string, lane?: LaneId): Promise<void> {
    if (!isTauriRuntime()) {
      mockBackend.cancelTranslation(requestId, lane);
      return;
    }
    await invoke("cancel_translation", {
      requestId: requestId ?? null,
      lane: lane ?? null,
    });
  },

  async setPopupPinned(pinned: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("set_popup_pinned", { pinned });
  },

  async openWorkbench(tab?: string, loadRequestId?: string): Promise<void> {
    if (!isTauriRuntime()) {
      const target = tab ? `/settings.html?tab=${encodeURIComponent(tab)}` : "/settings.html";
      window.open(target, "_blank", "noopener");
      return;
    }
    await invoke("open_workbench", {
      tab: tab ?? null,
      loadRequestId: loadRequestId ?? null,
    });
  },

  async startSnip(): Promise<void> {
    if (!isTauriRuntime()) {
      window.open("/snip.html", "_blank", "noopener");
      return;
    }
    await invoke("start_snip");
  },

  async toggleHistoryStar(id: string, starred: boolean): Promise<void> {
    if (!isTauriRuntime()) {
      mockBackend.toggleStar(id, starred);
      return;
    }
    await invoke("toggle_history_star", { id, starred });
  },

  async getSettingsSnapshot(): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.getSettingsSnapshot();
    return invoke<SettingsSnapshotDto>("get_settings_snapshot");
  },

  async patchSettings(patch: SettingsPatchDto): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.patchSettings(patch);
    return invoke<SettingsSnapshotDto>("patch_settings", { patch });
  },

  async upsertProvider(provider: ProviderInputDto): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.upsertProvider(provider);
    return invoke<SettingsSnapshotDto>("upsert_provider", { provider });
  },

  async deleteProvider(providerId: string): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.deleteProvider(providerId);
    return invoke<SettingsSnapshotDto>("delete_provider", { providerId });
  },

  async probeProvider(
    provider: ProviderInputDto,
    testModel?: string,
  ): Promise<ProviderProbeResultDto> {
    if (!isTauriRuntime()) return mockBackend.probeProvider(provider);
    return invoke<ProviderProbeResultDto>("probe_provider", {
      provider,
      testModel: testModel ?? null,
    });
  },

  async listProviderModels(provider: ProviderInputDto): Promise<string[]> {
    if (!isTauriRuntime()) return mockBackend.listProviderModels(provider);
    return invoke<string[]>("list_provider_models", { provider });
  },

  async resetDefaultScenarios(): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.resetDefaultScenarios();
    return invoke<SettingsSnapshotDto>("reset_default_scenarios");
  },

  async exportConfigJson(): Promise<string> {
    if (!isTauriRuntime()) return mockBackend.exportConfigJson();
    return invoke<string>("export_config_json");
  },

  async importConfigJson(rawJson: string): Promise<SettingsSnapshotDto> {
    if (!isTauriRuntime()) return mockBackend.importConfigJson(rawJson);
    return invoke<SettingsSnapshotDto>("import_config_json", { rawJson });
  },

  async queryHistory(query: HistoryQueryDto): Promise<HistoryPageDto> {
    if (!isTauriRuntime()) return mockBackend.queryHistory(query);
    return invoke<HistoryPageDto>("query_history", { query });
  },

  async deleteHistoryItem(id: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockBackend.deleteHistoryItem(id);
      return;
    }
    await invoke("delete_history_item", { id });
  },

  async clearHistory(includeStarred: boolean): Promise<void> {
    if (!isTauriRuntime()) {
      mockBackend.clearHistory(includeStarred);
      return;
    }
    await invoke("clear_history", { includeStarred });
  },

  async exportHistory(format: "markdown" | "json", starredOnly: boolean): Promise<string> {
    if (!isTauriRuntime()) return mockBackend.exportHistory(format, starredOnly);
    return invoke<string>("export_history", { format, starredOnly });
  },

  async getDiagnostics(): Promise<DiagnosticsDto> {
    if (!isTauriRuntime()) return mockBackend.getDiagnostics();
    return invoke<DiagnosticsDto>("get_diagnostics");
  },

  async snipGetFrame(): Promise<SnipFrameDto | null> {
    if (!isTauriRuntime()) return mockBackend.getSnipFrame();
    return invoke<SnipFrameDto | null>("snip_get_frame");
  },

  async snipCommit(params: {
    captureId: string;
    xNorm: number;
    yNorm: number;
    wNorm: number;
    hNorm: number;
    action: SnipAction;
  }): Promise<void> {
    if (!isTauriRuntime()) {
      mockBackend.handleSnipCommit(params.action);
      return;
    }
    await invoke("snip_commit", params);
  },

  async snipCancel(captureId?: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("snip_cancel", { captureId: captureId ?? null });
  },

  async hideCurrentWindow(): Promise<void> {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().hide();
  },
};
