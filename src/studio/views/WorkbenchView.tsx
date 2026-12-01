import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  ImagePlus,
  Languages,
  Scissors,
  Send,
  Star,
  Trash2,
  Volume2,
  X,
} from "lucide-react";
import { BrandMark } from "../../components/BrandMark";
import { TranslationResultPanel } from "../../components/TranslationResultPanel";
import { formatError } from "../../shared/hooks";
import { ipc } from "../../shared/ipc";
import { LANGUAGE_OPTIONS } from "../../shared/presets";
import { isTtsSupported, toggleSpeak } from "../../shared/tts";
import type {
  LanguageCode,
  ScenarioDto,
  TranslationSnapshotDto,
  UiPreferencesDto,
} from "../../shared/types";

interface WorkbenchViewProps {
  snapshot: TranslationSnapshotDto | null;
  preferences: UiPreferencesDto;
  scenarios: ScenarioDto[];
  draftInput: string;
  onDraftInputChange: (value: string) => void;
  onOpenTab: (tab: "providers") => void;
  onStarChange: (historyId: string, starred: boolean) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

export const WorkbenchView: React.FC<WorkbenchViewProps> = ({
  snapshot,
  preferences,
  scenarios,
  draftInput,
  onDraftInputChange,
  onOpenTab,
  onStarChange,
  showToast,
}) => {
  const [targetLang, setTargetLang] = useState<LanguageCode>(
    snapshot?.targetLang ?? preferences.defaultTargetLang,
  );
  const [scenarioId, setScenarioId] = useState<string>(
    snapshot?.scenarioId ?? preferences.defaultScenarioId,
  );
  const userTouchedLangRef = useRef(false);
  const userTouchedScenarioRef = useRef(false);

  // 握手加载到持久化偏好后同步默认语言和场景，且不覆盖用户随后手动做出的选择
  useEffect(() => {
    if (!userTouchedLangRef.current && !snapshot) {
      setTargetLang(preferences.defaultTargetLang);
    }
  }, [preferences.defaultTargetLang, snapshot]);

  useEffect(() => {
    if (!userTouchedScenarioRef.current && !snapshot) {
      setScenarioId(preferences.defaultScenarioId);
    }
  }, [preferences.defaultScenarioId, snapshot]);

  const [pendingImage, setPendingImage] = useState<{
    dataUrl: string;
    base64: string;
    mimeType: string;
    name: string;
  } | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const attachImageFile = useCallback(
    (file: File) => {
      if (file.type !== "image/png" && file.type !== "image/jpeg" && file.type !== "image/jpg") {
        showToast("当前仅支持 PNG 或 JPEG 格式图片", "err");
        return;
      }
      if (file.size > 12 * 1024 * 1024) {
        showToast("图片超过 12MB 上限，请裁切或压缩后再试", "err");
        return;
      }
      const reader = new FileReader();
      reader.onload = () => {
        const dataUrl = String(reader.result ?? "");
        const comma = dataUrl.indexOf(",");
        if (comma < 0) return;
        setPendingImage({
          dataUrl,
          base64: dataUrl.slice(comma + 1),
          mimeType: file.type === "image/jpg" ? "image/jpeg" : file.type,
          name: file.name || "粘贴图片",
        });
      };
      reader.readAsDataURL(file);
    },
    [showToast],
  );

  const handleSubmit = useCallback(
    async (bypassCache = false) => {
      if (pendingImage) {
        try {
          await ipc.translateImage({
            imageBase64: pendingImage.base64,
            mimeType: pendingImage.mimeType,
            targetLang,
            scenarioId,
            bypassCache,
          });
        } catch (err) {
          showToast(`图片翻译失败：${formatError(err)}`, "err");
        }
        return;
      }

      if (!draftInput.trim()) return;
      try {
        await ipc.translateText({
          text: draftInput,
          targetLang,
          scenarioId,
          bypassCache,
          sourceKind: "workbench",
        });
      } catch (err) {
        showToast(`发起翻译失败：${formatError(err)}`, "err");
      }
    },
    [pendingImage, draftInput, targetLang, scenarioId, showToast],
  );

  const handlePaste = (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    for (const item of items) {
      if (item.type.startsWith("image/")) {
        const file = item.getAsFile();
        if (file) {
          e.preventDefault();
          attachImageFile(file);
          return;
        }
      }
    }
  };

  const handleToggleStar = async () => {
    if (!snapshot?.historyId) return;
    const next = !snapshot.starred;
    try {
      await ipc.toggleHistoryStar(snapshot.historyId, next);
      onStarChange(snapshot.historyId, next);
      showToast(next ? "已收藏到生词本" : "已取消收藏", "ok");
    } catch (err) {
      showToast(`收藏失败：${formatError(err)}`, "err");
    }
  };

  return (
    <div className="workbench-shell">
      <div className="workbench-toolbar">
        <div className="inline-row" style={{ flexWrap: "wrap" }}>
          <Languages size={15} style={{ color: "var(--accent-ai)" }} />
          <select
            aria-label="目标语言"
            className="select compact"
            value={targetLang}
            onChange={(e) => {
              userTouchedLangRef.current = true;
              setTargetLang(e.target.value as LanguageCode);
            }}
          >
            {LANGUAGE_OPTIONS.map((lang) => (
              <option key={lang.code} value={lang.code}>
                {lang.label}
              </option>
            ))}
          </select>

          <div className="segmented" role="tablist" aria-label="翻译场景">
            {scenarios.map((sc) => (
              <button
                key={sc.id}
                type="button"
                role="tab"
                aria-selected={scenarioId === sc.id}
                className={`segmented-item ${scenarioId === sc.id ? "active" : ""}`}
                onClick={() => {
                  userTouchedScenarioRef.current = true;
                  setScenarioId(sc.id);
                }}
                title={sc.description}
              >
                {sc.name}
              </button>
            ))}
          </div>
        </div>

        <div className="inline-row">
          <button
            type="button"
            className="btn sm"
            onClick={() => void ipc.startSnip()}
            title="呼出冻结帧截屏翻译"
          >
            <Scissors size={13} />
            <span>截屏翻译</span>
          </button>
          {snapshot?.historyId && (
            <button
              type="button"
              className={`icon-btn ${snapshot.starred ? "starred" : ""}`}
              onClick={() => void handleToggleStar()}
              title={snapshot.starred ? "取消收藏" : "加入生词本"}
            >
              <Star size={14} fill={snapshot.starred ? "currentColor" : "none"} />
            </button>
          )}
        </div>
      </div>

      <div className="workbench-split">
        <div
          className={`workbench-pane input-pane ${dragActive ? "workbench-drop-active" : ""}`}
          onDragOver={(e) => {
            e.preventDefault();
            setDragActive(true);
          }}
          onDragLeave={() => setDragActive(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragActive(false);
            const file = e.dataTransfer.files?.[0];
            if (file) attachImageFile(file);
          }}
        >
          <div className="workbench-input-wrap">
            {pendingImage && (
              <div className="workbench-img-preview">
                <img src={pendingImage.dataUrl} alt="待识别图片" />
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontSize: 13, fontWeight: 500 }}>{pendingImage.name}</div>
                  <div className="field-hint" style={{ marginTop: 2 }}>
                    将使用视觉通道（{preferences.activeVisionModelLabel}）识别并处理
                  </div>
                </div>
                <button
                  type="button"
                  className="icon-btn sm"
                  onClick={() => setPendingImage(null)}
                  title="移除图片"
                >
                  <X size={14} />
                </button>
              </div>
            )}

            <textarea
              className="workbench-textarea"
              value={draftInput}
              onChange={(e) => onDraftInputChange(e.target.value)}
              onPaste={handlePaste}
              placeholder="输入、粘贴任意外文或中文段落；也可直接 Ctrl+V 粘贴或拖入截图进行视觉翻译…"
              onKeyDown={(e) => {
                if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                  e.preventDefault();
                  void handleSubmit(false);
                }
              }}
            />
          </div>

          <div className="workbench-input-foot">
            <div className="inline-row">
              <input
                ref={fileInputRef}
                type="file"
                accept="image/png,image/jpeg"
                hidden
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (file) attachImageFile(file);
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                className="btn sm ghost"
                onClick={() => fileInputRef.current?.click()}
              >
                <ImagePlus size={14} />
                <span>图片</span>
              </button>
              {isTtsSupported() && (
                <button
                  type="button"
                  className="btn sm ghost"
                  disabled={!draftInput.trim()}
                  onClick={() => toggleSpeak("wb-src", draftInput)}
                >
                  <Volume2 size={14} />
                  <span>朗读原文</span>
                </button>
              )}
              {(draftInput || pendingImage) && (
                <button
                  type="button"
                  className="btn sm ghost"
                  onClick={() => {
                    onDraftInputChange("");
                    setPendingImage(null);
                  }}
                >
                  <Trash2 size={13} />
                  <span>清空</span>
                </button>
              )}
              <span className="lane-meta tabular">
                {draftInput.length > 0 ? `${draftInput.length} 字` : "Ctrl+Enter 提交"}
              </span>
            </div>

            <button
              type="button"
              className="btn primary"
              disabled={!draftInput.trim() && !pendingImage}
              onClick={() => void handleSubmit(false)}
            >
              <Send size={13} />
              <span>{pendingImage ? "识图处理" : "立即翻译"}</span>
            </button>
          </div>
        </div>

        <div className="workbench-pane output-pane">
          {snapshot ? (
            <TranslationResultPanel
              snapshot={snapshot}
              onCancel={(lane) => void ipc.cancelTranslation(snapshot.requestId, lane)}
              onRetry={(bypassCache) => void handleSubmit(Boolean(bypassCache))}
              onOpenSettings={() => onOpenTab("providers")}
            />
          ) : (
            <div className="empty-state" style={{ flex: 1 }}>
              <BrandMark size={38} />
              <div className="empty-state-title">双通道对照输出区</div>
              <div className="empty-state-desc">
                左侧输入文本或粘贴截图后，微软快译与 AI 流式译文将在此并行呈现；
                文本模型当前为 <strong>{preferences.activeTextModelLabel}</strong>。
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
