/**
 * Harness decision 0072 on our side of the wire: Orrery's extras arrive in
 * `metadata.orrery`, and streamed text arrives as `kind/chunks`.
 */
import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore, frameOf } from "../src/index.js";

describe("frameOf", () => {
  it("lifts seq, merged_from and a tool result's outcome out of metadata.orrery", () => {
    const frame = frameOf({
      type: "TOOL_CALL_RESULT",
      messageId: "m",
      toolCallId: "c",
      content: "ok",
      metadata: { orrery: { seq: 7, merged_from: 5, outcome: { t: "ok" } } },
    });
    expect(frame).toMatchObject({ seq: 7, merged_from: 5, outcome: { t: "ok" }, type: "TOOL_CALL_RESULT" });
    expect(frame).not.toHaveProperty("metadata");
  });

  it("passes a frame recorded with seq beside the event, and refuses one with none", () => {
    expect(frameOf({ seq: 3, type: "RUN_STARTED", threadId: "t", runId: "r" })?.seq).toBe(3);
    expect(frameOf({ type: "RUN_STARTED", threadId: "t", runId: "r" })).toBeNull();
  });
});

describe("streamed text", () => {
  it("folds kind/chunks into kind.value, and a new value starts over", () => {
    const store = new SurfaceStore();
    const at = "/surfaces/s1";
    const delta = (seq: number, delta: unknown[]): Frame => ({ seq, type: "STATE_DELTA", delta }) as Frame;
    store.apply({ seq: 1, type: "RUN_STARTED", threadId: "t", runId: "r" } as Frame);
    store.apply(delta(2, [{ op: "add", path: at, value: { kind: { t: "text", value: "$ ls\n" } } }]));
    store.apply(delta(3, [{ op: "add", path: `${at}/kind/chunks`, value: ["a"] }]));
    store.apply(delta(4, [{ op: "add", path: `${at}/kind/chunks/-`, value: "b" }]));
    const text = () => (store.state().turns[0]!.surfaces[0]!.kind as { value: string }).value;
    expect(text()).toBe("$ ls\nab");

    store.apply(
      delta(5, [
        { op: "remove", path: `${at}/kind/chunks` },
        { op: "replace", path: `${at}/kind/value`, value: "fresh" },
      ]),
    );
    expect(text()).toBe("fresh");
  });
});
