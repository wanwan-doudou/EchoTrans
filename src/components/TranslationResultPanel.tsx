import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  DatabaseZap,
  RotateCcw,
  Settings,
  Square,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useCopyFeedback } from "../shared/hooks";
import { formatLatency } from "../shared/presets";
import { isTtsSupported, subscribeTts, toggleSpeak } from "../shared/tts";
import type { LaneId, TranslationSnapshotDto } from "../shared/types";
import { MarkdownView } from "./MarkdownView";

interface TranslationResultPanelProps {
  snapshot: TranslationSnapshotDto;
  onCancel?: (lane?: LaneId) => void;
  onRetry?: (bypassCache?: boolean) => void;
  onOpenSettings?: () => void;
}

export const TranslationResultPanel: React.FC<TranslationResultPanelProps> = ({
  snapshot,
  onCancel,
  onRetry,
  onOpenSettings,
}) => {
  const { copiedKey, copyText } = useCopyFeedback();
  const [speakingKey, setSpeakingKey] = useState<string | null>(null);
  const [mtCollapsed, setMtCollapsed] = useState(false);

  useEffect(() => subscribeTts(setSpeakingKey), []);

  const mtLane = snapshot.lanes.machine;
  const aiLane = snapshot.lanes.ai;
  const ttsOk = isTtsSupported();

  const mtSpeakKey = `${snapshot.requestId}-mt`;
  const aiSpeakKey = `${snapshot.requestId}-ai`;

  return (
    <div className="result-stack">
      {snapshot.truncated && (
        <div className="banner warn" style={{ margin: "8px 12px 0" }}>
          <AlertTriangle size={15} style={{ flexShrink: 0, marginTop: 2 }} />
          <span>
            原文共 {snapshot.originalCharCount.toLocaleString()} 字，已按上限截取前段发送，避免过度消耗。
          </span>
        </div>
      )}

      {mtLane && (
        <section className="lane-panel machine" aria-label="机器翻译通道">
          <div className="lane-head">
            <div className="lane-head-left">
              <button
                type="button"
                className="icon-btn sm"
                onClick={() => setMtCollapsed((v) => !v)}
                title={mtCollapsed ? "展开机翻对照" : "折叠机翻对照"}
              >
                {mtCollapsed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
              </button>
              <span className="badge echo">{mtLane.label}</span>
              {mtLane.latencyMs !== null && (
                <span className="lane-meta tabular">{formatLatency(mtLane.latencyMs)}</span>
              )}
              {mtLane.status === "running" && <span className="lane-meta">速译中…</span>}
            </div>

            <div className="lane-tools">
              {ttsOk && (
                <button
                  type="button"
                  className={`icon-btn sm ${speakingKey === mtSpeakKey ? "active" : ""}`}
                  disabled={!mtLane.text}
                  onClick={() => toggleSpeak(mtSpeakKey, mtLane.text, snapshot.targetLang)}
                  title={speakingKey === mtSpeakKey ? "停止朗读" : "朗读机翻结果"}
                >
                  {speakingKey === mtSpeakKey ? <VolumeX size={13} /> : <Volume2 size={13} />}
                </button>
              )}
              <button
                type="button"
                className="icon-btn sm"
                disabled={!mtLane.text}
                onClick={() => void copyText("mt", mtLane.text)}
                title="复制机翻结果"
              >
                {copiedKey === "mt" ? <Check size={13} /> : <Copy size={13} />}
              </button>
            </div>
          </div>

          {!mtCollapsed && (
            <div className="lane-body">
              {mtLane.status === "running" && !mtLane.text && (
                <div className="skeleton-stack" aria-label="机器翻译加载中">
                  <div className="skeleton-line" style={{ width: "86%" }} />
                  <div className="skeleton-line" style={{ width: "58%" }} />
                </div>
              )}

              {mtLane.status === "failed" && (
                <div className="lane-error">
                  <span>{mtLane.error || "机器翻译通道暂不可用，不影响 AI 译文。"}</span>
                </div>
              )}

              {mtLane.text && <div className="lane-plain">{mtLane.text}</div>}
            </div>
          )}
        </section>
      )}

      <section className="lane-panel ai" aria-label="AI 翻译通道">
        <div className="lane-head">
          <div className="lane-head-left">
            <span className="badge ai">{aiLane.label || "AI 通道"}</span>
            {aiLane.fromCache && (
              <span className="badge ok" title="命中本地精准翻译缓存，点击重新生成可绕过缓存">
                <DatabaseZap size={11} />
                缓存命中
              </span>
            )}
            {aiLane.firstTokenMs !== null && aiLane.status === "running" && (
              <span className="lane-meta tabular">首字 {formatLatency(aiLane.firstTokenMs)}</span>
            )}
            {aiLane.latencyMs !== null && aiLane.status === "succeeded" && (
              <span className="lane-meta tabular">{formatLatency(aiLane.latencyMs)}</span>
            )}
            {aiLane.status === "cancelled" && <span className="badge neutral">已停止</span>}
          </div>

          <div className="lane-tools">
            {aiLane.status === "running" && onCancel && (
              <button
                type="button"
                className="btn sm ghost"
                onClick={() => onCancel()}
                title="停止生成并中止上游流"
              >
                <Square size={11} />
                <span>停止</span>
              </button>
            )}
            {aiLane.status !== "running" && onRetry && (
              <button
                type="button"
                className="icon-btn sm"
                onClick={() => onRetry(true)}
                title="重新生成（绕过缓存）"
              >
                <RotateCcw size={13} />
              </button>
            )}
            {ttsOk && (
              <button
                type="button"
                className={`icon-btn sm ${speakingKey === aiSpeakKey ? "active" : ""}`}
                disabled={!aiLane.text}
                onClick={() => toggleSpeak(aiSpeakKey, aiLane.text, snapshot.targetLang)}
                title={speakingKey === aiSpeakKey ? "停止朗读" : "朗读 AI 译文"}
              >
                {speakingKey === aiSpeakKey ? <VolumeX size={13} /> : <Volume2 size={13} />}
              </button>
            )}
            <button
              type="button"
              className="btn sm ghost"
              disabled={!aiLane.text}
              onClick={() => void copyText("ai", aiLane.text)}
              title="复制 AI 译文"
            >
              {copiedKey === "ai" ? <Check size={12} /> : <Copy size={12} />}
              <span>{copiedKey === "ai" ? "已复制" : "复制"}</span>
            </button>
          </div>
        </div>

        <div className="lane-body">
          {aiLane.status === "running" && !aiLane.text && !aiLane.reasoning && (
            <div className="skeleton-stack" aria-label="AI 翻译生成中">
              <div className="skeleton-line" style={{ width: "92%" }} />
              <div className="skeleton-line" style={{ width: "76%" }} />
              <div className="skeleton-line" style={{ width: "62%" }} />
            </div>
          )}

          {(aiLane.text || aiLane.reasoning) && (
            <MarkdownView
              content={aiLane.text}
              reasoning={aiLane.reasoning}
              streaming={aiLane.status === "running"}
            />
          )}

          {aiLane.status === "failed" && (
            <div className="lane-error" style={{ marginTop: aiLane.text ? 10 : 0 }}>
              <span>{aiLane.error || "AI 通道请求失败"}</span>
              <div className="lane-error-actions">
                {onRetry && (
                  <button type="button" className="btn sm" onClick={() => onRetry(true)}>
                    <RotateCcw size={12} />
                    <span>重试</span>
                  </button>
                )}
                {onOpenSettings && (
                  <button type="button" className="btn sm ghost" onClick={onOpenSettings}>
                    <Settings size={12} />
                    <span>检查模型设置</span>
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      </section>
    </div>
  );
};
