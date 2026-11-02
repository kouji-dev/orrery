/** A view per agent (decision 0031 §4): the `agentview` element and the footer's switcher — as `el/agent.rs` and `el/chrome.rs` test them. */

import { describe, expect, it } from "vitest";

import { type Item, type Line, len, plain } from "../src/cells";
import { type AgentViewV, agentView, agentViewBody, agentViewHead } from "../src/el/agent";
import { footerLines } from "../src/el/chrome";
import { render } from "../src/el/mod";

function lines(items: Item[]): Line[] {
  return items.flatMap((i) => (i.k === "line" ? [i.line] : []));
}

const finder: AgentViewV = {
  kind: "agent",
  name: "dir-finder-1",
  state: "running",
  age: "3m",
  turns: 8,
  items: [
    { t: "brief", text: "find the top 3 folders" },
    { t: "tool", name: "builtin.bash", arg: "dir /s", state: "ok" },
    { t: "tool", name: "builtin.glob", arg: "**/*", state: "running" },
    { t: "text", text: "The top 3: **src**, docs, tests." },
    { t: "sent", text: "only count src" },
  ],
};

describe("an agent's view", () => {
  it("is its header over its thread: brief, folded calls, what it said, a message not yet taken", () => {
    const head = agentViewHead(finder, 100, false).map(plain);
    expect(head[0]).toBe("dir-finder-1 · running · 3m · 8 turns");
    expect(head[1]!.startsWith("───")).toBe(true);
    const body = agentViewBody(finder, 100, false).map(plain);
    const all = body.join("\n");
    expect(body[0]!.startsWith("> find the top 3 folders")).toBe(true);
    expect(all).toContain("dir /s");
    expect(all).toContain("**/*");
    expect(all).toContain("The top 3: src, docs, tests.");
    expect(all).toContain("steer pending: only count src");
    const toolRows = body.flatMap((r, i) => (r.includes("dir /s") || r.includes("**/*") ? [i] : []));
    expect(toolRows.length).toBe(2);
    expect(toolRows[1]).toBe(toolRows[0]! + 1);
    for (const w of [40, 100]) for (const l of lines(agentView(finder, w, true))) expect(len(l)).toBeLessThanOrEqual(w);
    expect(plain(agentViewHead(finder, 40, true)[0]!).startsWith("dir-finder-1 · running")).toBe(true);
    expect(lines(render("agentview", finder, 80, false)).map(plain)[0]).toBe("dir-finder-1 · running · 3m · 8 turns");
  });

  it("of a process is its log, and an empty one says so", () => {
    const p: AgentViewV = {
      kind: "process",
      name: "pnpm dev",
      state: "running",
      age: "2m",
      port: 5173,
      items: [
        { t: "log", text: "ready in 300ms" },
        { t: "log", text: "GET /" },
      ],
    };
    expect(plain(agentViewHead(p, 80, false)[0]!)).toBe("pnpm dev · running · 2m · :5173 · log");
    expect(agentViewBody(p, 80, false).map(plain)).toEqual(["ready in 300ms", "GET /"]);
    expect(plain(agentViewBody({ kind: "agent", name: "a-1", state: "running", items: [] }, 40, false)[0]!)).toContain("nothing in its thread yet");
  });
});

describe("the view switcher", () => {
  const rows = (v: Record<string, unknown>, w: number, m: boolean) => footerLines(v, w, m).map(plain);
  it("names every view over the footer, the one on screen inverse, the cursor underlined, names cut to 8 under 64 columns", () => {
    expect(rows({ model: "m", views: ["main"] }, 100, false).length).toBe(1);
    const v = { model: "m", views: ["main", "dir-finder-1", "dir-finder-win-2"], view: "dir-finder-1" };
    const wide = rows(v, 100, false);
    expect(wide.length).toBe(2);
    expect(wide[0]!.startsWith("views main · dir-finder-1 · dir-finder-win-2")).toBe(true);
    const line = footerLines(v, 100, false)[0]!;
    expect(line.some((s) => s.k === "t" && s.text === "dir-finder-1" && s.cls === "inv i")).toBe(true);
    expect(rows(v, 100, true)[0]).toContain("›dir-finder-1 ");
    const f = { ...v, switcher: 2 };
    const on = footerLines(f, 100, false)[0]!;
    expect(on.some((s) => s.k === "t" && s.text === "dir-finder-win-2" && s.cls === "i u b")).toBe(true);
    expect(rows(f, 100, true)[0]).toContain("[dir-finder-win-2]");
    const narrow = rows(f, 40, true);
    expect(narrow.length).toBe(3);
    expect(narrow[0]).toBe("views main · ›dir-find · [dir-find]");
    for (const r of narrow) expect([...r].length).toBeLessThanOrEqual(40);
    const many = { ...f, views: ["main", "alpha-agent-1", "beta-agent-2", "gamma-agent-3", "delta-agent-4"], view: "beta-agent-2", switcher: null };
    expect(rows(many, 40, false)[0]).toBe("views ‹ beta-age ›  3/5");
  });

  it("draws each view in its state: running plain, done green, failed red, stopped dim; glyphs in mono", () => {
    const v = {
      model: "m",
      views: ["main", "run-1", "ok-2", "bad-3", "halt-4"],
      view: "ok-2",
      view_states: { "run-1": "running", "ok-2": "done", "bad-3": "failed", "halt-4": "stopped" },
    };
    const line = footerLines(v, 100, false)[0]!;
    const cls = (name: string) => line.flatMap((s) => (s.k === "t" && s.text === name ? [s.cls] : []))[0];
    expect(["main", "run-1", "ok-2", "bad-3", "halt-4"].map(cls)).toEqual(["i", "i", "inv ok", "er", "dd"]);
    expect(rows(v, 100, true)[0]).toBe("views main · run-1 · ›ok-2 ✓ · bad-3 ✗ · halt-4 ■");
    expect(rows(v, 40, true)[0]).toBe("views ‹ ›ok-2 ✓ ›  3/5");
  });

  it("colours the view's header as the switcher does", () => {
    for (const [state, c, mono] of [
      ["running", "i", "a-1 · running"],
      ["done", "ok", "a-1 · done ✓"],
      ["failed", "er", "a-1 · failed ✗"],
      ["killed", "er", "a-1 · killed ✗"],
      ["stopped", "dd", "a-1 · stopped ■"],
    ] as const) {
      const p: AgentViewV = { kind: "agent", name: "a-1", state, items: [] };
      expect(agentViewHead(p, 80, false)[0]!.some((s) => s.k === "t" && s.text === state && s.cls === c)).toBe(true);
      expect(plain(agentViewHead(p, 80, true)[0]!)).toBe(mono);
    }
  });
});

describe("null props", () => {
  it("a null member draws as absent, in any view", () => {
    const ext = { view: "extensions", rows: [], batch: { items: [{ id: "anthropic", step: "download", state: "running", fix: null }], summary: null } };
    expect(lines(render("extensions", ext, 80, false)).map(plain).some((s) => s.includes("anthropic · download"))).toBe(true);
    const st = { state: "idle", title: "ready", elapsed: "1s", detail: null, tokens: null };
    expect(() => render("status", st, 80, false)).not.toThrow();
  });
});
