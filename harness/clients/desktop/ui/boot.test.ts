// The boot screen's status line under node, no dependency: `node --test harness/clients/desktop/ui/boot.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { SLOW_MS, autoUpdatable, lineFor, minShowMs } from "./boot-lines.ts";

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
  assert.deepEqual(lineFor(at("starting"), 8000), { text: "Running the daemon service…", slow: true });
  assert.equal(lineFor(at("restoring", { done: 41, total: 69 }), 7000).text, "Waiting for session 42 of 69 to come back (6 s)…");
  // A clock behind `since` never reads as slow or negative.
  assert.deepEqual(lineFor(at("views"), 0), { text: "Loading the views…", slow: false });
});

test("Boot screen: the 3.2 s minimum on a cold start only", () => {
  assert.equal(minShowMs([]), 0, "a host with no boot");
  assert.equal(minShowMs(["service", "connecting"]), 0, "warm: the service was running");
  assert.equal(minShowMs(["service", "starting", "connecting"]), 3200, "cold: the service was started");
  assert.equal(minShowMs(["replacing"]), 3200, "an older service replaced");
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

test("Boot line: the extensions step says what it checks, then each update", () => {
  assert.equal(lineFor(at("extensions"), 2000).text, "Checking your extensions for updates…");
  assert.equal(lineFor(at("extensions", { done: 0, total: 1, name: "Files 0.2.1" }), 2000).text, "Updating Files 0.2.1…");
  assert.equal(lineFor(at("extensions", { done: 1, total: 3, name: "Web 0.1.1" }), 2000).text, "Updating Web 0.1.1 (2 of 3)…");
  assert.equal(lineFor(at("extensions", { done: 0, total: 1, name: "Files 0.2.1" }), 9000).text, "Still updating Files 0.2.1 (8 s)…");
  assert.equal(lineFor(at("extensions"), 9000).text, "Waiting for the list of extensions (8 s)…");
});

test("Extensions: a start updates only a newer listed version that asks for nothing new", () => {
  const row = (more: object) => ({ id: "x", installed: true, update: true, dev: false, builtin: false, version: "0.2.0", current: "0.1.0", requires: [{ aspect: "read", scope: true }], capabilities: ["read"], ...more }) as any;
  const ids = (rows: any[]) => autoUpdatable(rows).map((r: any) => r.id);
  assert.deepEqual(ids([row({ id: "ok" }), row({ id: "none", capabilities: [] })]), ["ok", "none"]);
  assert.deepEqual(
    ids([
      row({ id: "current", update: false }),
      row({ id: "linked", dev: true }),
      row({ id: "builtin", builtin: true }),
      row({ id: "same", version: "0.1.0" }),
      row({ id: "asks-more", capabilities: ["read", "spawn"] }),
      row({ id: "not-installed", installed: false }),
    ]),
    [],
  );
});
