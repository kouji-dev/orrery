/** `/extensions` in the overlay (decision 0100 §1): the one list at 80 and 40 columns and in mono, its states, the processes and a row's details — as `el/extensions.rs` tests them. */

import { describe, expect, it } from "vitest";

import { type Item, type Line, len, plain } from "../src/cells";
import { type ExtensionsView, extensions } from "../src/el/extensions";
import { render } from "../src/el/mod";
import { options } from "../src/from";

/** An update, an unloaded one, a built-in and one not installed, the list 2h old. */
const frame: ExtensionsView = {
  view: "extensions",
  filter: "all",
  rows: [
    { id: "ci-watch", version: "1.2.0", kinds: ["ui", "tools"], installed: true, loaded: true, update: "1.3.0", mark: "update", subtitle: "1.2.0 · ui, tools · loaded" },
    { id: "mail", version: "0.4.0", kinds: ["tools"], installed: true, loaded: false, mark: "installed", subtitle: "0.4.0 · tools · unloaded" },
    { id: "git", version: "0.3.0", kinds: ["tools"], installed: true, loaded: true, builtin: true, mark: "installed", subtitle: "comes with Orrery · tools · loaded" },
    { id: "jira", version: "0.4.2", kinds: ["tools"], author: "example", mark: "available", subtitle: "tools · example · Jira issues as tools." },
  ],
  counts: { all: 4, installed: 3, updates: 1, unloaded: 1 },
  list: { age: "2h", refreshing: false, offline: false, failed: null },
  roles: { "session-store": "session-sqlite", provider: "anthropic", client: "ratatui" },
  totals: "4 listed · 3 installed · 1 update · 1 unloaded",
  cursor: 0,
};

function lines(items: Item[]): Line[] {
  return items.flatMap((i) => (i.k === "line" ? [i.line] : []));
}

function text(p: ExtensionsView, w: number, m: boolean): string[] {
  return lines(extensions(p, w, m)).map((l) => plain(l));
}

describe("the extensions list", () => {
  it("at 80 columns: the filters, the roles, the marks, the new version on the right, the totals, the keys", () => {
    const l = text(frame, 80, false);
    expect(l[0]).toContain("Extensions");
    expect(l[0]).toContain("esc close");
    expect(l[1]).toContain("/ search extensions…");
    expect(l[2]).toContain("All 4");
    expect(l[2]).toContain("Updates 1");
    expect(l[3]).toContain("provider anthropic");
    const ci = l.find((s) => s.includes("ci-watch"))!;
    expect(ci).toContain("↑ ci-watch");
    expect(ci.trimEnd().endsWith("↑ 1.3.0")).toBe(true);
    expect(l.some((s) => s.includes("○ jira"))).toBe(true);
    expect(l.some((s) => s.includes("4 listed · 3 installed"))).toBe(true);
    expect(l[l.length - 1]).toContain("p processes");
    expect(l.some((s) => s.includes("space select"))).toBe(true);
    expect(l.every((s) => s.length <= 80)).toBe(true);
  });

  it("an unloaded row is dim, its subtitle in words", () => {
    const segs = lines(extensions(frame, 80, false)).flat();
    expect(segs.some((s) => s.k === "t" && s.text === "mail" && s.cls === "dd")).toBe(true);
    expect(segs.some((s) => s.k === "t" && s.text.includes("unloaded") && s.cls === "dd")).toBe(true);
  });

  it("at 40 columns every line fits and the role ids drop", () => {
    for (const line of lines(extensions(frame, 40, false))) expect(len(line)).toBeLessThanOrEqual(40);
    expect(text(frame, 40, false)[3]).not.toContain("anthropic");
  });

  it("mono puts the active filter in brackets and the roles' marks in words", () => {
    const l = text(frame, 80, true);
    expect(l[2]).toContain("[All 4]");
    expect(l[3]).toContain("[ok]");
  });

  it("loading: `—` for what the list does not know yet, and the fetch named", () => {
    const l = text({ ...frame, list: { refreshing: true } }, 80, false);
    expect(l[2]).toContain("All —");
    expect(l.some((s) => s.includes("fetching the list from orrery-releases"))).toBe(true);
  });

  it("offline with nothing cached: the way that needs no list, and r", () => {
    const l = text({ ...frame, list: { offline: true, failed: "connection refused" } }, 80, false);
    expect(l[0]).toContain("offline");
    expect(l.some((s) => s.includes("No list: offline"))).toBe(true);
    expect(l.some((s) => s.includes("r retry the list"))).toBe(true);
  });

  it("an empty search says what was searched", () => {
    const l = text({ ...frame, query: "kubernetes", rows: [] }, 80, false);
    expect(l.some((s) => s.includes("/ kubernetes") && s.includes("0 of 4"))).toBe(true);
    expect(l.some((s) => s.includes('Nothing matches "kubernetes"'))).toBe(true);
  });

  it("a missing provider: ✗ in the roles and the fix above the rows", () => {
    const l = text({ ...frame, roles: { "session-store": "session-sqlite", provider: null, client: "ratatui" } }, 80, false);
    expect(l[3]).toContain("✗ provider none");
    expect(l.some((s) => s.includes("No provider is installed"))).toBe(true);
  });

  it("empty, it names the two folders and orrery install", () => {
    const l = text({ view: "extensions", rows: [], totals: "" }, 80, true);
    const sep = process.platform === "win32" ? "\\" : "/";
    expect(l.some((s) => s === `  No extensions in ~${sep}.orrery${sep}extensions or .orrery${sep}extensions`)).toBe(true);
    expect(l.some((s) => s === "  orrery install <source>")).toBe(true);
  });

  it("the processes stay behind p", () => {
    const l = text({ view: "processes", procs: [{ pid: "100", runtime: "kernel", mem: "3.0 MB", cpu: "—", up: "1m30s", hosts: "—" }], totals: "" }, 80, false);
    expect(l[0]).toContain("Processes 1");
    expect(l[1]).toContain("EXTENSIONS");
    expect(l[l.length - 1]).toContain("p extensions");
  });

  it("a detail's dim line is drawn dim, Esc goes back", () => {
    const detail: ExtensionsView = {
      view: "detail",
      detail: { title: "git", lines: [["from", "workspace · /w/git"], ["shadows", "user · /u/git", "d"]] },
      rows: [],
    };
    const items = extensions(detail, 80, false);
    const l = lines(items).map((x) => plain(x));
    expect(l[0]).toContain("esc back");
    expect(l[1]).toBe("  from       workspace · /w/git");
    expect(lines(items)[2]!.some((s) => s.k === "t" && s.text === "user · /u/git" && s.cls === "d")).toBe(true);
  });

  it("the rows are what Enter picks from; a detail has none", () => {
    expect(options("extensions", frame)).toBe(4);
    expect(options("extensions", { ...frame, detail: { title: "git", lines: [] } })).toBe(0);
  });

  it("is drawn from its props by the element registry", () => {
    expect(render("extensions", frame, 80, true).length).toBeGreaterThan(3);
  });
});

describe("a list taller than its height", () => {
  it("keeps the head, totals and keys, and windows the rows around the cursor (as el/extensions.rs)", () => {
    const rows = frame.rows!;
    const p: ExtensionsView = { ...frame, rows: [...rows, ...rows, ...rows, ...rows, ...rows], height: 16, cursor: 10 };
    const l = text(p, 80, false);
    expect(l.length).toBeLessThanOrEqual(16);
    expect(l[0]).toContain("Extensions");
    expect(l.some((s) => /\d+ more above/.test(s))).toBe(true);
    expect(l.some((s) => /\d+ more below/.test(s))).toBe(true);
    expect(l.some((s) => s.startsWith("❯"))).toBe(true);
    expect(l.some((s) => s.includes("4 listed"))).toBe(true);
    expect(l[l.length - 1]).toContain("p processes");
    expect(text({ ...p, height: null }, 80, false).length).toBeGreaterThan(40);
  });
});
