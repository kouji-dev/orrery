/**
 * Plan 41 W3.3 in the fullscreen screen (decision 0087, W0.2): a pane is a
 * column at 25% from the top row down to the footer, folds into a band row
 * when narrow, F6 moves the keys into it and Esc closes it; the band sits right
 * above the input, at most three rows.
 */

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";
import type { Placed, Surface, UiDoc } from "@getorrery/protocol";

import { Screen } from "../src/screen.js";
import { frames, offset } from "./fake.js";

const CI = "placed:ext:ci-watch:ci";
const text = (value: string): Surface => ({ kind: { t: "text", value } });

interface Opts {
  right?: [Placed, Surface | null][];
  left?: [Placed, Surface | null][];
  band?: [Placed, Surface | null][];
  kind?: "graphite" | "mono";
}

/** The ui-notify layout, with what `o` places. */
function screen(o: Opts = {}): Screen {
  const snap = structuredClone(frames("ui-notify")[0]!) as Frame & { snapshot: { ui: UiDoc } };
  const doc = snap.snapshot.ui;
  doc.placed = {};
  const put = (list: [Placed, Surface | null][] | undefined): string[] =>
    (list ?? []).map(([p, s]) => {
      const id = `placed:${p.owner}:${p.id}`;
      doc.nodes[id] = s ? { type: "surface", surface: s } : { type: "surface", surface: text("") };
      doc.placed![id] = p;
      return id;
    });
  const root = doc.nodes[doc.root] as { left?: string[]; right?: string[] };
  root.right = put(o.right);
  root.left = put(o.left);
  (doc.nodes["dock"] as { band?: string[] }).band = put(o.band);
  const store = new SurfaceStore();
  store.apply(snap);
  return new Screen(store, o.kind ?? "graphite", () => 1_000);
}

const ci = (o: Partial<Placed> = {}): Placed => ({ id: "ci", owner: "ext:ci-watch", placement: "pane.right", title: "CI · feat/retry", ...o });
const jobs = text("✓ lint 0:42\n✓ unit 3:10\n● e2e running\n✗ preview failed");
const lines = (s: Screen, w: number, h = 30) => Screen.text(s.draw(w, h)).split("\n");

describe("a pane", () => {
  for (const [w, pw] of [
    [120, 30],
    [80, 20],
  ] as const) {
    it(`is 25% of ${w} columns, from the top row down to the footer`, () => {
      const s = screen({ right: [[ci(), jobs]] });
      const out = lines(s, w);
      const bar = w - pw;
      for (const l of out) expect(l.length).toBeLessThanOrEqual(w);
      expect(out[0]!.indexOf("CI · feat/retry")).toBe(bar + 2);
      expect(out[0]![bar]).toBe("│");
      expect(out.find((l) => l.includes("ci-watch"))!.indexOf("ci-watch")).toBe(bar + 2);
      expect(out.some((l) => l.includes("✗ preview failed"))).toBe(true);
      // The footer runs under both, full width: no rule in it.
      expect(out.at(-1)![bar]).not.toBe("│");
      // Rows above the footer all carry the pane's rule.
      expect(out.filter((l) => l[bar] === "│").length).toBeGreaterThan(20);
    });
  }

  it("on the left puts the thread to its right", () => {
    const out = lines(screen({ left: [[ci({ placement: "pane.left" }), jobs]] }), 120);
    expect(out[0]!.indexOf("CI · feat/retry")).toBe(0);
    expect(out[0]![29]).toBe("│");
  });

  it("at 40 columns folds into one band row: owner, ▸, title", () => {
    const out = lines(screen({ right: [[ci(), jobs]] }), 40);
    expect(out.some((l) => l.startsWith("ci-watch  ▸ CI · feat/retry"))).toBe(true);
    expect(out.some((l) => l.includes("✓ lint"))).toBe(false);
    for (const l of out) expect(l.length).toBeLessThanOrEqual(40);
  });

  it("draws loading in its owner's name, and stopped with the fix", () => {
    expect(lines(screen({ right: [[ci({ state: "loading" }), null]] }), 120).join("\n")).toContain("ci-watch starting");
    const stopped = lines(screen({ right: [[ci({ state: "stopped" }), jobs]] }), 120).join("\n");
    expect(stopped).toContain("✗ ci-watch stopped");
    expect(stopped).toContain("/ext restart ci-watch");
  });

  it("is not drawn when nothing is placed, nor when hidden", () => {
    const bare = lines(screen(), 120).join("\n");
    expect(lines(screen({ right: [[ci({ placement: "hidden" }), jobs]] }), 120).join("\n")).toBe(bare);
    expect(bare).not.toContain("ci-watch");
  });

  it("reads the same without colour", () => {
    const out = lines(screen({ right: [[ci(), jobs]], kind: "mono" }), 80);
    expect(out[0]![60]).toBe("│");
    expect(out.join("\n")).toContain("✓ lint 0:42");
  });
});

describe("focus", () => {
  it("F6 moves into the pane, Esc closes it for the session; the thread keeps its scroll", () => {
    const s = screen({ right: [[ci(), jobs]] });
    s.draw(120, 30);
    expect(s.key({ code: "f6" })).toEqual([]);
    expect(s.paneFocus).toBe("right");
    expect(lines(s, 120)[0]![90]).toBe("┃");
    expect(Screen.text(s.draw(120, 30))).toContain("esc close");
    s.key({ code: "esc" });
    expect(s.paneFocus).toBeNull();
    expect(s.scroll).toBe(0);
    expect(lines(s, 120).join("\n")).not.toContain("✓ lint 0:42");
  });

  it("x closes the focused pane too; F6 past the last leaves it drawn", () => {
    const s = screen({ left: [[ci({ id: "l", placement: "pane.left", title: "Left" }), jobs]], right: [[ci(), text("right body")]] });
    s.draw(160, 30);
    s.key({ code: "f6" });
    s.key({ code: "char", ch: "x" });
    expect(s.paneFocus).toBeNull();
    const out = lines(s, 160).join("\n");
    expect(out).not.toContain("✓ lint 0:42");
    expect(out).toContain("right body");
    s.key({ code: "f6" });
    s.key({ code: "f6" });
    expect(s.paneFocus).toBeNull();
    expect(lines(s, 160).join("\n")).toContain("right body");
  });

  it("ctrl+p hides the whole right pane (PR board and Standup) and brings it back, as ratatui does", () => {
    const s = screen({
      right: [
        [ci({ id: "board", owner: "ext:pr-board", title: "PR board" }), text("20 open · 0 reviewed")],
        [ci({ id: "standup", owner: "ext:pr-board", title: "Standup" }), text("Today · 2026-11-08.md")],
      ],
    });
    expect(lines(s, 120).join("\n")).toContain("PR board");
    expect(s.key({ code: "char", ch: "p", ctrl: true })).toEqual([]);
    let out = lines(s, 120).join("\n");
    expect(out).toContain("◉ pane.right  PR board · Standup");
    expect(out).toContain("space show/hide");
    s.key({ code: "char", ch: " " });
    expect(lines(s, 120).join("\n")).toContain("○ pane.right  PR board · Standup");
    s.key({ code: "esc" });
    out = lines(s, 120).join("\n");
    expect(out).not.toContain("PR board");
    expect(out).not.toContain("20 open");
    s.key({ code: "char", ch: "p", ctrl: true });
    s.key({ code: "char", ch: " " });
    s.key({ code: "esc" });
    expect(lines(s, 120).join("\n")).toContain("PR board");
  });

  it("F6 cycles left, right, then the input", () => {
    const s = screen({ left: [[ci({ id: "l", placement: "pane.left" }), jobs]], right: [[ci(), jobs]] });
    s.draw(160, 30);
    s.key({ code: "f6" });
    expect(s.paneFocus).toBe("left");
    s.key({ code: "f6" });
    expect(s.paneFocus).toBe("right");
    s.key({ code: "f6" });
    expect(s.paneFocus).toBeNull();
  });

  it("scrolls the pane on its own, never the thread", () => {
    const long = text(Array.from({ length: 60 }, (_, i) => `job ${i}`).join("\n"));
    const s = screen({ right: [[ci(), long]] });
    s.draw(120, 20);
    s.key({ code: "f6" });
    for (let i = 0; i < 3; i++) s.key({ code: "down" });
    const out = lines(s, 120, 20);
    expect(s.paneScroll.right).toBe(3);
    expect(s.scroll).toBe(0);
    // Three rows down: the head is gone and `job 0` sits on the top row.
    expect(out[0]).toContain("job 0");
    s.key({ code: "end" });
    s.draw(120, 20);
    expect(s.paneScroll.right).toBeGreaterThan(3);
  });

  it("F6 does nothing when the pane is folded", () => {
    const s = screen({ right: [[ci(), jobs]] });
    s.draw(40, 30);
    s.key({ code: "f6" });
    expect(s.paneFocus).toBeNull();
  });
});

describe("the band", () => {
  const row = (owner: string, id: string): [Placed, Surface] => [{ id, owner: `ext:${owner}`, placement: "band" }, text(`${id} running`)];

  for (const w of [120, 80, 40]) {
    it(`draws a row each above the input at ${w} columns, at most 3, then +N more`, () => {
      const out = lines(screen({ band: [row("deploy-bot", "staging"), row("ci-watch", "e2e"), row("pr-bot", "review"), row("ci-watch", "lint")] }), w);
      const at = out.findIndex((l) => l.startsWith("deploy-bot  staging running"));
      expect(at).toBeGreaterThan(0);
      expect(out[at + 1]).toMatch(/^ci-watch {4}e2e running/);
      expect(out[at + 2]).toMatch(/^pr-bot {6}review running/);
      expect(out[at + 3]).toBe("+1 more · /ui lists every placement");
      for (const l of out) expect(l.length).toBeLessThanOrEqual(w);
    });
  }

  it("folds a pane into its rows when narrow, the band's own after", () => {
    const out = lines(screen({ right: [[ci(), jobs]], band: [row("deploy-bot", "staging")] }), 40);
    const fold = out.findIndex((l) => l.includes("▸ CI · feat/retry"));
    expect(fold).toBeGreaterThan(0);
    expect(out[fold + 1]).toContain("staging running");
  });
});

/** The ui-notify layout with A2UI surfaces placed, each `{placed, components}`; `input` is laid over the input node. */
function a2uiScreen(list: [Placed, unknown[]][], input: Record<string, unknown> = {}, after: Frame[] = []): Screen {
  const snap = structuredClone(frames("ui-notify")[0]!) as Frame & { snapshot: { ui: UiDoc } };
  const doc = snap.snapshot.ui as UiDoc & { components?: Record<string, unknown> };
  doc.placed = {};
  doc.components = {};
  const right: string[] = [];
  for (const [p, components] of list) {
    const id = `placed:${p.owner}:${p.id}`;
    const name = `${p.owner}#${p.id}`;
    doc.nodes[id] = { type: "component", component: name, data: `/data/${p.owner}/${p.id}` } as UiDoc["nodes"][string];
    doc.placed![id] = p;
    doc.components[name] = { catalogId: "https://getorrery.dev/a2ui/catalog/v1.json", components };
    if (p.placement === "pane.right") right.push(id);
  }
  (doc.nodes[doc.root] as { right?: string[] }).right = right;
  const inputId = Object.keys(doc.nodes).find((k) => doc.nodes[k]!.type === "input")!;
  Object.assign(doc.nodes[inputId]!, input);
  const store = new SurfaceStore();
  store.apply(snap);
  for (const f of after) store.apply(f);
  return new Screen(store, "graphite", () => 1_000);
}

const said = (id: string, value: string) => [{ id: "root", component: "Text", text: value }];

describe("mods (decision 0124)", () => {
  it("several surfaces in one pane are tabs: ← → switch the one shown", () => {
    const s = a2uiScreen([
      [{ id: "runs", owner: "ext:ci", placement: "pane.right", title: "Runs" }, said("runs", "the runs body")],
      [{ id: "prs", owner: "ext:pr", placement: "pane.right", title: "PRs" }, said("prs", "the prs body")],
    ]);
    let out = lines(s, 120).join("\n");
    expect(out).toContain("Runs");
    expect(out).toContain("PRs");
    expect(out).toContain("the runs body");
    expect(out).not.toContain("the prs body");
    s.key({ code: "f6" });
    s.key({ code: "right" });
    out = lines(s, 120).join("\n");
    expect(out).toContain("the prs body");
    expect(out).not.toContain("the runs body");
  });

  it("x closes the tab shown and moves to the next; Esc closes that one too, as ratatui does", () => {
    const s = a2uiScreen([
      [{ id: "runs", owner: "ext:ci", placement: "pane.right", title: "Runs" }, said("runs", "the runs body")],
      [{ id: "prs", owner: "ext:pr", placement: "pane.right", title: "PRs" }, said("prs", "the prs body")],
      [{ id: "logs", owner: "ext:lg", placement: "pane.right", title: "Logs" }, said("logs", "the logs body")],
    ]);
    lines(s, 120);
    s.key({ code: "f6" });
    s.key({ code: "char", ch: "x" });
    expect(s.paneFocus).toBe("right");
    let out = lines(s, 120).join("\n");
    expect(out).not.toContain("Runs");
    expect(out).toContain("the prs body");
    s.key({ code: "esc" });
    expect(s.paneFocus).toBeNull();
    out = lines(s, 120).join("\n");
    expect(out).not.toContain("PRs");
    expect(out).toContain("the logs body");
  });

  it("a secret TextField is drawn masked: its value never reaches the screen (decision 0127)", () => {
    const secret = [{ id: "root", component: "TextField", label: "API key", value: "sk-live-123", metadata: { extensions: { dev_getorrery: { secret: true } } } }];
    const out = lines(a2uiScreen([[{ id: "key", owner: "ext:keys", placement: "pane.right", title: "Keys" }, secret]]), 120).join("\n");
    expect(out).toContain("API key");
    expect(out).not.toContain("sk-live-123");
  });

  it("staged text goes in the input once per seq", () => {
    const s = a2uiScreen([], { staged: { text: "Review PR #12.", by: "ext:pr", seq: 1 } });
    lines(s, 80);
    expect(s.text).toBe("Review PR #12.");
    s.text = "my own words";
    lines(s, 80);
    expect(s.text).toBe("my own words");
  });

  it("an after.tool surface draws under the tool rows its match names, from /site", () => {
    const under = (match: string) =>
      a2uiScreen(
        [[{ id: "exit", owner: "ext:x", placement: "after.tool", title: "exit", match }, [
          { id: "root", component: "Text", text: { "@call": "formatString", args: { value: "ran ${/site/tool}: ${/site/status}" } } },
        ]]],
        {},
        offset(frames("tool-call"), 100),
      );
    expect(lines(under("read"), 100, 40).join("\n")).toContain("⎿ ran builtin.read: ok");
    expect(lines(under("bash"), 100, 40).join("\n")).not.toContain("ran builtin.read");
  });
});
