export type ThemeMode = "system" | "light" | "dark";
export type FontScale = "sm" | "md" | "lg";
export type ProtocolKind =
  | "openai_chat"
  | "openai_responses"
  | "anthropic"
  | "gemini"
  | "ollama";
export type ReasoningEffort = "none" | "minimal" | "low" | "medium" | "high" | "default";
export type ProxyMode = "system" | "direct" | "manual";
export type SnipBehavior = "confirm" | "instant";
export type SourceKind = "selection" | "clipboard" | "snip" | "workbench";
export type LanguageCode =
  | "auto"
  | "zh-CN"
  | "zh-TW"
  | "en"
  | "ja"
  | "ko"
  | "fr"
  | "de"
  | "es"
  | "ru";
export type ConfigHealthStatus =
  | "fresh_install"
  | "loaded"
  | "recovered_from_backup"
  | "corrupted"
  | "unsupported_future_version";
export type LaneId = "machine" | "ai";
export type LaneStatus =
  | "idle"
  | "queued"
  | "running"
  | "succeeded"
  | "failed"
  | "cancelled";
export type RequestStatus =
  | "idle"
  | "capturing"
  | "running"
  | "succeeded"
  | "partial"
  | "failed"
  | "cancelled";

export interface ScenarioDto {
  id: string;
  name: string;
  description: string;
  systemPrompt: string;
  temperature: number | null;
  reasoningEffort?: ReasoningEffort | null;
  builtin: boolean;
  supportsImage: boolean;
}

export interface UiPreferencesDto {
  theme: ThemeMode;
  fontScale: FontScale;
  enableMachine: boolean;
  incognito: boolean;
  popupAutoHide: boolean;
  snipBehavior: SnipBehavior;
  defaultTargetLang: LanguageCode;
  defaultScenarioId: string;
  scenarios: ScenarioDto[];
  activeTextModelLabel: string;
  activeVisionModelLabel: string;
  cloudPausedReason: string | null;
}

export interface ProviderDto {
  id: string;
  name: string;
  presetId: string;
  protocol: ProtocolKind;
  baseUrl: string;
  defaultModel: string;
  temperature: number;
  reasoningEffort: ReasoningEffort;
  hasSecret: boolean;
  secretMask: string | null;
  enabled: boolean;
}

export interface ProviderInputDto {
  id: string;
  name: string;
  presetId: string;
  protocol: ProtocolKind;
  baseUrl: string;
  defaultModel: string;
  temperature: number;
  reasoningEffort: ReasoningEffort;
  enabled: boolean;
  secretAction: "keep" | "set" | "clear";
  secretValue?: string | null;
}

export interface ModelRoutingDto {
  textProviderId: string | null;
  textModel: string;
  visionProviderId: string | null;
  visionModel: string;
  enableMachine: boolean;
}

export interface ShortcutsConfigDto {
  tripleCopyEnabled: boolean;
  tripleCopyWindowMs: number;
  clipboardFallbackEnabled: boolean;
  snipHotkey: string;
  workbenchHotkey: string;
  clipboardHotkey: string;
}

export interface BehaviorConfigDto {
  theme: ThemeMode;
  fontScale: FontScale;
  popupAutoHide: boolean;
  autoCopyAiResult: boolean;
  snipBehavior: SnipBehavior;
  incognito: boolean;
  historyRetentionDays: number;
  autostart: boolean;
  proxyMode: ProxyMode;
  manualProxyUrl: string;
  defaultTargetLang: LanguageCode;
  defaultScenarioId: string;
}

export interface SettingsSnapshotDto {
  schemaVersion: number;
  revision: number;
  configHealth: ConfigHealthStatus;
  healthMessage: string | null;
  providers: ProviderDto[];
  routing: ModelRoutingDto;
  scenarios: ScenarioDto[];
  shortcuts: ShortcutsConfigDto;
  behavior: BehaviorConfigDto;
}

export interface SettingsPatchDto {
  expectedRevision?: number;
  routing?: ModelRoutingDto;
  shortcuts?: ShortcutsConfigDto;
  behavior?: BehaviorConfigDto;
  scenarios?: ScenarioDto[];
}

export interface LaneSnapshotDto {
  lane: LaneId;
  label: string;
  status: LaneStatus;
  text: string;
  reasoning: string;
  error: string | null;
  errorCode: string | null;
  latencyMs: number | null;
  firstTokenMs: number | null;
  fromCache: boolean;
}

export interface TranslationSnapshotDto {
  requestId: string;
  sourceKind: SourceKind;
  sourceText: string;
  imagePreviewDataUrl: string | null;
  detectedLang: LanguageCode;
  targetLang: LanguageCode;
  scenarioId: string;
  status: RequestStatus;
  incognito: boolean;
  historyId: string | null;
  starred: boolean;
  truncated: boolean;
  originalCharCount: number;
  createdAtMs: number;
  lanes: {
    machine?: LaneSnapshotDto;
    ai: LaneSnapshotDto;
  };
}

export type SessionEventPayload =
  | { type: "requestStarted"; snapshot: TranslationSnapshotDto }
  | { type: "laneUpdated"; lane: LaneSnapshotDto }
  | {
      type: "laneDelta";
      lane: LaneId;
      textDelta: string;
      reasoningDelta: string;
      firstTokenMs: number | null;
    }
  | { type: "laneFinished"; lane: LaneSnapshotDto }
  | { type: "requestFinished"; snapshot: TranslationSnapshotDto }
  | { type: "preferencesChanged"; preferences: UiPreferencesDto };

export interface SessionEventEnvelope {
  v: 1;
  sessionId: string;
  requestId: string | null;
  seq: number;
  payload: SessionEventPayload;
}

export interface SessionAttachResult {
  sessionId: string;
  watermark: number;
  activeSnapshot: TranslationSnapshotDto | null;
  preferences: UiPreferencesDto;
}

export interface HistoryItemDto {
  id: string;
  createdAtMs: number;
  sourceKind: SourceKind;
  sourceText: string;
  detectedLang: LanguageCode;
  targetLang: LanguageCode;
  scenarioId: string;
  scenarioName: string;
  mtText: string | null;
  aiText: string;
  reasoningText: string | null;
  providerName: string;
  modelId: string;
  latencyMs: number | null;
  starred: boolean;
  tags: string[];
}

export interface HistoryQueryDto {
  query?: string;
  starredOnly?: boolean;
  sourceKind?: SourceKind | null;
  limit?: number;
  offset?: number;
}

export interface HistoryPageDto {
  items: HistoryItemDto[];
  total: number;
  starredTotal: number;
}

export interface ProviderProbeResultDto {
  ok: boolean;
  stage: "config" | "network" | "auth" | "model" | "response" | "ok";
  latencyMs: number;
  sampleOutput: string | null;
  message: string;
}

export interface SnipFrameDto {
  captureId: string;
  requestId: string;
  width: number;
  height: number;
  scaleFactor: number;
  behavior: SnipBehavior;
  previewDataUrl: string;
}

export interface DiagnosticsLogItem {
  timestampMs: number;
  level: "info" | "warn" | "error";
  target: string;
  message: string;
}

export interface DiagnosticsDto {
  appVersion: string;
  configPath: string;
  configHealth: ConfigHealthStatus;
  healthMessage: string | null;
  secretStoreBackend: string;
  hotkeyListenerRunning: boolean;
  hotkeyError: string | null;
  autostartEnabled: boolean;
  proxyMode: ProxyMode;
  historyCount: number;
  cacheCount: number;
  recentLogs: DiagnosticsLogItem[];
}

export type SnipAction = "translate" | "ocr" | "copy";
export type StudioTab =
  | "workbench"
  | "history"
  | "providers"
  | "scenarios"
  | "shortcuts"
  | "about";
