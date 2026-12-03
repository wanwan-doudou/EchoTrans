import React, { useCallback, useEffect, useState } from "react";
import {
  ArrowUpRight,
  Check,
  Copy,
  Download,
  Search,
  Star,
  Trash2,
} from "lucide-react";
import { MarkdownView } from "../../components/MarkdownView";
import { Select } from "../../components/Select";
import { formatError, useCopyFeedback } from "../../shared/hooks";
import { ipc } from "../../shared/ipc";
import {
  formatLatency,
  formatRelativeTime,
  getLanguageLabel,
  getSourceKindLabel,
} from "../../shared/presets";
import type { HistoryItemDto, HistoryPageDto, SourceKind } from "../../shared/types";

interface HistoryViewProps {
  onLoadIntoWorkbench: (item: HistoryItemDto) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

export const HistoryView: React.FC<HistoryViewProps> = ({
  onLoadIntoWorkbench,
  showToast,
}) => {
  const { copiedKey, copyText } = useCopyFeedback();
  const [query, setQuery] = useState("");
  const [starredOnly, setStarredOnly] = useState(false);
  const [sourceKind, setSourceKind] = useState<SourceKind | "">("");
  const [page, setPage] = useState<HistoryPageDto>({ items: [], total: 0, starredTotal: 0 });
  const [loading, setLoading] = useState(true);
  const [confirmClear, setConfirmClear] = useState(false);

  const fetchHistory = useCallback(async () => {
    setLoading(true);
    try {
      const result = await ipc.queryHistory({
        query: query.trim() || undefined,
        starredOnly,
        sourceKind: sourceKind || null,
        limit: 80,
        offset: 0,
      });
      setPage(result);
    } catch (err) {
      showToast(`加载历史失败：${formatError(err)}`, "err");
    } finally {
      setLoading(false);
    }
  }, [query, starredOnly, sourceKind, showToast]);

  useEffect(() => {
    const timer = setTimeout(() => {
      void fetchHistory();
    }, 120);
    return () => clearTimeout(timer);
  }, [fetchHistory]);

  const handleToggleStar = async (item: HistoryItemDto) => {
    const next = !item.starred;
    try {
      await ipc.toggleHistoryStar(item.id, next);
      await fetchHistory();
      showToast(next ? "已收藏到生词本" : "已取消收藏", "ok");
    } catch (err) {
      showToast(`更新收藏失败：${formatError(err)}`, "err");
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await ipc.deleteHistoryItem(id);
      await fetchHistory();
      showToast("已删除该条记录");
    } catch (err) {
      showToast(`删除失败：${formatError(err)}`, "err");
    }
  };

  const handleClear = async (includeStarred: boolean) => {
    try {
      await ipc.clearHistory(includeStarred);
      setConfirmClear(false);
      await fetchHistory();
      showToast(includeStarred ? "已清空全部历史与缓存" : "已清空非收藏记录", "ok");
    } catch (err) {
      showToast(`清空失败：${formatError(err)}`, "err");
    }
  };

  const handleExport = async (format: "markdown" | "json") => {
    try {
      const content = await ipc.exportHistory(format, starredOnly);
      const blob = new Blob([content], {
        type: format === "json" ? "application/json;charset=utf-8" : "text/markdown;charset=utf-8",
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `echotrans-${starredOnly ? "phrasebook" : "history"}.${format === "json" ? "json" : "md"}`;
      a.click();
      URL.revokeObjectURL(url);
      showToast(`已导出 ${format.toUpperCase()} 文件`, "ok");
    } catch (err) {
      showToast(`导出失败：${formatError(err)}`, "err");
    }
  };

  return (
    <div className="studio-container">
      <div className="history-toolbar">
        <div className="search-box">
          <Search size={14} />
          <input
            type="search"
            className="input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索原文、译文或中英文生词…"
          />
        </div>

        <div className="inline-row" style={{ flexWrap: "wrap" }}>
          <div className="segmented">
            <button
              type="button"
              className={`segmented-item ${!starredOnly ? "active" : ""}`}
              onClick={() => setStarredOnly(false)}
            >
              全部 ({page.total})
            </button>
            <button
              type="button"
              className={`segmented-item ${starredOnly ? "active" : ""}`}
              onClick={() => setStarredOnly(true)}
            >
              生词收藏 ({page.starredTotal})
            </button>
          </div>

          <Select
            aria-label="按触发来源筛选"
            size="compact"
            value={sourceKind}
            options={[
              { value: "", label: "所有来源" },
              { value: "selection", label: "三连复制" },
              { value: "snip", label: "截屏识译" },
              { value: "workbench", label: "工作台" },
              { value: "clipboard", label: "剪贴板" },
            ]}
            onChange={(value) => setSourceKind(value as SourceKind | "")}
          />

          <button
            type="button"
            className="btn sm"
            disabled={page.items.length === 0}
            onClick={() => void handleExport("markdown")}
          >
            <Download size={12} />
            <span>导出 MD</span>
          </button>

          {!confirmClear ? (
            <button
              type="button"
              className="btn sm ghost"
              disabled={page.total === 0}
              onClick={() => setConfirmClear(true)}
            >
              <Trash2 size={12} />
              <span>清空</span>
            </button>
          ) : (
            <div className="inline-row">
              <button
                type="button"
                className="btn sm"
                onClick={() => void handleClear(false)}
              >
                保留收藏清空
              </button>
              <button
                type="button"
                className="btn sm danger"
                onClick={() => void handleClear(true)}
              >
                全部清空
              </button>
              <button
                type="button"
                className="btn sm ghost"
                onClick={() => setConfirmClear(false)}
              >
                取消
              </button>
            </div>
          )}
        </div>
      </div>

      {loading ? (
        <div className="panel">
          <div className="panel-body">
            <div className="skeleton-stack">
              <div className="skeleton-line" style={{ width: "48%" }} />
              <div className="skeleton-line" style={{ width: "90%" }} />
              <div className="skeleton-line" style={{ width: "74%" }} />
            </div>
          </div>
        </div>
      ) : page.items.length === 0 ? (
        <div className="panel">
          <div className="empty-state">
            <Star size={28} style={{ color: "var(--ink-tertiary)" }} />
            <div className="empty-state-title">
              {query
                ? "未找到匹配的翻译记录"
                : starredOnly
                  ? "生词本还是空的"
                  : "暂无本地翻译历史"}
            </div>
            <div className="empty-state-desc">
              {query
                ? "尝试更换关键词，支持任意长度中英文词条检索。"
                : "开启非无痕模式时，每一次划词、截屏与工作台翻译都会安全保存在本机 SQLite 中，点星标即可收入生词本。"}
            </div>
          </div>
        </div>
      ) : (
        <div className="history-list">
          {page.items.map((item) => (
            <article className="history-item" key={item.id}>
              <div className="history-item-head">
                <div className="history-item-meta">
                  <span className="badge neutral">{getSourceKindLabel(item.sourceKind)}</span>
                  <span className="badge ai">{item.scenarioName}</span>
                  <span>
                    {getLanguageLabel(item.detectedLang, true)} → {getLanguageLabel(item.targetLang, true)}
                  </span>
                  <span>·</span>
                  <span>
                    {item.providerName} · {item.modelId}
                  </span>
                  {item.latencyMs !== null && (
                    <span className="tabular">· {formatLatency(item.latencyMs)}</span>
                  )}
                  <span className="tabular">· {formatRelativeTime(item.createdAtMs)}</span>
                </div>

                <div className="inline-row">
                  <button
                    type="button"
                    className={`icon-btn sm ${item.starred ? "starred" : ""}`}
                    onClick={() => void handleToggleStar(item)}
                    title={item.starred ? "取消收藏" : "收藏"}
                  >
                    <Star size={13} fill={item.starred ? "currentColor" : "none"} />
                  </button>
                  {item.sourceKind !== "snip" && (
                    <button
                      type="button"
                      className="icon-btn sm"
                      onClick={() => onLoadIntoWorkbench(item)}
                      title="送入工作台继续编辑或重译"
                    >
                      <ArrowUpRight size={14} />
                    </button>
                  )}
                  <button
                    type="button"
                    className="icon-btn sm"
                    onClick={() => void copyText(item.id, item.aiText)}
                    title="复制 AI 译文"
                  >
                    {copiedKey === item.id ? <Check size={13} /> : <Copy size={13} />}
                  </button>
                  <button
                    type="button"
                    className="icon-btn sm"
                    onClick={() => void handleDelete(item.id)}
                    title="删除"
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>

              <div className="history-source">{item.sourceText}</div>
              {item.mtText && (
                <div className="history-mt">
                  <strong style={{ fontSize: 11, marginRight: 6 }}>机翻</strong>
                  {item.mtText}
                </div>
              )}
              <MarkdownView content={item.aiText} reasoning={item.reasoningText ?? ""} />
            </article>
          ))}
        </div>
      )}
    </div>
  );
};
