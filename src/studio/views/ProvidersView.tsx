import React, { useEffect, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  RefreshCw,
  Save,
  ShieldCheck,
  Trash2,
  XCircle,
} from "lucide-react";
import { formatError } from "../../shared/hooks";
import { ipc } from "../../shared/ipc";
import { PROTOCOL_OPTIONS, PROVIDER_PRESETS, REASONING_EFFORT_OPTIONS } from "../../shared/presets";
import { Select } from "../../components/Select";
import type {
  ModelRoutingDto,
  ProtocolKind,
  ReasoningEffort,
  ProviderDto,
  ProviderInputDto,
  ProviderProbeResultDto,
  SettingsSnapshotDto,
} from "../../shared/types";

interface ProvidersViewProps {
  settings: SettingsSnapshotDto;
  onSettingsUpdated: (next: SettingsSnapshotDto) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

interface ProviderDraft {
  id: string;
  isNew: boolean;
  name: string;
  presetId: string;
  protocol: ProtocolKind;
  baseUrl: string;
  defaultModel: string;
  temperature: string;
  reasoningEffort: ReasoningEffort;
  enabled: boolean;
  hasSecret: boolean;
  secretMask: string | null;
  secretInput: string;
  secretCleared: boolean;
}

function toDraft(p: ProviderDto): ProviderDraft {
  return {
    id: p.id,
    isNew: false,
    name: p.name,
    presetId: p.presetId,
    protocol: p.protocol,
    baseUrl: p.baseUrl,
    defaultModel: p.defaultModel,
    temperature: String(p.temperature),
    reasoningEffort: p.reasoningEffort ?? "none",
    enabled: p.enabled,
    hasSecret: p.hasSecret,
    secretMask: p.secretMask,
    secretInput: "",
    secretCleared: false,
  };
}

function fromPreset(presetId: string): ProviderDraft {
  const preset = PROVIDER_PRESETS.find((p) => p.id === presetId) ?? PROVIDER_PRESETS[0];
  return {
    id: `prov-${Date.now().toString(36)}`,
    isNew: true,
    name: preset.name,
    presetId: preset.id,
    protocol: preset.protocol,
    baseUrl: preset.baseUrl,
    defaultModel: preset.defaultModel,
    temperature: "0.3",
    reasoningEffort: "none",
    enabled: true,
    hasSecret: false,
    secretMask: null,
    secretInput: "",
    secretCleared: false,
  };
}

export const ProvidersView: React.FC<ProvidersViewProps> = ({
  settings,
  onSettingsUpdated,
  showToast,
}) => {
  const [routing, setRouting] = useState<ModelRoutingDto>(settings.routing);
  const [selectedId, setSelectedId] = useState<string>(settings.providers[0]?.id ?? "");
  const [draft, setDraft] = useState<ProviderDraft>(() =>
    settings.providers[0] ? toDraft(settings.providers[0]) : fromPreset("deepseek"),
  );
  const [showSecret, setShowSecret] = useState(false);
  const [savingRouting, setSavingRouting] = useState(false);
  const [savingProvider, setSavingProvider] = useState(false);
  const [probing, setProbing] = useState(false);
  const [probeResult, setProbeResult] = useState<ProviderProbeResultDto | null>(null);
  const [loadingModels, setLoadingModels] = useState(false);
  const [fetchedModels, setFetchedModels] = useState<string[]>([]);

  useEffect(() => {
    setRouting(settings.routing);
  }, [settings.routing]);

  const selectProvider = (provider: ProviderDto) => {
    setSelectedId(provider.id);
    setDraft(toDraft(provider));
    setShowSecret(false);
    setProbeResult(null);
    setFetchedModels([]);
  };

  const buildInputDto = (): ProviderInputDto => {
    const parsedTemp = Number(draft.temperature);
    const temp = Number.isFinite(parsedTemp) ? Math.min(2, Math.max(0, parsedTemp)) : 0.3;
    let secretAction: ProviderInputDto["secretAction"] = "keep";
    let secretValue: string | null = null;
    if (draft.secretInput.trim().length > 0) {
      secretAction = "set";
      secretValue = draft.secretInput.trim();
    } else if (draft.secretCleared) {
      secretAction = "clear";
    }
    return {
      id: draft.id,
      name: draft.name.trim() || "未命名服务商",
      presetId: draft.presetId,
      protocol: draft.protocol,
      baseUrl: draft.baseUrl.trim(),
      defaultModel: draft.defaultModel.trim(),
      temperature: temp,
      reasoningEffort: draft.reasoningEffort,
      enabled: draft.enabled,
      secretAction,
      secretValue,
    };
  };

  const handleSaveRouting = async (override?: ModelRoutingDto) => {
    const target = override ?? routing;
    const normalized: ModelRoutingDto = {
      ...target,
      textModel: target.textModel.trim(),
      visionModel: target.visionModel.trim(),
    };
    setSavingRouting(true);
    try {
      const next = await ipc.patchSettings({
        expectedRevision: settings.revision,
        routing: normalized,
      });
      onSettingsUpdated(next);
      showToast("模型角色路由已保存", "ok");
    } catch (err) {
      showToast(`保存路由失败：${formatError(err)}`, "err");
    } finally {
      setSavingRouting(false);
    }
  };

  const handleSaveProvider = async () => {
    const payload = buildInputDto();
    if (!payload.baseUrl) {
      showToast("接口地址不能为空", "err");
      return;
    }
    const prevRouting = settings.routing;
    setSavingProvider(true);
    try {
      const next = await ipc.upsertProvider(payload);
      onSettingsUpdated(next);
      const saved = next.providers.find((p) => p.id === payload.id);
      if (saved) {
        setSelectedId(saved.id);
        setDraft(toDraft(saved));
      }
      const syncedRouting =
        next.routing.textModel !== prevRouting.textModel ||
        next.routing.visionModel !== prevRouting.visionModel;
      showToast(
        syncedRouting ? "服务商与凭据已安全保存，并已同步更新路由模型" : "服务商与凭据已安全保存",
        "ok",
      );
    } catch (err) {
      showToast(`保存服务商失败：${formatError(err)}`, "err");
    } finally {
      setSavingProvider(false);
    }
  };

  const handleDeleteProvider = async () => {
    if (draft.isNew) {
      const fallback = settings.providers[0];
      if (fallback) selectProvider(fallback);
      return;
    }
    try {
      const next = await ipc.deleteProvider(draft.id);
      onSettingsUpdated(next);
      const fallback = next.providers[0];
      if (fallback) {
        selectProvider(fallback);
      } else {
        setSelectedId("");
        setDraft(fromPreset("deepseek"));
      }
      showToast("已删除服务商并清除关联凭据");
    } catch (err) {
      showToast(`删除失败：${formatError(err)}`, "err");
    }
  };

  const handleProbe = async () => {
    setProbing(true);
    setProbeResult(null);
    try {
      const res = await ipc.probeProvider(buildInputDto(), draft.defaultModel.trim() || undefined);
      setProbeResult(res);
    } catch (err) {
      setProbeResult({
        ok: false,
        stage: "network",
        latencyMs: 0,
        sampleOutput: null,
        message: formatError(err),
      });
    } finally {
      setProbing(false);
    }
  };

  const handleListModels = async () => {
    setLoadingModels(true);
    try {
      const models = await ipc.listProviderModels(buildInputDto());
      setFetchedModels(models);
      showToast(`已拉取 ${models.length} 个可用模型`, "ok");
    } catch (err) {
      showToast(`拉取模型列表失败：${formatError(err)}`, "err");
    } finally {
      setLoadingModels(false);
    }
  };

  const textRouteProvider = settings.providers.find((p) => p.id === routing.textProviderId) ?? null;
  const visionRouteProvider =
    settings.providers.find((p) => p.id === routing.visionProviderId) ?? null;
  const savedProvider = draft.isNew
    ? null
    : settings.providers.find((p) => p.id === draft.id) ?? null;
  const savedDefaultModel = savedProvider?.defaultModel.trim() ?? "";
  const staleTextRoute =
    Boolean(savedProvider && savedDefaultModel) &&
    settings.routing.textProviderId === draft.id &&
    settings.routing.textModel.trim() !== "" &&
    settings.routing.textModel.trim() !== savedDefaultModel;
  const staleVisionRoute =
    Boolean(savedProvider && savedDefaultModel) &&
    settings.routing.visionProviderId === draft.id &&
    settings.routing.visionModel.trim() !== "" &&
    settings.routing.visionModel.trim() !== savedDefaultModel;
  const staleRouteLabels = [
    staleTextRoute ? `文本（${settings.routing.textModel.trim()}）` : null,
    staleVisionRoute ? `视觉（${settings.routing.visionModel.trim()}）` : null,
  ].filter((item): item is string => item !== null);

  return (
    <div className="studio-container">
      {/* 模型角色路由分配 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">模型角色路由</h2>
            <p className="panel-subtitle">
              文本翻译与截屏视觉独立分配模型，兼顾日常查词的极速低价与图文识别的高准确度。
            </p>
          </div>
          <button
            type="button"
            className="btn primary sm"
            disabled={savingRouting}
            onClick={() => void handleSaveRouting()}
          >
            <Save size={13} />
            <span>{savingRouting ? "保存中…" : "应用路由"}</span>
          </button>
        </div>

        <div className="panel-body">
          <div className="form-grid">
            <div>
              <label className="field-label" htmlFor="route-text-provider">
                文本翻译服务商
              </label>
              <Select
                id="route-text-provider"
                aria-label="文本翻译服务商"
                value={routing.textProviderId ?? ""}
                options={[{ value: "", label: "未选择" }, ...settings.providers.map((p) => ({ value: p.id, label: p.name }))]}
                onChange={(value) => {
                  const id = value || null;
                  const found = settings.providers.find((p) => p.id === id);
                  setRouting((prev) => ({
                    ...prev,
                    textProviderId: id,
                    textModel: found?.defaultModel ?? "",
                  }));
                }}
              />
            </div>

            <div>
              <div className="inline-row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
                <label className="field-label" htmlFor="route-text-model" style={{ marginBottom: 0 }}>
                  文本翻译模型名
                </label>
                {textRouteProvider?.defaultModel.trim() &&
                  routing.textModel.trim() !== textRouteProvider.defaultModel.trim() && (
                    <button
                      type="button"
                      className="btn sm ghost"
                      style={{ height: 22, padding: "0 6px", fontSize: 11 }}
                      onClick={() =>
                        setRouting((prev) => ({
                          ...prev,
                          textModel: textRouteProvider.defaultModel,
                        }))
                      }
                    >
                      同步默认模型
                    </button>
                  )}
              </div>
              <input
                id="route-text-model"
                className="input mono"
                value={routing.textModel}
                onChange={(e) => setRouting((prev) => ({ ...prev, textModel: e.target.value }))}
                placeholder={
                  textRouteProvider?.defaultModel.trim()
                    ? `留空跟随默认（${textRouteProvider.defaultModel}）`
                    : "如 deepseek-v4-flash / gpt-5.5-mini"
                }
              />
            </div>

            <div>
              <div className="inline-row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
                <label className="field-label" htmlFor="route-vision-provider" style={{ marginBottom: 0 }}>
                  截屏视觉服务商（独立绑定，不静默回退）
                </label>
                {routing.textProviderId && routing.visionProviderId !== routing.textProviderId && (
                  <button
                    type="button"
                    className="btn sm ghost"
                    style={{ height: 22, padding: "0 6px", fontSize: 11 }}
                    onClick={() =>
                      setRouting((prev) => ({
                        ...prev,
                        visionProviderId: prev.textProviderId,
                        visionModel: prev.textModel,
                      }))
                    }
                  >
                    同文本服务商
                  </button>
                )}
              </div>
              <Select
                id="route-vision-provider"
                aria-label="截屏视觉服务商"
                value={routing.visionProviderId ?? ""}
                options={[{ value: "", label: "未配置（停用截屏视觉）" }, ...settings.providers.map((p) => ({ value: p.id, label: p.name }))]}
                onChange={(value) => {
                  const id = value || null;
                  const found = settings.providers.find((p) => p.id === id);
                  setRouting((prev) => ({
                    ...prev,
                    visionProviderId: id,
                    visionModel: found?.defaultModel ?? "",
                  }));
                }}
              />
            </div>

            <div>
              <div className="inline-row" style={{ justifyContent: "space-between", marginBottom: 6 }}>
                <label className="field-label" htmlFor="route-vision-model" style={{ marginBottom: 0 }}>
                  截屏视觉模型名
                </label>
                {visionRouteProvider?.defaultModel.trim() &&
                  routing.visionModel.trim() !== visionRouteProvider.defaultModel.trim() && (
                    <button
                      type="button"
                      className="btn sm ghost"
                      style={{ height: 22, padding: "0 6px", fontSize: 11 }}
                      onClick={() =>
                        setRouting((prev) => ({
                          ...prev,
                          visionModel: visionRouteProvider.defaultModel,
                        }))
                      }
                    >
                      同步默认模型
                    </button>
                  )}
              </div>
              <input
                id="route-vision-model"
                className="input mono"
                value={routing.visionModel}
                onChange={(e) => setRouting((prev) => ({ ...prev, visionModel: e.target.value }))}
                placeholder={
                  visionRouteProvider?.defaultModel.trim()
                    ? `留空跟随默认（${visionRouteProvider.defaultModel}）`
                    : "推荐 qwen3.5-plus / gpt-5.5 / glm-4.5v"
                }
              />
            </div>
          </div>

          <div className="setting-row" style={{ paddingBottom: 0 }}>
            <div className="setting-row-info">
              <div className="setting-row-title">并行启用微软快速机器翻译对照</div>
              <div className="setting-row-desc">
                划词或工作台翻译时，微软免费接口百毫秒先出速译，与 AI 通道共享统一目标语种（截屏仅走视觉通道）。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={routing.enableMachine}
              className="switch"
              onClick={() => setRouting((prev) => ({ ...prev, enableMachine: !prev.enableMachine }))}
            />
          </div>
        </div>
      </section>

      {/* 服务商管理 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">服务商与凭据管理</h2>
            <p className="panel-subtitle">
              API Key 经系统级加密存储（Windows DPAPI），绝不明文写入配置文件或暴露给悬浮窗。
            </p>
          </div>
          <button
            type="button"
            className="btn sm"
            onClick={() => {
              const created = fromPreset("openai");
              setSelectedId(created.id);
              setDraft(created);
              setProbeResult(null);
              setFetchedModels([]);
            }}
          >
            <Plus size={13} />
            <span>新增服务商</span>
          </button>
        </div>

        <div className="panel-body">
          <div>
            <div className="field-label">快速从主流预设新建</div>
            <div className="preset-grid">
              {PROVIDER_PRESETS.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  className="preset-chip"
                  title={preset.note}
                  onClick={() => {
                    const created = fromPreset(preset.id);
                    setSelectedId(created.id);
                    setDraft(created);
                    setProbeResult(null);
                    setFetchedModels([]);
                  }}
                >
                  + {preset.name}
                </button>
              ))}
            </div>
          </div>

          <div className="providers-grid">
            <div className="provider-list">
              {settings.providers.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className={`provider-row ${selectedId === p.id && !draft.isNew ? "active" : ""}`}
                  onClick={() => selectProvider(p)}
                >
                  <div className="provider-row-top">
                    <span className="provider-row-name">{p.name}</span>
                    {p.hasSecret ? (
                      <span className="badge ok">已存密钥</span>
                    ) : p.protocol === "ollama" ? (
                      <span className="badge neutral">本地</span>
                    ) : (
                      <span className="badge warn">缺密钥</span>
                    )}
                  </div>
                  <div className="provider-row-model mono">{p.defaultModel || p.protocol}</div>
                </button>
              ))}

              {draft.isNew && (
                <div className="provider-row active">
                  <div className="provider-row-top">
                    <span className="provider-row-name">{draft.name || "新建服务商"}</span>
                    <span className="badge ai">未保存</span>
                  </div>
                  <div className="provider-row-model mono">{draft.defaultModel || draft.protocol}</div>
                </div>
              )}
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div className="form-grid">
                <div>
                  <label className="field-label" htmlFor="prov-name">
                    显示名称
                  </label>
                  <input
                    id="prov-name"
                    className="input"
                    value={draft.name}
                    onChange={(e) => setDraft((d) => ({ ...d, name: e.target.value }))}
                  />
                </div>

                <div>
                  <label className="field-label" htmlFor="prov-protocol">
                    接口协议
                  </label>
                  <Select
                    id="prov-protocol"
                    aria-label="接口协议"
                    value={draft.protocol}
                    options={PROTOCOL_OPTIONS.map((opt) => ({ value: opt.value, label: opt.label, description: opt.hint }))}
                    onChange={(value) =>
                      setDraft((d) => ({ ...d, protocol: value as ProtocolKind }))
                    }
                  />
                </div>

                <div className="form-span-2">
                  <label className="field-label" htmlFor="prov-url">
                    接口地址 (Base URL)
                  </label>
                  <input
                    id="prov-url"
                    className="input mono"
                    value={draft.baseUrl}
                    onChange={(e) => setDraft((d) => ({ ...d, baseUrl: e.target.value }))}
                    placeholder="https://api.openai.com/v1"
                  />
                </div>

                <div className="form-span-2">
                  <label className="field-label" htmlFor="prov-secret">
                    API Key
                    {draft.hasSecret && !draft.secretCleared && (
                      <span className="badge ok" style={{ marginLeft: 8 }}>
                        <ShieldCheck size={11} />
                        {draft.secretMask ?? "已加密存储"}
                      </span>
                    )}
                  </label>
                  <div className="inline-row">
                    <input
                      id="prov-secret"
                      type={showSecret ? "text" : "password"}
                      className="input mono"
                      value={draft.secretInput}
                      onChange={(e) =>
                        setDraft((d) => ({
                          ...d,
                          secretInput: e.target.value,
                          secretCleared: false,
                        }))
                      }
                      placeholder={
                        draft.protocol === "ollama"
                          ? "本地 Ollama 可留空"
                          : draft.hasSecret && !draft.secretCleared
                            ? "留空保持现有加密密钥不变，输入新值即可替换"
                            : "输入 API Key…"
                      }
                    />
                    <button
                      type="button"
                      className="icon-btn"
                      onClick={() => setShowSecret((s) => !s)}
                      title={showSecret ? "隐藏输入" : "显示输入"}
                    >
                      {showSecret ? <EyeOff size={15} /> : <Eye size={15} />}
                    </button>
                    {draft.hasSecret && !draft.secretCleared && (
                      <button
                        type="button"
                        className="btn sm ghost"
                        onClick={() =>
                          setDraft((d) => ({ ...d, secretInput: "", secretCleared: true }))
                        }
                      >
                        <KeyRound size={12} />
                        <span>清除</span>
                      </button>
                    )}
                  </div>
                </div>

                <div className="form-span-2">
                  <label className="field-label" htmlFor="prov-model">
                    默认模型
                  </label>
                  <div className="inline-row">
                    <input
                      id="prov-model"
                      className="input mono"
                      value={draft.defaultModel}
                      onChange={(e) => setDraft((d) => ({ ...d, defaultModel: e.target.value }))}
                      list="fetched-model-list"
                      placeholder="gpt-5.5-mini / qwen3.5-plus"
                    />
                    <datalist id="fetched-model-list">
                      {fetchedModels.map((m) => (
                        <option key={m} value={m} />
                      ))}
                    </datalist>
                    <button
                      type="button"
                      className="btn sm"
                      disabled={loadingModels || !draft.baseUrl.trim()}
                      onClick={() => void handleListModels()}
                      title="拉取该服务商可用模型列表"
                    >
                      <RefreshCw size={12} />
                      <span>拉取</span>
                    </button>
                  </div>
                  {staleRouteLabels.length > 0 && (
                    <div
                      className="field-hint inline-row"
                      style={{ justifyContent: "space-between", flexWrap: "wrap", gap: 6 }}
                    >
                      <span>
                        当前路由仍指定其他模型：{staleRouteLabels.join("、")}。
                      </span>
                      <button
                        type="button"
                        className="btn sm ghost"
                        style={{ height: 22, padding: "0 6px", fontSize: 11 }}
                        disabled={savingRouting}
                        onClick={() =>
                          void handleSaveRouting({
                            ...settings.routing,
                            textModel: staleTextRoute
                              ? savedDefaultModel
                              : settings.routing.textModel,
                            visionModel: staleVisionRoute
                              ? savedDefaultModel
                              : settings.routing.visionModel,
                          })
                        }
                      >
                        同步为 {savedDefaultModel}
                      </button>
                    </div>
                  )}
                </div>

                <div>
                  <label className="field-label" htmlFor="prov-temp">
                    温度 (0 ~ 2)
                  </label>
                  <input
                    id="prov-temp"
                    type="number"
                    min="0"
                    max="2"
                    step="0.1"
                    className="input tabular"
                    value={draft.temperature}
                    onChange={(e) => setDraft((d) => ({ ...d, temperature: e.target.value }))}
                  />
                </div>
                <div>
                  <label className="field-label" htmlFor="prov-reasoning">
                    推理强度
                  </label>
                  <Select
                    id="prov-reasoning"
                    aria-label="推理强度"
                    value={draft.reasoningEffort}
                    options={REASONING_EFFORT_OPTIONS}
                    onChange={(value) => setDraft((d) => ({ ...d, reasoningEffort: value as ReasoningEffort }))}
                  />
                  <div className="field-hint">仅对支持推理的模型和协议生效。</div>
                </div>
              </div>

              {fetchedModels.length > 0 && (
                <div>
                  <div className="field-label">点击选用已拉取模型（{fetchedModels.length}）</div>
                  <div className="preset-grid">
                    {fetchedModels.slice(0, 14).map((m) => (
                      <button
                        key={m}
                        type="button"
                        className="preset-chip mono"
                        onClick={() => setDraft((d) => ({ ...d, defaultModel: m }))}
                      >
                        {m}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              <div className="inline-row" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
                <div className="inline-row">
                  <button
                    type="button"
                    className="btn primary"
                    disabled={savingProvider}
                    onClick={() => void handleSaveProvider()}
                  >
                    <Save size={13} />
                    <span>{savingProvider ? "保存中…" : "保存服务商"}</span>
                  </button>
                  <button
                    type="button"
                    className="btn"
                    disabled={probing}
                    onClick={() => void handleProbe()}
                  >
                    <Activity size={13} />
                    <span>{probing ? "探测中…" : "测试草稿连通"}</span>
                  </button>
                </div>

                <button
                  type="button"
                  className="btn ghost"
                  style={{ color: "var(--status-err)" }}
                  onClick={() => void handleDeleteProvider()}
                >
                  <Trash2 size={13} />
                  <span>{draft.isNew ? "放弃新建" : "删除服务商"}</span>
                </button>
              </div>

              {probeResult && (
                <div className={`banner ${probeResult.ok ? "ok" : "err"}`}>
                  {probeResult.ok ? (
                    <CheckCircle2 size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                  ) : (
                    <XCircle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
                  )}
                  <div>
                    <div>
                      <strong>{probeResult.ok ? "探测通过" : `失败阶段：${probeResult.stage}`}</strong>
                      {probeResult.latencyMs > 0 && (
                        <span className="tabular"> · {probeResult.latencyMs}ms</span>
                      )}
                    </div>
                    <div>{probeResult.message}</div>
                    {probeResult.sampleOutput && (
                      <div style={{ marginTop: 4, opacity: 0.9 }}>
                        示例译文：{probeResult.sampleOutput}
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      </section>
    </div>
  );
};
