import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowUpRight,
  CornerDownLeft,
  EyeOff,
  PenLine,
  Pin,
  PinOff,
  Scissors,
  Star,
  X,
} from "lucide-react";
import { BrandMark } from "../components/BrandMark";
import { ToastHost } from "../components/ToastHost";
import { TranslationResultPanel } from "../components/TranslationResultPanel";
import { applyDocumentAppearance, formatError, useToast } from "../shared/hooks";
import { ipc, reduceSessionEvent, type SessionState } from "../shared/ipc";
import {
  DEFAULT_SCENARIOS,
  getLanguageLabel,
  getSourceKindLabel,
  LANGUAGE_OPTIONS,
} from "../shared/presets";
import { stopSpeaking } from "../shared/tts";
import type { LanguageCode, UiPreferencesDto } from "../shared/types";

const FALLBACK_PREFS: UiPreferencesDto = {
  theme: "light",
  fontScale: "md",
  enableMachine: true,
  incognito: false,
  popupAutoHide: false,
  snipBehavior: "confirm",
  defaultTargetLang: "auto",
  defaultScenarioId: "translate",
  scenarios: DEFAULT_SCENARIOS,
  activeTextModelLabel: "AI",
  activeVisionModelLabel: "AI",
  cloudPausedReason: null,
};

export const PopupApp: React.FC = () => {
  const { toast, showToast } = useToast();
  const [session, setSession] = useState<SessionState>({
    sessionId: "",
    lastSeq: 0,
    snapshot: null,
    preferences: FALLBACK_PREFS,
  });
  const [pinned, setPinned] = useState(false);
  const [editingSource, setEditingSource] = useState(false);
  const [draftText, setDraftText] = useState("");
  const [imageExpanded, setImageExpanded] = useState(false);
  const editorRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    let active = true;
    let dispose: (() => void) | undefined;
    let retryTimer: ReturnType<typeof setTimeout> | undefined;
    const retryDelays = [120, 300, 600];

    const connect = (attempt: number) => {
      void ipc
        .attachSession(
          (initial) => {
            if (!active) return;
            applyDocumentAppearance(initial.preferences.theme, initial.preferences.fontScale);
            setSession({
              sessionId: initial.sessionId,
              lastSeq: initial.watermark,
              snapshot: initial.activeSnapshot,
              preferences: initial.preferences,
            });
          },
          (envelope) => {
            if (!active) return;
            setSession((prev) => reduceSessionEvent(prev, envelope));
          },
        )
        .then((attached) => {
          if (!active) {
            attached.dispose();
            return;
          }
          dispose = attached.dispose;
        })
        .catch((err) => {
          if (!active) return;
          if (attempt < retryDelays.length) {
            retryTimer = setTimeout(() => connect(attempt + 1), retryDelays[attempt]);
            return;
          }
          showToast(`连接会话失败：${formatError(err)}`, "err");
        });
    };

    connect(0);

    return () => {
      active = false;
      clearTimeout(retryTimer);
      dispose?.();
      stopSpeaking();
    };
  }, [showToast]);

  useEffect(() => {
    applyDocumentAppearance(session.preferences.theme, session.preferences.fontScale);
  }, [session.preferences.theme, session.preferences.fontScale]);

  const snapshot = session.snapshot;
  const scenarios =
    session.preferences.scenarios.length > 0
      ? session.preferences.scenarios
      : DEFAULT_SCENARIOS;

  useEffect(() => {
    if (snapshot && !editingSource) {
      setDraftText(snapshot.sourceText);
      setImageExpanded(false);
    }
  }, [snapshot?.requestId, snapshot?.sourceText, editingSource]);

  const handleClose = useCallback(async () => {
    stopSpeaking();
    if (snapshot?.status === "running") {
      await ipc.cancelTranslation(snapshot.requestId).catch(() => undefined);
    }
    await ipc.hideCurrentWindow();
  }, [snapshot]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (editingSource) {
          setEditingSource(false);
          return;
        }
        void handleClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [editingSource, handleClose]);

  const runTranslate = useCallback(
    async (opts: {
      text: string;
      targetLang?: LanguageCode;
      scenarioId?: string;
      bypassCache?: boolean;
    }) => {
      if (!opts.text.trim()) return;
      try {
        await ipc.translateText({
          text: opts.text,
          targetLang: opts.targetLang ?? snapshot?.targetLang ?? session.preferences.defaultTargetLang,
          scenarioId: opts.scenarioId ?? snapshot?.scenarioId ?? session.preferences.defaultScenarioId,
          bypassCache: opts.bypassCache ?? false,
          sourceKind: snapshot?.sourceKind ?? "selection",
        });
      } catch (err) {
        showToast(`发起翻译失败：${formatError(err)}`, "err");
      }
    },
    [snapshot, session.preferences, showToast],
  );

  const handleTogglePin = async () => {
    const next = !pinned;
    setPinned(next);
    await ipc.setPopupPinned(next).catch(() => undefined);
    showToast(next ? "已置顶固定，失焦不会收起" : "已取消固定");
  };

  const handleToggleStar = async () => {
    if (!snapshot?.historyId) {
      showToast(snapshot?.incognito ? "无痕模式下不写入生词本" : "译文完成后即可收藏");
      return;
    }
    const next = !snapshot.starred;
    try {
      await ipc.toggleHistoryStar(snapshot.historyId, next);
      setSession((prev) =>
        prev.snapshot
          ? { ...prev, snapshot: { ...prev.snapshot, starred: next } }
          : prev,
      );
      showToast(next ? "已加入生词本" : "已取消收藏", "ok");
    } catch (err) {
      showToast(`收藏操作失败：${formatError(err)}`, "err");
    }
  };

  const handleOpenEditor = () => {
    if (snapshot?.sourceKind === "snip") return;
    setDraftText(snapshot?.sourceText ?? "");
    setEditingSource((v) => !v);
    setTimeout(() => editorRef.current?.focus(), 0);
  };

  const handleSubmitDraft = async () => {
    setEditingSource(false);
    await runTranslate({ text: draftText, bypassCache: false });
  };

  const isSnip = snapshot?.sourceKind === "snip" || Boolean(snapshot?.imagePreviewDataUrl);
  const visibleScenarios = isSnip
    ? scenarios.filter((s) => s.supportsImage)
    : scenarios.filter((s) => s.id !== "ocr");

  return (
    <div className="popup-shell">
      <header className="popup-header" data-tauri-drag-region>
        <div className="popup-brand" data-tauri-drag-region>
          <BrandMark size={18} />
          <span
            className={`status-dot ${snapshot?.status ?? "idle"}`}
            title={snapshot?.status === "running" ? "翻译进行中" : "就绪"}
          />
        </div>

        <button
          type="button"
          className="popup-source-trigger"
          onClick={handleOpenEditor}
          title={
            isSnip
              ? "截屏视觉翻译"
              : snapshot?.sourceText
                ? `${snapshot.sourceText}\n\n点击展开编辑并重译`
                : "点击输入文本开始翻译"
          }
        >
          {snapshot?.sourceText
            ? snapshot.sourceText.replace(/\s+/g, " ")
            : "点击输入文本，或连按三次 Ctrl+C 划词翻译"}
        </button>

        <div className="popup-actions">
          <button
            type="button"
            className={`icon-btn sm ${pinned ? "active" : ""}`}
            onClick={() => void handleTogglePin()}
            title={pinned ? "取消固定" : "固定置顶（失焦不收起）"}
          >
            {pinned ? <Pin size={13} /> : <PinOff size={13} />}
          </button>
          <button
            type="button"
            className={`icon-btn sm ${snapshot?.starred ? "starred" : ""}`}
            disabled={!snapshot?.historyId}
            onClick={() => void handleToggleStar()}
            title={snapshot?.starred ? "取消收藏" : "收藏到生词本"}
          >
            <Star size={13} fill={snapshot?.starred ? "currentColor" : "none"} />
          </button>
          <button
            type="button"
            className="icon-btn sm"
            onClick={() => void ipc.openWorkbench("workbench", snapshot?.requestId)}
            title="在主工作台展开"
          >
            <ArrowUpRight size={14} />
          </button>
          <button
            type="button"
            className="icon-btn sm"
            onClick={() => void handleClose()}
            title="关闭并停止任务 (Esc)"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {session.preferences.cloudPausedReason && (
        <div className="banner warn" style={{ margin: "8px 10px 0" }}>
          <AlertTriangle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
          <div style={{ flex: 1 }}>
            <div>{session.preferences.cloudPausedReason}</div>
            <button
              type="button"
              className="btn sm"
              style={{ marginTop: 6 }}
              onClick={() => void ipc.openWorkbench("about")}
            >
              前往诊断与恢复
            </button>
          </div>
        </div>
      )}

      {editingSource && (
        <div className="popup-source-editor">
          <textarea
            ref={editorRef}
            className="textarea"
            value={draftText}
            onChange={(e) => setDraftText(e.target.value)}
            placeholder="输入或编辑需要翻译的文本…"
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                e.preventDefault();
                void handleSubmitDraft();
              }
            }}
          />
          <div className="popup-source-editor-foot">
            <span>Ctrl + Enter 立即翻译</span>
            <div className="inline-row">
              <button
                type="button"
                className="btn sm ghost"
                onClick={() => setEditingSource(false)}
              >
                取消
              </button>
              <button
                type="button"
                className="btn sm primary"
                disabled={!draftText.trim()}
                onClick={() => void handleSubmitDraft()}
              >
                <CornerDownLeft size={12} />
                <span>翻译</span>
              </button>
            </div>
          </div>
        </div>
      )}

      {snapshot?.imagePreviewDataUrl && (
        <div className="popup-image-strip">
          <img
            src={snapshot.imagePreviewDataUrl}
            alt="截屏预览"
            className={`popup-image-thumb ${imageExpanded ? "expanded" : ""}`}
            onClick={() => setImageExpanded((v) => !v)}
          />
          {!imageExpanded && (
            <div className="popup-image-meta">
              <span className="popup-image-title">冻结帧选区裁片</span>
              <span className="popup-image-hint">点击缩略图放大核对原图内容</span>
            </div>
          )}
        </div>
      )}

      <div className="popup-controls">
        <div className="popup-controls-group">
          {snapshot?.detectedLang && snapshot.detectedLang !== "auto" && (
            <span className="badge neutral">{getLanguageLabel(snapshot.detectedLang, true)}</span>
          )}
          <select
            aria-label="目标语言"
            className="select compact"
            value={snapshot?.targetLang ?? session.preferences.defaultTargetLang}
            onChange={(e) => {
              const nextLang = e.target.value as LanguageCode;
              if (snapshot && !isSnip) {
                void runTranslate({ text: snapshot.sourceText, targetLang: nextLang });
              }
            }}
          >
            {LANGUAGE_OPTIONS.map((lang) => (
              <option key={lang.code} value={lang.code}>
                → {lang.shortLabel}
              </option>
            ))}
          </select>
        </div>

        <div className="scenario-pills" role="tablist" aria-label="翻译场景">
          {visibleScenarios.slice(0, 4).map((sc) => {
            const active = (snapshot?.scenarioId ?? session.preferences.defaultScenarioId) === sc.id;
            return (
              <button
                key={sc.id}
                type="button"
                role="tab"
                aria-selected={active}
                className={`scenario-pill ${active ? "active" : ""}`}
                onClick={() => {
                  if (snapshot && !isSnip) {
                    void runTranslate({ text: snapshot.sourceText, scenarioId: sc.id });
                  }
                }}
              >
                {sc.name}
              </button>
            );
          })}
        </div>
      </div>

      {snapshot ? (
        <TranslationResultPanel
          snapshot={snapshot}
          onCancel={(lane) => void ipc.cancelTranslation(snapshot.requestId, lane)}
          onRetry={(bypassCache) => {
            if (!isSnip) {
              void runTranslate({ text: snapshot.sourceText, bypassCache });
            } else {
              void ipc.startSnip();
            }
          }}
          onOpenSettings={() => void ipc.openWorkbench("providers")}
        />
      ) : (
        <div className="empty-state" style={{ flex: 1 }}>
          <BrandMark size={34} />
          <div className="empty-state-title">随时开始即时翻译</div>
          <div className="empty-state-desc">
            在任意应用中选中文本连按三次 <span className="kbd">Ctrl+C</span>，或使用下方快捷方式开始。
          </div>
          <div className="empty-state-actions">
            <button
              type="button"
              className="btn primary popup-empty-btn"
              onClick={handleOpenEditor}
            >
              <PenLine size={13} />
              <span>直接输入文本</span>
            </button>
            <button
              type="button"
              className="btn popup-empty-btn"
              onClick={() => void ipc.startSnip()}
            >
              <Scissors size={13} />
              <span>截屏翻译</span>
            </button>
          </div>
        </div>
      )}

      <footer className="popup-footer">
        <div className="popup-footer-left">
          {snapshot && <span>{getSourceKindLabel(snapshot.sourceKind)}</span>}
          {session.preferences.incognito && (
            <span className="badge warn">
              <EyeOff size={10} />
              无痕
            </span>
          )}
        </div>
        <div className="popup-footer-right">
          <span>Esc 关闭</span>
          {!isSnip && <span>· 点击顶栏可改原文</span>}
        </div>
      </footer>

      <ToastHost toast={toast} />
    </div>
  );
};
