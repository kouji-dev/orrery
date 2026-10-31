/**
 * Decisions 0083 and 0076 §3 in the store: notices, status segments, bound keys
 * and extension segments, read off the conformance fixtures.
 */

import { describe, expect, it } from "vitest";

import { conformance, PLACED, SurfaceStore, UNPLACED, type Frame } from "../src/node.js";

const scenario = (name: string) => conformance.loadAll().find((s) => s.name === name)!;

/** The store after the fixture's first `n` frames. */
function upTo(name: string, n: number): SurfaceStore {
  const store = new SurfaceStore();
  for (const f of conformance.framesOf(scenario(name)).slice(0, n)) store.apply(f);
  return store;
}

describe("extension segments (ui-ext-segment)", () => {
  it("folds SUBAGENT_* into one segment holding its message", () => {
    const store = conformance.replay(scenario("ui-ext-segment"));
    expect(store.segments()).toEqual([
      {
        id: "seg-1",
        ext: "git",
        what: "model",
        description: "Summarise the diff in one line",
        parentToolCallId: "call-1",
        turn: "turn-1",
        surfaces: ["seg-1-msg"],
        status: "done",
        usage: { input_tokens: 220, output_tokens: 7, cache_hits: 0 },
        error: null,
      },
    ]);
    expect(store.segmentOf("seg-1-msg")?.id).toBe("seg-1");
  });

  it("is running until it finishes, and failed on SUBAGENT_ERROR", () => {
    expect(upTo("ui-ext-segment", 4).segments()[0]!.status).toBe("running");
    const store = upTo("ui-ext-segment", 5);
    store.apply({ seq: 6, type: "SUBAGENT_ERROR", subagentRunId: "seg-1", message: "model refused", code: "x" } as Frame);
    const seg = store.segments()[0]!;
    expect(seg.status).toBe("failed");
    expect(seg.error).toEqual({ message: "model refused", code: "x" });
  });

  it("ignores a close for a segment it never saw", () => {
    const store = new SurfaceStore();
    const changes = store.apply({ seq: 1, type: "SUBAGENT_FINISHED", subagentRunId: "nope" } as Frame);
    expect(changes).toEqual([{ kind: "ignored", what: "SUBAGENT_FINISHED:nope" }]);
  });
});

describe("notices (ui-notify)", () => {
  it("reads the toast node newest first, and none once it is gone", () => {
    expect(upTo("ui-notify", 4).notices().map((n) => n.id)).toEqual(["n-3", "n-2", "n-1"]);
    expect(upTo("ui-notify", 5).notices().map((n) => n.id)).toEqual(["n-3", "n-1"]);
    expect(conformance.replay(scenario("ui-notify")).notices()).toEqual([]);
  });
});

describe("status segments (ui-ext-status)", () => {
  it("reads the footer's ext_status, latest text only", () => {
    expect(upTo("ui-ext-status", 4).extStatus()).toEqual([
      { ext: "git", key: "branch", text: "⎇ fix/retry *2" },
      { ext: "ci", key: "run", text: "ci ✓" },
    ]);
    expect(conformance.replay(scenario("ui-ext-status")).extStatus()).toEqual([]);
  });
});

describe("placements (ui-placements, fallback-order)", () => {
  const customs = (name: string, which: string) =>
    conformance.framesOf(scenario(name)).flatMap((f) => (f.type === "CUSTOM" && f.name === which ? [f.value as Record<string, unknown>] : []));

  it("names the events the host sends", () => {
    expect([PLACED, UNPLACED]).toEqual(["orrery.placed", "orrery.unplaced"]);
    expect(customs("ui-placements", PLACED).map((v) => v.placement)).toEqual([
      "pane.left", "pane.right", "band", "band", "band", "band", "footer", "hidden", "pane.left", "band",
    ]);
    expect(customs("ui-placements", UNPLACED)).toEqual([{ id: "r3", owner: "ext:ci-watch" }]);
  });

  it("carries the text form in the fallback order", () => {
    expect(customs("fallback-order", PLACED).map((v) => v.text)).toEqual(["lint → test → build", "3 runs · 1 red", "red 1\nruns 3\nstate failing"]);
  });

  it("holds the placements in the UI document, and ignores the events", () => {
    const store = conformance.replay(scenario("ui-placements"));
    const ui = store.state().ui!;
    expect(ui.nodes.root).toMatchObject({ left: ["placed:agent:flaky", "placed:ext:ci-watch:ci"] });
    expect(ui.nodes.dock).toMatchObject({ band: ["placed:ext:ci-watch:r1", "placed:ext:ci-watch:r2", "placed:ext:ci-watch:r4"] });
    const changes = new SurfaceStore().apply({ seq: 1, type: "CUSTOM", name: PLACED, value: {} } as Frame);
    expect(changes.some((c) => c.kind !== "ignored")).toBe(false);
  });
});

describe("bound keys", () => {
  it("reads the input's keys", () => {
    const store = upTo("ui-notify", 1);
    store.apply({
      seq: 2,
      type: "STATE_DELTA",
      delta: [{ op: "add", path: "/ui/nodes/input/keys", value: [{ key: "ctrl+g", command: "git.status" }] }],
    } as Frame);
    expect(store.keys()).toEqual([{ key: "ctrl+g", command: "git.status" }]);
    expect(upTo("ui-notify", 1).keys()).toEqual([]);
  });
});
