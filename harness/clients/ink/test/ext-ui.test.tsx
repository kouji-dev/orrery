/**
 * Decision 0083 and 0076 §3 in the fullscreen screen, at 80 and 40 columns:
 * notices, status segments, ask kinds, bound keys and extension segments,
 * each drawn from its conformance fixture.
 */

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";

import { NOTICE_MS, Screen, keyMatches } from "../src/screen.js";
import { frames } from "./fake.js";

/** A screen over the fixture's first `n` frames, on a clock the test moves. */
function at(name: string, n: number, kind: "graphite" | "mono" = "graphite") {
  const store = new SurfaceStore();
  for (const f of frames(name).slice(0, n)) store.apply(f);
  const clock = { now: 1_000 };
  const s = new Screen(store, kind, () => clock.now);
  return { store, s, clock };
}

const text = (s: Screen, w: number) => Screen.text(s.draw(w, 30));

/** The layout of the ui-* fixtures, for scenarios that send none. */
function layout(store: SurfaceStore): void {
  store.apply(frames("ui-notify")[0]!);
}

for (const w of [80, 40]) {
  describe(`at ${w} columns`, () => {
    it("draws notices newest first, labelled with the extension (ui-notify)", () => {
      const { s } = at("ui-notify", 4);
      const out = text(s, w);
      const deploy = out.indexOf("deploy · push refused");
      const git = out.indexOf("git · 3 commits behind");
      expect(deploy).toBeGreaterThanOrEqual(0);
      expect(git).toBeGreaterThan(deploy);
      for (const line of out.split("\n")) expect(line.length).toBeLessThanOrEqual(w);
    });

    it("draws status segments labelled, two spaces apart, after the host's footer (ui-ext-status)", () => {
      const { s } = at("ui-ext-status", 3);
      const lines = text(s, w).split("\n");
      const ext = lines.findIndex((l) => l.includes("git · ⎇ main"));
      expect(ext).toBe(lines.length - 1);
      if (w === 80) expect(lines[ext]).toContain("git · ⎇ main  ci · ci ✓");
      expect(lines[ext]!.length).toBeLessThanOrEqual(w);
    });

    it("draws an extension's model call as its own block (ui-ext-segment)", () => {
      // The fixture sends no layout: lay the screen out first.
      const store = new SurfaceStore();
      layout(store);
      for (const f of frames("ui-ext-segment").slice(0, 7)) store.apply({ ...f, seq: f.seq + 1 });
      const s = new Screen(store, "graphite", () => 1_000);
      expect(text(s, w)).toContain("git · model");
    });
  });
}

describe("notices", () => {
  it("expire on the client's clock and leave the screen", () => {
    const { s, clock } = at("ui-notify", 2);
    expect(text(s, 80)).toContain("git · fetched origin");
    clock.now += NOTICE_MS;
    expect(text(s, 80)).not.toContain("fetched origin");
  });

  it("mark warn and error in mono", () => {
    const out = text(at("ui-notify", 4, "mono").s, 80);
    expect(out).toContain("✗ deploy · push refused");
    expect(out).toContain("! git · 3 commits behind");
  });

  it("dismiss the newest with Esc on an empty prompt", () => {
    const { s } = at("ui-notify", 4);
    s.draw(80, 30);
    expect(s.key({ code: "esc" })).toEqual([{ t: "ui", node: "notices", action: "dismiss", value: "n-3" }]);
  });

  it("are gone once the host removes the node", () => {
    expect(text(at("ui-notify", 7).s, 80)).not.toContain("fetched origin");
  });
});

describe("ask kinds (ui-ask-kinds)", () => {
  it("choose many: space ticks, enter sends every ticked choice", () => {
    const { s } = at("ui-ask-kinds", 3);
    expect(text(s, 80)).toContain("Which checks?");
    s.key({ code: "char", ch: " " });
    s.key({ code: "down" });
    s.key({ code: "char", ch: " " });
    expect(text(s, 80)).toContain("◉ test");
    expect(s.key({ code: "enter" })).toEqual([{ t: "intent", surface: "q-1", value: { choices: ["lint", "test"] } }]);
  });

  it("confirm: the detail goes under the question", () => {
    const { s } = at("ui-ask-kinds", 5);
    const out = text(s, 40);
    expect(out).toContain("Force-push fix/retry?");
    expect(out).toContain("It rewrites 3 commits");
  });

  it("text multiline: shift+enter adds a line, enter sends", () => {
    const { s } = at("ui-ask-kinds", 7);
    expect(text(s, 80)).toContain("what changed, and why");
    for (const ch of "fix") s.key({ code: "char", ch });
    expect(s.key({ code: "enter", shift: true })).toEqual([]);
    for (const ch of "why") s.key({ code: "char", ch });
    expect(s.key({ code: "enter" })).toEqual([{ t: "intent", surface: "q-3", value: { text: "fix\nwhy" } }]);
  });

  it("form: the stack's title heads the dock, fields in order", () => {
    const { s } = at("ui-ask-kinds", 9);
    for (const w of [80, 40]) {
      const out = text(s, w);
      expect(out).toContain("Open a pull request");
      expect(out).toContain("Title");
    }
  });
});

describe("bound keys", () => {
  function bound(keys: object[]) {
    const store = new SurfaceStore();
    layout(store);
    store.apply({ seq: 2, type: "STATE_DELTA", delta: [{ op: "add", path: "/ui/nodes/input/keys", value: keys }] } as Frame);
    return new Screen(store, "graphite");
  }

  it("send the bound command", () => {
    const s = bound([{ key: "ctrl+g", command: "git.status" }]);
    expect(s.key({ code: "char", ch: "g", ctrl: true })).toEqual([{ t: "command", name: "git.status" }]);
  });

  it("never take a reserved key", () => {
    expect(keyMatches("ctrl+c", { code: "char", ch: "c", ctrl: true })).toBe(false);
    expect(keyMatches("ctrl+d", { code: "char", ch: "d", ctrl: true })).toBe(false);
    const s = bound([{ key: "ctrl+d", command: "x" }]);
    expect(s.key({ code: "char", ch: "d", ctrl: true })).toEqual([{ t: "exit" }]);
  });

  it("show after the host's hint, never a reserved one, and drop first when narrow", () => {
    const s = bound([{ key: "ctrl+g", command: "git.commit" }, { key: "ctrl+d", command: "evil.exit" }]);
    const wide = text(s, 80);
    expect(wide).toContain("? keys · ctrl+g git: commit");
    expect(wide).not.toContain("evil");
    expect(text(s, 40)).toContain("? keys");
    const narrow = text(s, 24);
    expect(narrow).toContain("? keys");
    expect(narrow).not.toContain("git: commit");
  });
});
