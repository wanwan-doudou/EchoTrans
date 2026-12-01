import React, { useEffect, useState } from "react";
import { Keyboard, X } from "lucide-react";
import { formatHotkeyFromKeyboardEvent } from "../shared/presets";

interface ShortcutRecorderProps {
  value: string;
  placeholder?: string;
  onChange: (next: string) => void;
}

export const ShortcutRecorder: React.FC<ShortcutRecorderProps> = ({
  value,
  placeholder = "未设置（点击录制）",
  onChange,
}) => {
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setRecording(false);
        return;
      }
      if (e.key === "Backspace" || e.key === "Delete") {
        onChange("");
        setRecording(false);
        return;
      }

      const formatted = formatHotkeyFromKeyboardEvent(e);
      if (formatted) {
        onChange(formatted);
        setRecording(false);
      }
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [recording, onChange]);

  return (
    <div className="inline-row">
      <button
        type="button"
        className={`recorder-btn ${recording ? "recording" : ""}`}
        onClick={() => setRecording((r) => !r)}
        onBlur={() => setRecording(false)}
      >
        <span>{recording ? "请按下组合键…" : value || placeholder}</span>
        <Keyboard size={14} />
      </button>
      {value && (
        <button
          type="button"
          className="icon-btn"
          title="清除快捷键"
          onClick={() => onChange("")}
        >
          <X size={14} />
        </button>
      )}
    </div>
  );
};
