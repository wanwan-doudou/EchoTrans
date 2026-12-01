import { describe, expect, it } from "vitest";
import {
  formatHotkeyFromKeyboardEvent,
  formatLatency,
  validateHotkeyString,
} from "../shared/presets";

describe("hotkey formatting & validation", () => {
  it("validates supported hotkey patterns and rejects invalid combinations", () => {
    expect(validateHotkeyString("")).toBe(true);
    expect(validateHotkeyString("Alt+W")).toBe(true);
    expect(validateHotkeyString("Ctrl+Shift+F12")).toBe(true);
    expect(validateHotkeyString("Alt+Space")).toBe(true);

    expect(validateHotkeyString("W")).toBe(false);
    expect(validateHotkeyString("Alt+Alt+W")).toBe(false);
    expect(validateHotkeyString("Ctrl+W+E")).toBe(false);
  });

  it("formats keyboard events accurately", () => {
    const ev = new KeyboardEvent("keydown", {
      ctrlKey: true,
      shiftKey: true,
      code: "KeyS",
      key: "S",
    });
    expect(formatHotkeyFromKeyboardEvent(ev)).toBe("Ctrl+Shift+S");

    const bare = new KeyboardEvent("keydown", { code: "KeyA", key: "a" });
    expect(formatHotkeyFromKeyboardEvent(bare)).toBeNull();
  });

  it("formats latency cleanly", () => {
    expect(formatLatency(null)).toBe("");
    expect(formatLatency(142)).toBe("142ms");
    expect(formatLatency(1250)).toBe("1.25s");
  });
});
