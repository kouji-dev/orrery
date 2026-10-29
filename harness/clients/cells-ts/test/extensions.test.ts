/** `/extensions` in the overlay (plan 39 T3.5, decision 0069): the table at 100, 80 and 40 columns, the shadowed copy, the fix on a failed row, the empty state — as `el/extensions.rs` tests them. */

import { describe, expect, it } from "vitest";

import { type Item, type Line, len, plain } from "../src/cells";
import { type ExtensionsView, extensions } from "../src/el/extensions";
import { render } from "../src/el/mod";
import { options } from "../src/from";

const frame: ExtensionsView = {
  view: "extensions",
  rows: [
    { id: "agents-default", from: "user", runtime: "rust", state: "running", pid: "4321", mem: "1.4 MB", cpu: "0.2%", up: "12m05s", restarts: "0" },
    { id: "git", from: "workspace", runtime: "rust", state: "stopped", pid: "—", mem: "—", cpu: "—", up: "—", restarts: "0" },
    { id: "git", from: "user", runtime: "rust", state: "stopped", pid: "—", mem: "—", cpu: "—", up: "—", restarts: "—", shadowed: true },
    { id: "mail", from: "user", runtime: "node", state: "crashed", pid: "—", mem: "—", cpu: "—", up: "—", restarts: "3", failed: true },
  ],
  procs: [],
  totals: "3 extensions · 1 shadowed · 1 running · 1.4 MB",
  detail: null,
  cursor: 0,
};

function lines(items: Item[]): Line[] {
  return items.flatMap((i) => (i.k === "line" ? [i.line] : []));
}

function text(p: ExtensionsView, w: number, m: boolean): string[] {
  return lines(extensions(p, w, m)).map((l) => plain(l));
}

/** The text runs of a line that carry words (not the padding), with their style class. */
function words(l: Line): { text: string; cls: string }[] {
  return l.flatMap((s) => (s.k === "t" && s.text.trim() !== "" ? [{ text: s.text.trim(), cls: s.cls }] : []));
}

/** The shadowed copy's line, the one that says `shadowed` and no `running`. */
function shadowedLine(items: Item[]): Line {
  const found = lines(items).find((l) => plain(l).includes("shadowed") && !plain(l).includes("extensions ·"));
  if (!found) throw new Error("no shadowed row");
  return found;
}

describe("the extensions overlay", () => {
  it("at 100 columns shows every column, the shadowed copy dim, the fix and the totals", () => {
    const items = extensions(frame, 100, false);
    const l = lines(items).map((x) => plain(x));
    for (const word of ["ID", "FROM", "RUNTIME", "STATE", "PID", "MEM", "CPU", "UP", "RESTARTS"]) {
      expect(l[1]).toContain(word);
    }
    expect(l[3]).toContain("workspace");
    const shadow = shadowedLine(items);
    expect(plain(shadow)).toContain("user");
    const cells = words(shadow);
    expect(cells.length).toBeGreaterThan(0);
    for (const c of cells) expect(c.cls, c.text).toBe("d");
    expect(l.some((s) => s.trim() === "orrery ext show mail")).toBe(true);
    expect(l.some((s) => s.includes("3 extensions · 1 shadowed · 1 running · 1.4 MB"))).toBe(true);
    expect(l[l.length - 1]).toContain("p processes · enter details · esc close");
  });

  it("at 80 columns drops CPU and UP, and the shadowed row keeps its place under the one in use", () => {
    const l = text(frame, 80, false).map((s) => s.trimEnd());
    expect(l[0]).toContain("Extensions 3");
    expect(l[1]).toContain("FROM");
    expect(l[1]).not.toContain("CPU");
    expect(l[1]).not.toContain("UP");
    expect(l[1]).toContain("RESTARTS");
    expect(l.slice(1, 7)).toEqual([
      "  ID              FROM       RUNTIME  STATE     PID   MEM     RESTARTS",
      "❯ agents-default  user       rust     running   4321  1.4 MB  0",
      "  git             workspace  rust     stopped   —     —       0",
      "  git             user       rust     shadowed  —     —       —",
      "  mail            user       node     crashed   —     —       3",
      "    orrery ext show mail",
    ]);
    expect(l[7]).toBe("  3 extensions · 1 shadowed · 1 running · 1.4 MB");
    expect(l[8]).toContain("p processes · enter details · esc close");
  });

  it("at 40 columns keeps ID, STATE and MEM, the shadowed row too, and no line is wider than 40", () => {
    const items = extensions(frame, 40, false);
    const l = lines(items).map((x) => plain(x));
    expect(l[1]).toContain("ID");
    expect(l[1]).toContain("STATE");
    expect(l[1]).toContain("MEM");
    expect(l[1]).not.toContain("FROM");
    expect(l[1]).not.toContain("RESTARTS");
    const shadow = shadowedLine(items);
    expect(plain(shadow)).toContain("shadowed");
    expect(plain(shadow)).not.toContain("user");
    for (const c of words(shadow)) expect(c.cls, c.text).toBe("d");
    for (const line of items.flatMap((i) => (i.k === "line" ? [i.line] : []))) expect(len(line)).toBeLessThanOrEqual(40);
    // The totals keep whole parts from the left, as many as fit.
    expect(l).toContain("  3 extensions · 1 shadowed · 1 running");
  });

  it("a row without from or shadowed still draws, and no row is dim", () => {
    const old: ExtensionsView = {
      view: "extensions",
      rows: [{ id: "git", runtime: "rust", state: "running", pid: "4321", mem: "1.4 MB", cpu: "0.2%", up: "12m05s", restarts: "0" }],
      totals: "1 extension · 1 running · 1.4 MB",
    };
    const items = extensions(old, 80, false);
    const l = lines(items).map((x) => plain(x));
    expect(l[1]).toContain("FROM");
    expect(l[2]).toContain("git");
    expect(l[2]).toContain("running");
    for (const c of words(lines(items)[2]!)) expect(c.cls, c.text).toBe("");
  });

  it("empty, it names the two folders and orrery install", () => {
    const l = text({ view: "extensions", rows: [], totals: "" }, 80, true);
    const sep = process.platform === "win32" ? "\\" : "/";
    expect(l[1]).toBe(`  No extensions in ~${sep}.orrery${sep}extensions or .orrery${sep}extensions`);
    expect(l[2]).toBe("  orrery install <source>");
    expect(l).toHaveLength(3);
  });

  it("a detail's dim line is drawn dim, and the rest as given", () => {
    const detail: ExtensionsView = {
      view: "detail",
      detail: {
        title: "git",
        lines: [
          ["from", "workspace · .orrery\\extensions\\git"],
          ["shadows", "user · ~\\.orrery\\extensions\\git", "d"],
        ],
      },
      rows: [],
    };
    const items = extensions(detail, 80, false);
    const l = lines(items).map((x) => plain(x));
    expect(l[0]).toContain("git");
    expect(l[1]).toBe("  from      workspace · .orrery\\extensions\\git");
    expect(l[2]).toBe("  shadows   user · ~\\.orrery\\extensions\\git");
    expect(words(lines(items)[2]!).every((c) => c.cls === "d")).toBe(true);
    expect(words(lines(items)[1]!).find((c) => c.text.startsWith("workspace"))?.cls).toBe("");
  });

  it("a row's details are its facts, and the cursor's row is the one Enter picks", () => {
    const detail: ExtensionsView = { view: "detail", detail: { title: "git", lines: [["state", "running"]] }, rows: [] };
    const d = text(detail, 80, false);
    expect(d[0]).toContain("git");
    expect(d.some((s) => s.includes("state") && s.includes("running"))).toBe(true);
    expect(options("extensions", frame)).toBe(4);
    expect(options("extensions", { ...frame, view: "extensions", detail: { title: "git", lines: [] } })).toBe(0);
  });

  it("is drawn from its props by the element registry", () => {
    const items = render("extensions", frame, 80, true);
    expect(items.length).toBeGreaterThan(3);
  });
});
