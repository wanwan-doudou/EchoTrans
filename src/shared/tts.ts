import type { LanguageCode } from "./types";
import { LANGUAGE_OPTIONS } from "./presets";

let activeKey: string | null = null;
const listeners = new Set<(key: string | null) => void>();

function notify() {
  for (const listener of listeners) {
    listener(activeKey);
  }
}

export function subscribeTts(listener: (key: string | null) => void): () => void {
  listeners.add(listener);
  listener(activeKey);
  return () => {
    listeners.delete(listener);
  };
}

export function isTtsSupported(): boolean {
  return typeof window !== "undefined" && "speechSynthesis" in window;
}

export function stopSpeaking(): void {
  if (isTtsSupported()) {
    window.speechSynthesis.cancel();
  }
  if (activeKey !== null) {
    activeKey = null;
    notify();
  }
}

function guessSpeechLang(text: string, hint?: LanguageCode): string {
  if (hint && hint !== "auto") {
    const found = LANGUAGE_OPTIONS.find((item) => item.code === hint);
    if (found) return found.bcp47;
  }
  if (/[\u3040-\u30ff]/.test(text)) return "ja-JP";
  if (/[\uac00-\ud7af]/.test(text)) return "ko-KR";
  if (/[\u0400-\u04ff]/.test(text)) return "ru-RU";
  const cjk = (text.match(/[\u4e00-\u9fff]/g) ?? []).length;
  const latin = (text.match(/[A-Za-z]/g) ?? []).length;
  return cjk >= latin ? "zh-CN" : "en-US";
}

export function toggleSpeak(key: string, text: string, langHint?: LanguageCode): boolean {
  if (!isTtsSupported()) return false;
  const clean = text.trim();
  if (!clean) return false;

  if (activeKey === key) {
    stopSpeaking();
    return false;
  }

  window.speechSynthesis.cancel();
  const utterance = new SpeechSynthesisUtterance(clean);
  utterance.lang = guessSpeechLang(clean, langHint);
  utterance.rate = 1.0;

  activeKey = key;
  notify();

  utterance.onend = () => {
    if (activeKey === key) {
      activeKey = null;
      notify();
    }
  };
  utterance.onerror = () => {
    if (activeKey === key) {
      activeKey = null;
      notify();
    }
  };

  window.speechSynthesis.speak(utterance);
  return true;
}
