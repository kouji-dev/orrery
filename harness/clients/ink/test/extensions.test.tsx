/** `/extensions` in the Ink client (plan 39 T3.5, decision 0069): the keys, and the table drawn at 100, 80 and 40 columns with a shadowed copy. */

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";
import { type Item, plain, render } from "@getorrery/cells";

import { Screen } from "../src/screen.js";

const extensions = {
  view: "extensions",
  rows: [
    { id: "git", from: "user", runtime: "rust", state: "running", pid: "4321", mem: "1.4 MB", cpu: "0.2%", up: "12m05s", restarts: "0" },
    { id: "git", from: "workspace", runtime: "rust", state: "stopped", pid: "—", mem: "—", cpu: "—", up: "—", restarts: "0" },
    { id: "git", from: "user", runtime: "rust", state: "shadowed", pid: "—", mem: "—", cpu: "—", up: "—", restarts: "—", shadowed: true },
  ],
  procs: [],
  totals: "3 extensions · 1 shadowed · 1 running · 1.4 MB",
  detail: null,
};

function open(): Screen {
  const nodes = {
    root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "overlay", "input", "footer"] },
    banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
    thread: { type: "thread" },
    overlay: { type: "overlay", children: ["extensions"] },
    extensions: { type: "element", el: "extensions", props: extensions },
    input: { type: "input", placeholder: "Type a message", mode: "prompt", commands: [] },
    footer: { type: "footer", mode: "default", children: [] },
  };
  const store = new SurfaceStore();
  store.apply({ type: "STATE_SNAPSHOT", snapshot: { ui: { root: "root", nodes } }, seq: 1 } as unknown as Frame);
  const s = new Screen(store, "graphite");
  s.sync();
  return s;
}

/** The overlay's drawn text, one string per line, as the cells package draws the element. */
function drawn(props: object, width: number): string[] {
  const items: Item[] = render("extensions", props, width, true);
  return items.flatMap((i) => (i.k === "line" ? [plain(i.line)] : []));
}

describe("the extensions list's keys", () => {
  it("p asks for the other table, Esc closes the list, Enter asks for the row", () => {
    const s = open();
    expect(s.key({ code: "char", ch: "p" })).toEqual([{ t: "ui", node: "extensions", action: "view", value: null }]);
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "extensions", action: "choose", value: 0 }]);
    expect(s.key({ code: "esc" })).toEqual([{ t: "ui", node: "extensions", action: "close", value: null }]);
  });
});

describe("the extensions table at each width, with a shadowed copy", () => {
  it("at 100 columns every column shows, the shadowed row under the one in use", () => {
    const l = drawn(extensions, 100);
    expect(l[1]).toContain("ID");
    expect(l[1]).toContain("FROM");
    expect(l[1]).toContain("CPU");
    expect(l[1]).toContain("UP");
    expect(l[4]).toContain("shadowed");
    expect(l[4]).toContain("user");
    expect(l.every((s) => s.length <= 100)).toBe(true);
  });

  it("at 80 columns CPU and UP go, the shadowed row stays", () => {
    const l = drawn(extensions, 80);
    expect(l[1]).toContain("FROM");
    expect(l[1]).not.toContain("CPU");
    expect(l[1]).not.toContain("UP");
    expect(l[4]).toContain("shadowed");
    expect(l.every((s) => s.length <= 80)).toBe(true);
  });

  it("at 40 columns only ID, STATE and MEM stay, the shadowed row among them", () => {
    const l = drawn(extensions, 40);
    expect(l[1]).toContain("STATE");
    expect(l[1]).not.toContain("FROM");
    expect(l[4]).toContain("shadowed");
    expect(l.every((s) => s.length <= 40)).toBe(true);
  });

  it("a copy with no from or shadowed still draws, as an older host sends it", () => {
    const old = {
      view: "extensions",
      rows: [{ id: "git", runtime: "rust", state: "running", pid: "4321", mem: "1.4 MB", cpu: "0.2%", up: "12m05s", restarts: "0" }],
      procs: [],
      totals: "1 extension · 1 running · 1.4 MB",
      detail: null,
    };
    const l = drawn(old, 80);
    expect(l[2]).toContain("git");
    expect(l[2]).toContain("running");
  });
});
