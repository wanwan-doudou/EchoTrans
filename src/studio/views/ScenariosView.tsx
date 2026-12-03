import React, { useEffect, useState } from "react";
import { Plus, RotateCcw, Save, Trash2 } from "lucide-react";
import { formatError } from "../../shared/hooks";
import { ipc } from "../../shared/ipc";
import { Select } from "../../components/Select";
import { SCENARIO_REASONING_OPTIONS } from "../../shared/presets";
import type { ReasoningEffort, ScenarioDto, SettingsSnapshotDto } from "../../shared/types";

interface ScenariosViewProps {
  settings: SettingsSnapshotDto;
  onSettingsUpdated: (next: SettingsSnapshotDto) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

export const ScenariosView: React.FC<ScenariosViewProps> = ({
  settings,
  onSettingsUpdated,
  showToast,
}) => {
  const [scenarios, setScenarios] = useState<ScenarioDto[]>(settings.scenarios);
  const [selectedId, setSelectedId] = useState<string>(settings.scenarios[0]?.id ?? "");
  const [saving, setSaving] = useState(false);

  // 仅在持久化的 settings.scenarios 引用变化时同步草稿，切换 selectedId 绝不覆盖新建/未保存编辑
  useEffect(() => {
    setScenarios(settings.scenarios);
    setSelectedId((prev) =>
      settings.scenarios.some((s) => s.id === prev) ? prev : (settings.scenarios[0]?.id ?? ""),
    );
  }, [settings.scenarios]);

  const current = scenarios.find((s) => s.id === selectedId) ?? scenarios[0];

  const updateCurrent = (patch: Partial<ScenarioDto>) => {
    if (!current) return;
    setScenarios((prev) => prev.map((s) => (s.id === current.id ? { ...s, ...patch } : s)));
  };

  const handleAdd = () => {
    const created: ScenarioDto = {
      id: `custom-${Date.now().toString(36)}`,
      name: "自定义场景",
      description: "适合特定领域术语或固定输出风格",
      systemPrompt:
        "你是专业翻译顾问：请将原文准确翻译为指定目标语言，注重专业术语一致性与流畅度。",
      temperature: 0.3,
      reasoningEffort: null,
      builtin: false,
      supportsImage: true,
    };
    setScenarios((prev) => [...prev, created]);
    setSelectedId(created.id);
  };

  const handleDelete = () => {
    if (!current || current.builtin) return;
    const nextList = scenarios.filter((s) => s.id !== current.id);
    setScenarios(nextList);
    setSelectedId(nextList[0]?.id ?? "");
  };

  const handleSave = async () => {
    if (scenarios.some((s) => !s.name.trim() || !s.systemPrompt.trim())) {
      showToast("场景名称与系统提示词不能为空", "err");
      return;
    }
    setSaving(true);
    try {
      const next = await ipc.patchSettings({
        expectedRevision: settings.revision,
        scenarios,
      });
      onSettingsUpdated(next);
      showToast("翻译场景已保存并同步到悬浮窗", "ok");
    } catch (err) {
      showToast(`保存场景失败：${formatError(err)}`, "err");
    } finally {
      setSaving(false);
    }
  };

  const handleReset = async () => {
    try {
      const next = await ipc.resetDefaultScenarios();
      onSettingsUpdated(next);
      showToast("已恢复默认内置翻译场景", "ok");
    } catch (err) {
      showToast(`恢复失败：${formatError(err)}`, "err");
    }
  };

  return (
    <div className="studio-container">
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">翻译场景与系统提示词</h2>
            <p className="panel-subtitle">
              在悬浮窗和工作台一键切换不同翻译模式；目标语言由系统统一注入，提示词专注语气与输出结构。
            </p>
          </div>
          <div className="inline-row">
            <button type="button" className="btn sm ghost" onClick={() => void handleReset()}>
              <RotateCcw size={12} />
              <span>恢复默认</span>
            </button>
            <button type="button" className="btn sm" onClick={handleAdd}>
              <Plus size={13} />
              <span>新建场景</span>
            </button>
            <button
              type="button"
              className="btn primary sm"
              disabled={saving}
              onClick={() => void handleSave()}
            >
              <Save size={13} />
              <span>{saving ? "保存中…" : "保存场景"}</span>
            </button>
          </div>
        </div>

        <div className="panel-body">
          <div className="providers-grid">
            <div className="provider-list">
              {scenarios.map((sc) => (
                <button
                  key={sc.id}
                  type="button"
                  className={`provider-row ${current?.id === sc.id ? "active" : ""}`}
                  onClick={() => setSelectedId(sc.id)}
                >
                  <div className="provider-row-top">
                    <span className="provider-row-name">{sc.name}</span>
                    <span className={`badge ${sc.builtin ? "neutral" : "ai"}`}>
                      {sc.builtin ? "内置" : "自定义"}
                    </span>
                  </div>
                  <div className="provider-row-model">{sc.description}</div>
                </button>
              ))}
            </div>

            {current && (
              <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                <div className="form-grid">
                  <div className="form-span-2">
                    <label className="field-label" htmlFor="sc-name">
                      场景名称
                    </label>
                    <input
                      id="sc-name"
                      className="input"
                      value={current.name}
                      onChange={(e) => updateCurrent({ name: e.target.value })}
                    />
                  </div>
                  <div>
                    <label className="field-label" htmlFor="sc-temp">
                      温度覆盖（留空跟随模型默认）
                    </label>
                    <input
                      id="sc-temp"
                      type="number"
                      min="0"
                      max="2"
                      step="0.1"
                      className="input tabular"
                      value={current.temperature ?? ""}
                      onChange={(e) => {
                        const raw = e.target.value.trim();
                        const n = Number(raw);
                        updateCurrent({
                          temperature: raw !== "" && Number.isFinite(n) ? n : null,
                        });
                      }}
                      placeholder="跟随模型默认"
                    />
                  </div>
                  <div>
                    <label className="field-label" htmlFor="sc-reasoning">
                      推理强度覆盖
                    </label>
                    <Select
                      id="sc-reasoning"
                      aria-label="推理强度覆盖"
                      value={current.reasoningEffort ?? ""}
                      options={SCENARIO_REASONING_OPTIONS}
                      onChange={(value) => updateCurrent({ reasoningEffort: (value || null) as ReasoningEffort | null })}
                    />
                  </div>
                  <div className="form-span-2">
                    <label className="field-label" htmlFor="sc-desc">
                      简短说明
                    </label>
                    <input
                      id="sc-desc"
                      className="input"
                      value={current.description}
                      onChange={(e) => updateCurrent({ description: e.target.value })}
                    />
                  </div>
                  <div className="form-span-2">
                    <label className="field-label" htmlFor="sc-prompt">
                      系统提示词
                    </label>
                    <textarea
                      id="sc-prompt"
                      rows={6}
                      className="textarea"
                      value={current.systemPrompt}
                      onChange={(e) => updateCurrent({ systemPrompt: e.target.value })}
                    />
                  </div>
                </div>

                <div className="setting-row">
                  <div className="setting-row-info">
                    <div className="setting-row-title">适用于截屏视觉识别</div>
                    <div className="setting-row-desc">
                      开启后在截屏结果弹窗的快捷场景栏中展示该场景。
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={current.supportsImage}
                    className="switch"
                    onClick={() => updateCurrent({ supportsImage: !current.supportsImage })}
                  />
                </div>

                {!current.builtin && (
                  <div style={{ display: "flex", justifyContent: "flex-end" }}>
                    <button
                      type="button"
                      className="btn sm danger"
                      onClick={handleDelete}
                    >
                      <Trash2 size={12} />
                      <span>删除该自定义场景</span>
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
};
