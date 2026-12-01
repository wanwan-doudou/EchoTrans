import { useCallback, useEffect, useRef, useState } from "react";
import type { FontScale, ThemeMode } from "./types";

export function applyDocumentAppearance(theme: ThemeMode, fontScale: FontScale = "md") {
  document.documentElement.dataset.theme = theme || "light";
  document.documentElement.dataset.fontScale = fontScale || "md";
}

export interface ToastItem {
  id: number;
  message: string;
  tone: "info" | "ok" | "err";
}

export function useToast() {
  const [toast, setToast] = useState<ToastItem | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const showToast = useCallback((message: string, tone: ToastItem["tone"] = "info") => {
    clearTimeout(timerRef.current);
    setToast({ id: Date.now(), message, tone });
    timerRef.current = setTimeout(() => setToast(null), 2400);
  }, []);

  useEffect(() => () => clearTimeout(timerRef.current), []);

  return { toast, showToast };
}

export function useCopyFeedback() {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const copyText = useCallback(async (key: string, text: string): Promise<boolean> => {
    const clean = text.trim();
    if (!clean) return false;
    try {
      await navigator.clipboard.writeText(clean);
      clearTimeout(timerRef.current);
      setCopiedKey(key);
      timerRef.current = setTimeout(() => setCopiedKey(null), 1500);
      return true;
    } catch {
      return false;
    }
  }, []);

  useEffect(() => () => clearTimeout(timerRef.current), []);

  return { copiedKey, copyText };
}

export function formatError(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}
