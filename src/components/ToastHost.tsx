import React from "react";
import { AlertCircle, CheckCircle2, Info } from "lucide-react";
import type { ToastItem } from "../shared/hooks";

interface ToastHostProps {
  toast: ToastItem | null;
}

export const ToastHost: React.FC<ToastHostProps> = ({ toast }) => {
  if (!toast) return null;
  return (
    <div className={`toast ${toast.tone}`} role="status" aria-live="polite">
      {toast.tone === "ok" && <CheckCircle2 size={15} />}
      {toast.tone === "err" && <AlertCircle size={15} />}
      {toast.tone === "info" && <Info size={15} />}
      <span>{toast.message}</span>
    </div>
  );
};
