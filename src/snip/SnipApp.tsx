import React, { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Copy, FileText, Languages, X } from "lucide-react";
import { ipc, isTauriRuntime } from "../shared/ipc";
import type { SnipAction, SnipFrameDto } from "../shared/types";

interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

type DragMode =
  | { kind: "create"; startX: number; startY: number }
  | { kind: "move"; startX: number; startY: number; origin: Rect }
  | {
      kind: "resize";
      handle: "nw" | "ne" | "sw" | "se";
      startX: number;
      startY: number;
      origin: Rect;
    };

function clamp(v: number, min: number, max: number) {
  return Math.max(min, Math.min(max, v));
}

export const SnipApp: React.FC = () => {
  const [frame, setFrame] = useState<SnipFrameDto | null>(null);
  const [rect, setRect] = useState<Rect | null>(null);
  const [confirmed, setConfirmed] = useState(false);

  // 使用同步 ref 跟踪拖拽与实时选区，避免高频鼠标事件在 React 批处理周期内丢失
  const dragModeRef = useRef<DragMode | null>(null);
  const rectRef = useRef<Rect | null>(null);
  const loadEpochRef = useRef(0);

  const updateRect = useCallback((next: Rect | null) => {
    rectRef.current = next;
    setRect(next);
  }, []);

  const loadFrame = useCallback(async () => {
    const epoch = ++loadEpochRef.current;
    dragModeRef.current = null;
    updateRect(null);
    setConfirmed(false);
    const next = await ipc.snipGetFrame().catch(() => null);
    if (loadEpochRef.current !== epoch) return;
    setFrame(next);
  }, [updateRect]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    const init = async () => {
      if (isTauriRuntime()) {
        // 先完成事件订阅再拉取当前帧，彻底消除首帧通知早于订阅的漏接窗口
        const fn = await listen("snip-start", () => {
          if (active) void loadFrame();
        });
        if (!active) {
          fn();
          return;
        }
        unlisten = fn;
      }
      if (active) {
        await loadFrame();
      }
    };

    void init();
    return () => {
      active = false;
      loadEpochRef.current += 1;
      unlisten?.();
    };
  }, [loadFrame]);

  const handleCancel = useCallback(async () => {
    const captureId = frame?.captureId;
    loadEpochRef.current += 1;
    dragModeRef.current = null;
    updateRect(null);
    setConfirmed(false);
    // 结束会话立即清空旧整屏冻结图，防止下次唤起时短暂闪现旧图
    setFrame(null);
    await ipc.snipCancel(captureId).catch(() => undefined);
  }, [frame, updateRect]);

  const handleCommit = useCallback(
    async (action: SnipAction, targetRect?: Rect) => {
      const box = targetRect ?? rectRef.current;
      if (!frame || !box) return;
      if (box.width < 6 || box.height < 6) {
        await handleCancel();
        return;
      }

      const vw = Math.max(window.innerWidth, 1);
      const vh = Math.max(window.innerHeight, 1);
      const xNorm = clamp(box.left / vw, 0, 1);
      const yNorm = clamp(box.top / vh, 0, 1);
      const wNorm = clamp(box.width / vw, 0, 1 - xNorm);
      const hNorm = clamp(box.height / vh, 0, 1 - yNorm);

      loadEpochRef.current += 1;
      dragModeRef.current = null;
      updateRect(null);
      setConfirmed(false);
      setFrame(null);
      await ipc
        .snipCommit({
          captureId: frame.captureId,
          xNorm,
          yNorm,
          wNorm,
          hNorm,
          action,
        })
        .catch(() => undefined);
    },
    [frame, handleCancel, updateRect],
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void handleCancel();
      } else if (e.key === "Enter" && rectRef.current && confirmed) {
        e.preventDefault();
        void handleCommit("translate");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleCancel, handleCommit, confirmed]);

  const startCreate = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button === 2) {
      void handleCancel();
      return;
    }
    if (e.button !== 0) return;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // 合成测试事件无活跃指针 ID 时忽略
    }
    setConfirmed(false);
    dragModeRef.current = { kind: "create", startX: e.clientX, startY: e.clientY };
    updateRect({ left: e.clientX, top: e.clientY, width: 0, height: 0 });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const dragMode = dragModeRef.current;
    if (!dragMode) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const cx = clamp(e.clientX, 0, vw);
    const cy = clamp(e.clientY, 0, vh);

    if (dragMode.kind === "create") {
      updateRect({
        left: Math.min(dragMode.startX, cx),
        top: Math.min(dragMode.startY, cy),
        width: Math.abs(cx - dragMode.startX),
        height: Math.abs(cy - dragMode.startY),
      });
      return;
    }

    if (dragMode.kind === "move") {
      const dx = cx - dragMode.startX;
      const dy = cy - dragMode.startY;
      updateRect({
        left: clamp(dragMode.origin.left + dx, 0, vw - dragMode.origin.width),
        top: clamp(dragMode.origin.top + dy, 0, vh - dragMode.origin.height),
        width: dragMode.origin.width,
        height: dragMode.origin.height,
      });
      return;
    }

    const { origin, handle } = dragMode;
    let left = origin.left;
    let top = origin.top;
    let right = origin.left + origin.width;
    let bottom = origin.top + origin.height;

    if (handle.includes("w")) left = Math.min(cx, right - 12);
    if (handle.includes("e")) right = Math.max(cx, left + 12);
    if (handle.includes("n")) top = Math.min(cy, bottom - 12);
    if (handle.includes("s")) bottom = Math.max(cy, top + 12);

    updateRect({
      left,
      top,
      width: right - left,
      height: bottom - top,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const activeDrag = dragModeRef.current;
    if (!activeDrag || e.button !== 0) return;
    dragModeRef.current = null;
    const currentRect = rectRef.current;

    if (!currentRect || currentRect.width < 6 || currentRect.height < 6) {
      if (activeDrag.kind === "create") {
        void handleCancel();
      }
      return;
    }

    if (activeDrag.kind === "create" && frame?.behavior === "instant") {
      void handleCommit("translate", currentRect);
      return;
    }
    setConfirmed(true);
  };

  const scaleX = frame
    ? frame.width / Math.max(window.innerWidth, 1)
    : window.devicePixelRatio || 1;
  const scaleY = frame
    ? frame.height / Math.max(window.innerHeight, 1)
    : window.devicePixelRatio || 1;

  const actionBarTop = rect
    ? rect.top + rect.height + 52 < window.innerHeight
      ? rect.top + rect.height + 10
      : Math.max(12, rect.top - 52)
    : 0;
  const actionBarLeft = rect
    ? clamp(rect.left + rect.width - 306, 12, Math.max(12, window.innerWidth - 320))
    : 0;

  return (
    <div
      className="snip-stage"
      onPointerDown={startCreate}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onContextMenu={(e) => {
        e.preventDefault();
        void handleCancel();
      }}
    >
      {frame?.previewDataUrl && (
        <img src={frame.previewDataUrl} alt="" className="snip-backdrop" draggable={false} />
      )}

      <div className={`snip-dim ${rect ? "has-selection" : ""}`} />

      {!rect && (
        <div className="snip-guide-pill">
          <span>拖动框选需要识别的屏幕区域 · 画面已冻结</span>
          <span className="kbd">Esc</span>
          <span>或右键取消</span>
        </div>
      )}

      {rect && (
        <div
          className={`snip-selection ${confirmed ? "draggable" : ""}`}
          style={{
            left: rect.left,
            top: rect.top,
            width: rect.width,
            height: rect.height,
          }}
          onPointerDown={(e) => {
            if (!confirmed || e.button !== 0 || !rectRef.current) return;
            e.stopPropagation();
            try {
              e.currentTarget.setPointerCapture(e.pointerId);
            } catch {
              // ignore
            }
            dragModeRef.current = {
              kind: "move",
              startX: e.clientX,
              startY: e.clientY,
              origin: rectRef.current,
            };
          }}
        >
          <span className={`snip-size-badge ${rect.top < 36 ? "inside" : ""}`}>
            {Math.round(rect.width * scaleX)} × {Math.round(rect.height * scaleY)} px
          </span>

          {confirmed &&
            (["nw", "ne", "sw", "se"] as const).map((handle) => (
              <div
                key={handle}
                className={`snip-handle ${handle}`}
                onPointerDown={(e) => {
                  if (!rectRef.current) return;
                  e.stopPropagation();
                  try {
                    e.currentTarget.setPointerCapture(e.pointerId);
                  } catch {
                    // ignore
                  }
                  dragModeRef.current = {
                    kind: "resize",
                    handle,
                    startX: e.clientX,
                    startY: e.clientY,
                    origin: rectRef.current,
                  };
                }}
              />
            ))}
        </div>
      )}

      {rect && confirmed && (
        <div
          className="snip-action-bar"
          style={{ left: actionBarLeft, top: actionBarTop }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="snip-action-btn primary"
            onClick={() => void handleCommit("translate")}
          >
            <Languages size={14} />
            <span>视觉翻译</span>
          </button>
          <button
            type="button"
            className="snip-action-btn amber"
            onClick={() => void handleCommit("ocr")}
          >
            <FileText size={14} />
            <span>仅提文字</span>
          </button>
          <button
            type="button"
            className="snip-action-btn"
            onClick={() => void handleCommit("copy")}
          >
            <Copy size={14} />
            <span>复制原图</span>
          </button>
          <button
            type="button"
            className="snip-action-btn"
            onClick={() => void handleCancel()}
            title="取消 (Esc)"
          >
            <X size={14} />
          </button>
        </div>
      )}
    </div>
  );
};
