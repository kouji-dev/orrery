/**
 * A cloud session's live changes (`orrery.session.changes`, the
 * `ui-changes` scenario) and its container setup (`orrery.session.setup`,
 * decision 0046 §3), drawn above the input: in the fullscreen layout by
 * `Screen`, inline by `<App>`. The rows are `@getorrery/cells`' `session`, the
 * same ratatui draws.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { session } from "@getorrery/cells";
import { SurfaceStore, type Frame } from "@getorrery/client";

import { App } from "../src/app.js";
import { Screen } from "../src/screen.js";
import { FakeConnection, frames, offset, settle } from "./fake.js";

const setup = (seq: number, value: Record<string, unknown>): Frame =>
  ({ seq, type: "CUSTOM", name: "orrery.session.setup", value }) as unknown as Frame;

/** A fullscreen screen fed `ui-screen` (the host's document), then the first `n` frames of `ui-changes`. */
function screenAt(n?: number): Screen {
  const store = new SurfaceStore();
  const doc = frames("ui-screen");
  for (const f of doc) store.apply(f);
  const top = Math.max(...doc.map((f) => f.seq));
  for (const f of offset(frames("ui-changes").slice(0, n), top)) store.apply(f);
  const s = new Screen(store, "graphite", () => 0);
  s.sync();
  return s;
}

const text = (s: Screen, w = 72, h = 30): string => Screen.text(s.draw(w, h));

describe("live changes, fullscreen", () => {
  it("draws nothing before the session streams changes", () => {
    expect(text(screenAt(2))).not.toContain("changes");
  });

  it("lists the files, their totals and where they stream from", () => {
    const s = screenAt(3);
    s.machine = "cloud-orrery-1";
    const out = text(s);
    expect(out).toMatch(/± changes · 2 files {2}\+14 −1 +streaming from cloud-orrery-1/);
    expect(out).toMatch(/ {2}M src\/a\.rs +\+2 −1/);
    expect(out).toMatch(/ {2}A new\.rs +\+12/);
    // Above the input, not in the thread.
    const lines = out.split("\n");
    expect(lines.findIndex((l) => l.includes("± changes"))).toBeLessThan(lines.findIndex((l) => l.includes("Ask anything")));
  });

  it("says pushed · PR #12 once the git tools ran, then no changes yet", () => {
    expect(text(screenAt(14))).toMatch(/± changes · 1 file {2}\+12 +pushed · PR #12/);
    expect(text(screenAt())).toMatch(/± changes {2}no changes yet +pushed · PR #12/);
  });

  it("draws the setup until the first turn, and keeps a failure", () => {
    const s = screenAt(0);
    let v = session.emptySetup();
    for (const b of [{ phase: "started", image: "u", from_cache: false }, { phase: "install", line: "added 212 packages" }]) v = session.applySetup(v, b);
    s.setup = v;
    expect(text(s)).toContain("● setup installing");
    expect(text(s)).toContain("⎿ added 212 packages");
    s.setup = session.setupTurnStarted(v);
    expect(text(s)).not.toContain("setup");
    s.setup = session.setupTurnStarted(session.applySetup(v, { phase: "failed", error: "docker: not running" }));
    expect(text(s)).toContain("● setup failed");
    expect(text(s)).toContain("docker: not running");
  });

  it("keeps to a third of the screen", () => {
    const s = screenAt(3);
    let v = session.emptySetup();
    v = session.applySetup(v, { phase: "setup", report: { ok: false, from_cache: false, steps: Array.from({ length: 9 }, (_, i) => ({ cmd: `step ${i}`, exit_code: 0 })) } });
    s.setup = v;
    const out = text(s, 72, 24);
    expect(out).toContain("more");
    expect(out.split("\n")).toHaveLength(24);
  });
});

describe("live changes, inline", () => {
  it("draws the setup, hides it when the turn starts, then the changes", async () => {
    const list: Frame[] = [
      setup(1, { phase: "resolving" }),
      setup(2, { phase: "install", line: "added 212 packages" }),
      ...offset(frames("ui-changes").slice(0, 3), 2),
    ];
    const connection = new FakeConnection(list.slice(0, 2));
    const ui = render(<App connection={connection} session="s" width={72} height={24} />);
    await settle(20);
    let out = ui.lastFrame() ?? "";
    expect(out).toContain("● setup installing");
    expect(out).toContain("added 212 packages");
    ui.unmount();
    connection.close();

    const all = new FakeConnection(list);
    const ui2 = render(<App connection={all} session="s" width={72} height={24} />);
    await settle(30);
    out = ui2.lastFrame() ?? "";
    expect(out).not.toContain("setup");
    expect(out).toContain("± changes · 2 files  +14 −1");
    expect(out).toContain("A new.rs");
    all.close();
    await settle(4);
    ui2.unmount();
    await settle(2);
    ui2.cleanup();
  });
});
