// The boot screen's status line under node, no dependency: `node --test harness/clients/desktop/ui/boot.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { SLOW_MS, lineFor } from "./boot-lines.ts";

const at = (step: string, more: object = {}) => ({ phase: "loading", step, since: 1000, ...more }) as any;

test("Boot line: one line per step, in the board's words", () => {
  assert.deepEqual(lineFor(at("service"), 1000), { text: "Finding the service…", slow: false });
  assert.equal(lineFor(at("starting"), 2000).text, "Starting the service…");
  assert.equal(lineFor(at("connecting"), 2000).text, "Connecting…");
  assert.equal(lineFor(at("sessions"), 2000).text, "Reading your sessions…");
  assert.equal(lineFor(at("restoring"), 2000).text, "Restoring your sessions…");
  assert.equal(lineFor(at("restoring", { total: 4 }), 2000).text, "Restoring 4 sessions…");
  assert.equal(lineFor(at("restoring", { done: 41, total: 69 }), 2000).text, "Restoring 41 of 69 sessions…");
  assert.equal(lineFor(at("restoring", { done: 0, total: 1 }), 2000).text, "Restoring 0 of 1 session…");
  assert.equal(lineFor(at("views"), 2000).text, "Loading the views…");
});

test("Boot line: slow after 5 s on one step, with the seconds", () => {
  assert.equal(lineFor(at("starting"), 1000 + SLOW_MS - 1).slow, false);
  assert.deepEqual(lineFor(at("starting"), 8000), { text: "Waiting for the background service to start (7 s)…", slow: true });
  assert.equal(lineFor(at("restoring", { done: 41, total: 69 }), 7000).text, "Waiting for session 42 of 69 to come back (6 s)…");
  // A clock behind `since` never reads as slow or negative.
  assert.deepEqual(lineFor(at("views"), 0), { text: "Loading the views…", slow: false });
});

test("Boot line: failed says what happened; ready says nothing", () => {
  assert.deepEqual(lineFor({ phase: "failed", what: "Orrery could not start its background service.", fix: "Retry." } as any, 0), { text: "Orrery could not start its background service.", slow: false });
  assert.deepEqual(lineFor({ phase: "ready" } as any, 0), { text: "", slow: false });
});

// @ts-ignore node resolves the .ts file itself
import { MARK_FRAME_MS, MARK_GRID, MARK_KEYS, MARK_PLAY, MARK_REST, markCells, markFrame } from "./boot-mark.ts";

test("Boot mark: plays its 32 frames once over 3.2 s, then rests", () => {
  assert.equal(MARK_PLAY.length * MARK_FRAME_MS, 3200);
  assert.equal(markFrame(0), 0);
  assert.equal(markFrame(MARK_FRAME_MS * 1.5), 1);
  assert.equal(markFrame(3199), 31);
  assert.equal(markFrame(3200), -1);
  assert.equal(markFrame(-1), -1);
});

test("Boot mark: every frame decodes to a 40 × 40 grid of known cells", () => {
  for (const f of [MARK_REST, ...MARK_PLAY]) {
    const rows = markCells(f);
    assert.equal(rows.length, MARK_GRID);
    for (const r of rows) {
      assert.equal(r.length, MARK_GRID);
      for (const c of r) assert.ok(c >= -1 && c < MARK_KEYS.length);
    }
  }
});
