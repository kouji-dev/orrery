/**
 * `/extensions` in the Ink client (decision 0100 §1, decision 0096): the keys
 * ask the host as ratatui's do, and every state of the shared props fixture
 * (`conformance/design/props/extensions.json`, board H2·40) draws at 80, 40
 * and 40 without colour exactly as ratatui's snapshot of it
 * (`ratatui/tests/snapshots/extensions__extensions-<state>.snap`; the pending
 * `.snap.new` when none was accepted yet).
 */

import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";
import { len, plain, render } from "@getorrery/cells";

import { Screen } from "../src/screen.js";

const here = dirname(fileURLToPath(import.meta.url));
const clients = join(here, "../..");

const fixture = JSON.parse(readFileSync(join(clients, "conformance", "design", "props", "extensions.json"), "utf8")) as {
  base: Record<string, unknown>;
  states: Record<string, Record<string, unknown>>;
};

const state = (name: string) => ({ ...fixture.base, ...fixture.states[name] });

function open(props: object, dock = false): [Screen, SurfaceStore] {
  const nodes = {
    root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "overlay", ...(dock ? ["dock"] : []), "input", "footer"] },
    ...(dock ? { dock: { type: "dock" } } : {}),
    banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
    thread: { type: "thread" },
    overlay: { type: "overlay", children: ["extensions"] },
    extensions: { type: "element", el: "extensions", props },
    input: { type: "input", placeholder: "Type a message", mode: "prompt", commands: [] },
    footer: { type: "footer", mode: "default", children: [] },
  };
  const store = new SurfaceStore();
  store.apply({ type: "STATE_SNAPSHOT", snapshot: { ui: { root: "root", nodes } }, seq: 1 } as unknown as Frame);
  const s = new Screen(store, "graphite");
  s.sync();
  return [s, store];
}

function swap(s: Screen, store: SurfaceStore, props: object, seq: number): void {
  store.apply({ type: "STATE_DELTA", delta: [{ op: "replace", path: "/ui/nodes/extensions/props", value: props }], seq } as unknown as Frame);
  s.sync();
}

const ui = (action: string, value: unknown) => [{ t: "ui", node: "extensions", action, value }];

describe("the extensions list's keys", () => {
  it("Tab asks for the next filter by name, r retries, Enter asks for the row, p the processes, Esc closes", () => {
    const [s, store] = open(state("default"));
    expect(s.key({ code: "tab" })).toEqual(ui("filter", "installed"));
    expect(s.key({ code: "char", ch: "r" })).toEqual(ui("retry", null));
    expect(s.key({ code: "enter" })).toEqual(ui("choose", 0));
    expect(s.key({ code: "char", ch: "p" })).toEqual(ui("view", null));
    swap(s, store, state("processes"), 2);
    expect(s.key({ code: "tab" })).toEqual([]);
    expect(s.key({ code: "esc" })).toEqual(ui("close", null));
  });

  it("↑ from the first row is the search box: every printable key types, ←→ never switch the filter, Esc empties it then gives the list the keys", () => {
    const [s, store] = open(state("default"));
    expect(s.key({ code: "char", ch: "/" })).toEqual([]);
    expect(s.key({ code: "up" })).toEqual([]);
    let q = "";
    for (const ch of ["m", "c", "p", " ", "i", "j", "k"]) {
      q += ch;
      expect(s.key({ code: "char", ch })).toEqual(ui("search", q));
    }
    expect(s.key({ code: "left" })).toEqual([]);
    expect(s.key({ code: "right" })).toEqual([]);
    for (let i = 0; i < 4; i++) s.key({ code: "backspace" });
    expect(s.key({ code: "backspace" })).toEqual(ui("search", "mc"));
    swap(s, store, state("search"), 2);
    const screen = Screen.text(s.draw(80, 24));
    expect(screen).toContain("│ mcp");
    expect(screen).toContain("1 of 10");
    expect(s.key({ code: "esc" })).toEqual(ui("search", ""));
    expect(s.key({ code: "esc" })).toEqual([]);
    swap(s, store, state("default"), 3);
    expect(s.key({ code: "char", ch: "p" })).toEqual(ui("view", null));
  });

  it("← → send the previous and next filter by name, wrapping", () => {
    const [s, store] = open(state("default"));
    expect(s.key({ code: "right" })).toEqual(ui("filter", "installed"));
    expect(s.key({ code: "left" })).toEqual(ui("filter", "updates"));
    swap(s, store, state("filter updates"), 2);
    expect(s.key({ code: "right" })).toEqual(ui("filter", "all"));
    expect(s.key({ code: "left" })).toEqual(ui("filter", "installed"));
  });

  it("top to bottom: filters, search box, list; ↑ on the first row is the search box, ↑ again the filters (led by ❯), ↓ back down", () => {
    const [s] = open(state("default"));
    const onFilters = () =>
      (Screen.text(s.draw(80, 24))
        .split("\n")
        .find((l) => l.includes("All 10"))
        ?.trim() ?? "").startsWith("❯");
    expect(s.key({ code: "up" })).toEqual([]);
    expect(onFilters()).toBe(false);
    expect(s.key({ code: "char", ch: "g" })).toEqual(ui("search", "g"));
    expect(s.key({ code: "up" })).toEqual([]);
    expect(onFilters()).toBe(true);
    expect(s.key({ code: "char", ch: "g" })).toEqual([]);
    expect(s.key({ code: "down" })).toEqual([]);
    expect(s.key({ code: "char", ch: "i" })).toEqual(ui("search", "gi"));
    expect(s.key({ code: "down" })).toEqual([]);
    expect(s.key({ code: "down" })).toEqual([]);
    expect(s.key({ code: "up" })).toEqual([]);
    expect(s.key({ code: "up" })).toEqual([]);
    expect(s.key({ code: "up" })).toEqual([]);
    expect(onFilters()).toBe(true);
    expect(s.key({ code: "enter" })).toEqual([]);
    expect(s.key({ code: "enter" })).toEqual(ui("choose", 0));
  });

  it("Space marks the row (✓), i acts on the marks in order, else on the row", () => {
    const [s] = open(state("default"));
    expect(s.key({ code: "char", ch: " " })).toEqual([]);
    s.key({ code: "down" });
    s.key({ code: "down" });
    expect(s.key({ code: "char", ch: " " })).toEqual([]);
    expect(Screen.text(s.draw(80, 50))).toContain("✓ ↑ ci-watch");
    expect(s.key({ code: "char", ch: "i" })).toEqual(ui("act", { do: "install", ids: ["ci-watch", "anthropic"] }));
    expect(Screen.text(s.draw(80, 50))).not.toContain("✓ ↑ ci-watch");
    expect(s.key({ code: "char", ch: "x" })).toEqual(ui("act", { do: "remove", ids: ["anthropic"] }));
  });

  it("Esc drops the marks first, then asks to close", () => {
    const [s] = open(state("default"));
    s.key({ code: "char", ch: " " });
    expect(Screen.text(s.draw(80, 50))).toContain("✓ ↑ ci-watch");
    expect(s.key({ code: "esc" })).toEqual([]);
    expect(Screen.text(s.draw(80, 50))).not.toContain("✓ ↑ ci-watch");
    expect(s.key({ code: "esc" })).toEqual(ui("close", null));
  });
});

/** 80, 40 and 40 without colour, one text: the ratatui test's `three`. */
function three(props: object): string {
  let out = "";
  for (const [w, m] of [[80, false], [40, false], [40, true]] as const) {
    out += `── ${w}${m ? " mono" : ""} ──\n`;
    for (const i of render("extensions", props, w, m)) {
      if (i.k !== "line") continue;
      expect(len(i.line), `a row runs past ${w}: ${plain(i.line)}`).toBeLessThanOrEqual(w);
      out += `${plain(i.line).replace(/\s+$/, "")}\n`;
    }
  }
  return out.trimEnd();
}

/** A ratatui snapshot's body: everything after the insta header's closing `---`; the pending `.snap.new` when none was accepted. */
function snap(name: string): string {
  const file = join(clients, "ratatui", "tests", "snapshots", `extensions__${name}.snap`);
  const text = readFileSync(existsSync(file) ? file : `${file}.new`, "utf8").replace(/\r\n/g, "\n");
  const end = text.indexOf("\n---\n", 4);
  return text.slice(end + 5).trimEnd();
}

describe("every state of the list matches ratatui", () => {
  for (const name of Object.keys(fixture.states)) {
    it(name, () => {
      // The empty list names two folders with the system's separator: the snapshot holds the Windows one.
      const drawn = three(state(name));
      const same = process.platform === "win32" ? drawn : drawn.replaceAll("~/.orrery/extensions", "~\\.orrery\\extensions").replaceAll(".orrery/extensions", ".orrery\\extensions");
      expect(same).toBe(snap(`extensions-${name.replace(/ /g, "-")}`));
    });
  }
});

/** More rows than the screen has: the default rows twice, the cursor mid-list — ratatui's `overflow()`. */
function overflow(): Record<string, unknown> {
  const p = state("default");
  const rows = p["rows"] as unknown[];
  return { ...p, rows: [...rows, ...rows], cursor: 10 };
}

describe("a list taller than the screen", () => {
  it("windows its rows around the cursor as ratatui's overflow snapshot", () => {
    expect(three({ ...overflow(), height: 20 })).toBe(snap("extensions-overflow"));
  });

  it("in the overlay at 80x24: the totals and keys stay, ↓ moves the window", () => {
    // The host sends no cursor: the client's starts on the first row.
    const { cursor: _, ...props } = overflow();
    const [s] = open(props);
    const screen = Screen.text(s.draw(80, 24));
    expect(screen).toContain("10 listed · 6 installed");
    expect(screen).toContain("p processes");
    expect(screen).toMatch(/\d+ more below/);
    expect(screen).not.toMatch(/\d+ more above/);
    for (let i = 0; i < 12; i++) s.key({ code: "down" });
    const after = Screen.text(s.draw(80, 24));
    expect(after).toMatch(/\d+ more above/);
    expect(after).toContain("p processes");
  });
});

describe("a consent over the open list", () => {
  it("the host's question outside any run is seen, its keys answer it, then the list and the input are back", () => {
    const [s, store] = open(state("default"), true);
    s.key({ code: "down" });
    s.key({ code: "down" });
    expect(s.key({ code: "char", ch: "i" })).toEqual(ui("act", { do: "install", ids: ["anthropic"] }));
    store.apply({ type: "STATE_DELTA", seq: 2, delta: [
      { op: "replace", path: "/surfaces/ask-1", value: {
        id: "ask-1", status: "pending",
        kind: { t: "question", prompt: "Install 1 extension? It asks for:\n  anthropic 0.3.0: network", multi: false, free: false,
                choices: [{ value: "Install", label: "Install" }, { value: "Cancel", label: "Cancel" }] } } },
    ] } as unknown as Frame);
    s.sync();
    const screen = Screen.text(s.draw(80, 40));
    expect(screen).toContain("Install 1 extension?");
    expect(s.key({ code: "enter" })).toEqual([{ t: "intent", surface: "ask-1", value: { choice: "Install" } }]);
    store.apply({ type: "STATE_DELTA", seq: 3, delta: [{ op: "replace", path: "/surfaces/ask-1/status", value: "done" }] } as unknown as Frame);
    s.sync();
    expect(Screen.text(s.draw(80, 40))).toContain("All 10");
    expect(s.key({ code: "esc" })).toEqual(ui("close", null));
  });
});
