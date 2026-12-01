import { describe, expect, it } from "vitest";
import { reduceSessionEvent, type SessionState } from "../shared/ipc";
import { DEFAULT_SCENARIOS } from "../shared/presets";
import type { SessionEventEnvelope, TranslationSnapshotDto } from "../shared/types";

function makeSnapshot(requestId: string): TranslationSnapshotDto {
  return {
    requestId,
    sourceKind: "selection",
    sourceText: "hello",
    imagePreviewDataUrl: null,
    detectedLang: "en",
    targetLang: "zh-CN",
    scenarioId: "translate",
    status: "running",
    incognito: false,
    historyId: null,
    starred: false,
    truncated: false,
    originalCharCount: 5,
    createdAtMs: 1000,
    lanes: {
      ai: {
        lane: "ai",
        label: "DeepSeek",
        status: "running",
        text: "",
        reasoning: "",
        error: null,
        errorCode: null,
        latencyMs: null,
        firstTokenMs: null,
        fromCache: false,
      },
    },
  };
}

function makeBaseState(): SessionState {
  return {
    sessionId: "s-1",
    lastSeq: 5,
    snapshot: makeSnapshot("req-new"),
    preferences: {
      theme: "light",
      fontScale: "md",
      enableMachine: true,
      incognito: false,
      popupAutoHide: false,
      snipBehavior: "confirm",
      defaultTargetLang: "auto",
      defaultScenarioId: "translate",
      scenarios: DEFAULT_SCENARIOS,
      activeTextModelLabel: "DeepSeek",
      activeVisionModelLabel: "Qwen",
      cloudPausedReason: null,
    },
  };
}

describe("reduceSessionEvent ordering and request isolation", () => {
  it("drops stale events with seq <= lastSeq", () => {
    const base = makeBaseState();
    const stale: SessionEventEnvelope = {
      v: 1,
      sessionId: "s-1",
      requestId: "req-new",
      seq: 5,
      payload: {
        type: "laneDelta",
        lane: "ai",
        textDelta: "duplicate",
        reasoningDelta: "",
        firstTokenMs: 100,
      },
    };
    const next = reduceSessionEvent(base, stale);
    expect(next.snapshot?.lanes.ai.text).toBe("");
  });

  it("ignores late deltas or errors from superseded requestId", () => {
    const base = makeBaseState();
    const lateFromOldReq: SessionEventEnvelope = {
      v: 1,
      sessionId: "s-1",
      requestId: "req-old",
      seq: 6,
      payload: {
        type: "laneDelta",
        lane: "ai",
        textDelta: "OLD LEAKED TEXT",
        reasoningDelta: "",
        firstTokenMs: 99,
      },
    };
    const next = reduceSessionEvent(base, lateFromOldReq);
    expect(next.lastSeq).toBe(6);
    expect(next.snapshot?.requestId).toBe("req-new");
    expect(next.snapshot?.lanes.ai.text).toBe("");
  });

  it("applies matching streaming deltas, trims leading newlines, and preserves code indentation", () => {
    const base = makeBaseState();
    const e1: SessionEventEnvelope = {
      v: 1,
      sessionId: "s-1",
      requestId: "req-new",
      seq: 6,
      payload: {
        type: "laneDelta",
        lane: "ai",
        textDelta: "\n\n    fn main()",
        reasoningDelta: "思考",
        firstTokenMs: 180,
      },
    };
    const e2: SessionEventEnvelope = {
      v: 1,
      sessionId: "s-1",
      requestId: "req-new",
      seq: 7,
      payload: {
        type: "laneDelta",
        lane: "ai",
        textDelta: " {}",
        reasoningDelta: "",
        firstTokenMs: null,
      },
    };
    const s1 = reduceSessionEvent(base, e1);
    const s2 = reduceSessionEvent(s1, e2);
    expect(s2.snapshot?.lanes.ai.text).toBe("    fn main() {}");
    expect(s2.snapshot?.lanes.ai.reasoning).toBe("思考");
    expect(s2.snapshot?.lanes.ai.firstTokenMs).toBe(180);
  });
});
