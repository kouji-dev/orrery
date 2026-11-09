/**
 * Plan 42 W4.1: the catalog `orrery/1`, rows 1–30, in Ink — held row for row
 * to the ratatui client. Every kind is drawn from its conformance fixture
 * (`catalog-<id>.jsonl`) and every state of its props fixture
 * (`design/props/<id>.json`) at 80, 40 and 40 without colour, and compared
 * with the ratatui snapshot of the same (`ratatui/tests/snapshots/
 * catalog__catalog-*.snap`, insta header stripped; the pending `.snap.new`
 * when none was accepted yet): the cross-client parity check. Rows 17–30
 * that widen a kind are drawn from ratatui's own catalog nodes
 * (`catalog-widened-*`). Then a placed component takes F6, moves locally, and sends only
 * committed actions; its data comes from `/data`.
 */

import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";
import { type Item, type Line, from, len, plain, render } from "@getorrery/cells";
import { bind, type Json } from "@getorrery/bind";

import * as catalog from "../src/catalog.js";
import { dataAt, foldData } from "../src/data.js";
import { Screen } from "../src/screen.js";

const here = dirname(fileURLToPath(import.meta.url));
const clients = join(here, "../..");
const read = (...p: string[]) => readFileSync(join(clients, ...p), "utf8");

/** The ids with a conformance fixture: rows 1–16 (`row` and `column` share row 5) and the new kinds of rows 17–30. */
const IDS = ["button", "list", "command", "collapsible", "row", "column", "box", "divider", "tabs", "heading", "text", "badge", "callout", "kv", "link", "code", "markdown", "stat", "files", "textfield"];
/** The kinds new to the TUI, with a props fixture each. */
const NEW = ["row", "column", "box", "divider", "tabs", "heading", "link", "badge", "callout", "kv", "code", "stat", "files", "textfield", "checkbox", "choicepicker"];

/** The structure a `catalog-<id>.jsonl` fixture declares. */
function structure(id: string): Json {
  const line = read("conformance", `catalog-${id}.jsonl`).split(/\r?\n/).find((l) => l.startsWith('{"ev"'))!;
  return JSON.parse(line).ev.snapshot.ui.components[`ci-watch.${id}`];
}

const bound = (s: Json) => bind(s, null, { nowMs: 0 }) as catalog.Node;

/** 80, 40 and 40 without colour, one text: the ratatui test's `three`. */
function three(node: catalog.Node, view: catalog.View, active: boolean): string {
  let out = "";
  for (const [w, m] of [[80, false], [40, false], [40, true]] as const) {
    out += `── ${w}${m ? " mono" : ""} ──\n`;
    for (const l of catalog.draw(node, structuredClone(view), active, w, m)) {
      expect(len(l), `a row runs past ${w}: ${plain(l)}`).toBeLessThanOrEqual(w);
      out += `${plain(l).replace(/\s+$/, "")}\n`;
    }
  }
  return out.trimEnd();
}

/** A ratatui snapshot's body: everything after the insta header's closing `---`; the pending `.snap.new` when none was accepted. */
function snap(name: string, suite = "catalog"): string {
  const file = join(clients, "ratatui", "tests", "snapshots", `${suite}__${name}.snap`);
  const text = readFileSync(existsSync(file) ? file : `${file}.new`, "utf8").replace(/\r\n/g, "\n");
  const end = text.indexOf("\n---\n", 4);
  return text.slice(end + 5).trimEnd();
}

/** One state of `conformance/design/plan49.json`: an element's props, or a tool call. */
interface Plan49 {
  name: string;
  el?: string;
  props?: unknown;
  tool?: string;
  args?: string;
  output?: string;
  dur?: string;
  expanded?: boolean;
  note?: { kind: string; text: string; short: string } | null;
}

/** Plan 49's states: the ratatui test's `three`, over `ratatui/tests/plan49.rs`. */
function plan49Rows(c: Plan49, w: number, m: boolean): Line[] {
  if (c.el !== undefined) return render(c.el, c.props, w, m).flatMap((i: Item) => (i.k === "line" ? [i.line] : []));
  const children = [
    { kind: { t: "text", value: c.args ?? "", style: "code" } },
    { kind: { t: "text", value: c.output ?? "" } },
  ] as Parameters<typeof from.toolCall>[2];
  return from.toolCall(c.tool ?? "", "done", children, { expanded: c.expanded === true, dur: c.dur ?? null }, w, m, c.note ?? undefined);
}

describe("plan 49's states match ratatui", () => {
  for (const c of JSON.parse(read("conformance", "design", "plan49.json")) as Plan49[]) {
    it(c.name, () => {
      let out = "";
      for (const [w, m] of [[80, false], [40, false], [40, true]] as const) {
        out += `── ${w}${m ? " mono" : ""} ──\n`;
        for (const l of plan49Rows(c, w, m)) {
          expect(len(l), `a row runs past ${w}: ${plain(l)}`).toBeLessThanOrEqual(w);
          out += `${plain(l).replace(/\s+$/, "")}\n`;
        }
      }
      expect(out.trimEnd()).toBe(snap(c.name, "plan49"));
    });
  }
});

describe("the catalog matches ratatui", () => {
  for (const id of IDS) {
    it(`${id}, from its conformance fixture`, () => {
      expect(three(bound(structure(id)), {}, false)).toBe(snap(`catalog-${id}`));
    });
  }

  for (const id of NEW) {
    const props = JSON.parse(read("conformance", "design", "props", `${id}.json`)) as {
      base: Record<string, unknown>;
      states: Record<string, Record<string, unknown>>;
    };
    for (const [state, over] of Object.entries(props.states)) {
      it(`${id} · ${state}`, () => {
        const p = { ...props.base, ...over } as { node: catalog.Node; view?: catalog.View; active?: boolean };
        expect(three(p.node, p.view ?? {}, p.active ?? false)).toBe(snap(`catalog-${id}-${state.replaceAll(" ", "-")}`));
      });
    }
  }

  it("focus, open and a list's cursor are the client's", () => {
    expect(three(bound(structure("list")), { focus: "root" }, true)).toBe(snap("catalog-list-focused"));
    expect(three(bound(structure("collapsible")), { focus: "root", open: { root: true } }, true)).toBe(snap("catalog-collapsible-open"));
    expect(three(bound(structure("button")), { focus: "rerun" }, true)).toBe(snap("catalog-button-focused"));
  });

  // Rows 17–30 that widen a kind the TUI already drew, in their states: ratatui's `every_widened_kind_draws_from_a_catalog_node`.
  const focus = (k: string, more: catalog.View = {}): catalog.View => ({ focus: k, ...more });
  const WIDENED: [string, unknown, catalog.View, boolean][] = [
    ["table", { type: "table", key: "runs", rowAction: "open-run",
      columns: ["job", { title: "time", align: "right", priority: 2 }, { title: "triggered by", priority: 1 }, { title: "status", priority: 3 }],
      rows: [["lint", "0:41", "maya pushed feat/retry-webhooks", "passed"],
             ["e2e", "7:02", "maya pushed feat/retry-webhooks", { text: "failed", style: "error" }]] }, focus("runs"), true],
    ["table-empty", { type: "table", columns: ["job", "status"], empty: "no runs on this branch yet" }, {}, false],
    ["table-keyed", { type: "table", key: "runs", rowAction: "open-run", columns: ["job", "status"],
      rows: [["lint", "passed"], { key: "run-1482", cells: ["e2e", { text: "failed", style: "error" }] }] }, focus("runs", { cursor: { runs: 1 } }), true],
    ["task-empty", { type: "task", items: [], empty: "no steps yet" }, {}, false],
    ["task-loading", { type: "task", items: [{ label: "build", status: "done" }], loading: true }, {}, false],
    ["table-loading", { type: "table", columns: ["job", "status"], rows: [["lint", "passed"]], loading: true }, {}, false],
    ["tree", { type: "tree", key: "t", action: "open", nodes: [
      { label: "src", id: "src", expanded: true, children: [{ label: "webhooks", id: "src/webhooks", children: [{ label: "retry.rs" }] }, { label: "main.rs", id: "src/main.rs" }] }] },
      focus("t", { cursor: { t: 2 } }), true],
    ["tree-empty", { type: "tree", nodes: [], empty: "no files match" }, {}, false],
    ["stream", { type: "stream", id: "deploy", lines: [
      { text: "uploading 14 artifacts", level: "info", ts: 1_761_900_000_000 },
      { text: "token expires in 2m", level: "warn", ts: 1_761_900_004_000 },
      { text: "upload: 403 from preview host", level: "error", ts: 1_761_900_009_000 },
      { text: "retry 1 of 3" }] }, {}, false],
    ["stream-loading", { type: "stream", id: "deploy", loading: true }, {}, false],
    ["inputs", { type: "column", children: [
      { type: "textfield", key: "title", path: "/f/title", label: "Title", placeholder: "what broke", error: "a title is needed", value: "" },
      { type: "checkbox", key: "draft", path: "/f/draft", label: "Draft", style: "toggle", value: true },
      { type: "choicepicker", key: "sev", path: "/f/sev", label: "Severity", style: "radio",
        options: [{ value: "low", label: "low" }, { value: "high", label: "high" }], value: ["high"] },
      { type: "choicepicker", key: "labels", path: "/f/labels", label: "Labels", multi: true,
        options: [{ value: "bug", label: "bug" }, { value: "ci", label: "ci" }], value: ["ci"] }] },
      focus("labels"), true],
    ["question", { type: "question", key: "q", prompt: "Push to origin?", choices: [{ value: "yes", label: "Yes, push" }, { value: "no", label: "No" }], default: "yes" }, focus("q"), true],
    ["progress", { type: "column", children: [{ type: "progress", label: "uploading", done: 3, total: 8 }, { type: "progress", label: "waiting for a runner" }] }, {}, false],
    ["task-pipeline", { type: "task", style: "pipeline", items: [
      { label: "build", status: "done" }, { label: "test", status: "running" }, { label: "deploy", status: "pending" }] }, {}, false],
    ["chart", { type: "chart", kind: "bars", title: "Failures by job", series: [{ label: "failures", values: [7, 4, 2] }], labels: ["e2e", "unit", "lint"] }, {}, false],
    ["chart-empty", { type: "chart", kind: "bars", series: [], empty: "no failures in 20 runs" }, {}, false],
    ["diff", { type: "diff", path: "src/webhooks/retry.rs", hunks: [{ old_start: 10, old_lines: 2, new_start: 10, new_lines: 2,
      lines: [{ kind: "context", text: "let delay = backoff(n);" }, { kind: "remove", text: "let now = Instant::now();" }, { kind: "add", text: "let now = clock.now();" }] }] }, {}, false],
    ["custom", { type: "custom", kind: "linear.issue", props: { id: "ENG-1482", state: "In progress" } }, {}, false],
    ["custom-fallback", { type: "custom", kind: "linear.issue", fallback: { type: "kv", items: [{ label: "ENG-1482", value: "retry webhooks" }] } }, {}, false],
  ];
  for (const [name, node, view, active] of WIDENED) {
    it(`widened · ${name}`, () => {
      expect(three(node as catalog.Node, view, active)).toBe(snap(`catalog-widened-${name}`));
    });
  }
});


const n = (v: unknown) => v as catalog.Node;

describe("keys inside a component", () => {
  it("move between controls and send only committed actions", () => {
    const root = n({
      type: "column",
      children: [
        { type: "list", key: "runs", style: "select", action: "open", items: [{ value: "a", label: "a" }, { value: "b", label: "b", disabled: true }, { value: "c", label: "c" }] },
        { type: "button", key: "rerun", label: "Rerun", action: "rerun" },
        { type: "button", label: "Off", action: "x", disabled: true },
      ],
    });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(v.focus).toBe("runs");
    expect(catalog.key(root, v, "down")).toEqual({ k: "moved" });
    expect(v.cursor?.["runs"], "the disabled item is skipped").toBe(2);
    expect(catalog.key(root, v, "enter")).toEqual({ k: "act", action: "open", value: "c" });
    expect(catalog.key(root, v, "tab")).toEqual({ k: "moved" });
    expect(v.focus).toBe("rerun");
    expect(catalog.key(root, v, "space")).toEqual({ k: "act", action: "rerun", value: null });
    expect(catalog.key(root, v, "tab"), "the disabled button is skipped").toEqual({ k: "moved" });
    expect(v.focus).toBe("runs");
  });

  it("keep tabs and collapsibles local", () => {
    const root = n({
      type: "column",
      children: [
        {
          type: "tabs",
          key: "t",
          tabs: [
            { key: "a", label: "A", children: [{ type: "text", value: "in a" }] },
            { key: "b", label: "B", children: [{ type: "collapsible", key: "c", title: "More", children: [{ type: "text", value: "inside" }] }] },
          ],
        },
      ],
    });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(catalog.key(root, v, "right")).toEqual({ k: "moved" });
    expect(v.tabs?.["t"]).toBe("b");
    expect(catalog.key(root, v, "down")).toEqual({ k: "moved" });
    expect(v.focus).toBe("c");
    expect(catalog.key(root, v, "enter")).toEqual({ k: "moved" });
    expect(catalog.plainRows(catalog.draw(root, v, true, 40, false)).some((r) => r.includes("inside"))).toBe(true);
  });

  it("a table row sends its key, else its index", () => {
    const root = n({ type: "table", key: "runs", rowAction: "open-run", columns: ["job"], rows: [["lint"], { key: "run-1482", cells: ["e2e"] }] });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(catalog.key(root, v, "enter")).toEqual({ k: "act", action: "open-run", value: 0 });
    expect(catalog.key(root, v, "down")).toEqual({ k: "moved" });
    expect(catalog.key(root, v, "enter")).toEqual({ k: "act", action: "open-run", value: "run-1482" });
  });

  it("a focused link opens through the host", () => {
    const root = n({ type: "link", key: "pr", label: "PR #1482", href: "https://github.com/acme/app/pull/1482" });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(catalog.key(root, v, "enter")).toEqual({ k: "act", action: "open", value: "https://github.com/acme/app/pull/1482" });
  });

  it("a longText field types, takes Enter as a newline, and Esc leaves typing first", () => {
    const root = n({ type: "textfield", key: "msg", path: "/msg", variant: "longText", value: "" });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(catalog.key(root, v, { ch: "a" })).toEqual({ k: "moved" });
    expect(catalog.typing(v)).toBe(true);
    catalog.key(root, v, "enter");
    catalog.key(root, v, { ch: "b" });
    catalog.key(root, v, "backspace");
    catalog.key(root, v, { ch: "c" });
    expect(catalog.key(root, v, "esc"), "Esc leaves typing").toEqual({ k: "moved" });
    expect(catalog.typing(v)).toBe(false);
    expect(catalog.key(root, v, "esc"), "then it is the host's").toEqual({ k: "pass" });
    expect(v.values?.["$/msg"]).toBe("a\nc");
    // Laid over the model, as a press reads it (decision 0122 §4).
    expect(catalog.overlay({ other: 1 }, v)).toEqual({ other: 1, msg: "a\nc" });
  });

  it("a checkbox and a picker toggle in place and write the model", () => {
    const root = n({ type: "column", children: [
      { type: "checkbox", key: "d", path: "/d", label: "Draft", value: false },
      { type: "choicepicker", key: "l", path: "/l", label: "Labels", multi: true, options: [{ value: "bug", label: "bug" }, { value: "ci", label: "ci" }], value: [] }] });
    const v: catalog.View = {};
    catalog.enter(root, v);
    catalog.key(root, v, "space");
    catalog.key(root, v, "tab");
    catalog.key(root, v, "right");
    catalog.key(root, v, "space");
    expect(catalog.overlay({}, v)).toEqual({ d: true, l: ["ci"] });
  });

  it("a question picks with the cursor, a multi one toggles with Space", () => {
    const one = n({ type: "question", key: "q", prompt: "Push?", choices: [{ value: "yes", label: "Yes" }, { value: "no", label: "No" }], default: "no" });
    const v: catalog.View = {};
    catalog.enter(one, v);
    expect(catalog.key(one, v, "enter")).toEqual({ k: "act", action: "answer", value: "no" });
    const multi = n({ type: "question", key: "q", prompt: "Which?", multi: true, choices: [{ value: "a", label: "A" }, { value: "b", label: "B" }] });
    const w: catalog.View = {};
    catalog.enter(multi, w);
    catalog.key(multi, w, "space");
    catalog.key(multi, w, "down");
    catalog.key(multi, w, "space");
    expect(catalog.key(multi, w, "enter")).toEqual({ k: "act", action: "answer", value: ["a", "b"] });
  });

  it("a tree opens and closes locally and sends the chosen node's id", () => {
    const root = n({ type: "tree", key: "t", action: "open", nodes: [{ label: "src", id: "src", children: [{ label: "main.rs", id: "src/main.rs" }] }] });
    const v: catalog.View = {};
    catalog.enter(root, v);
    expect(catalog.key(root, v, "right")).toEqual({ k: "moved" });
    catalog.key(root, v, "down");
    expect(catalog.key(root, v, "enter")).toEqual({ k: "act", action: "open", value: "src/main.rs" });
  });
});


describe("the data carrier", () => {
  it("folds `/data` from a snapshot and its deltas", () => {
    const store = {};
    foldData(store, { type: "STATE_SNAPSHOT", snapshot: { ui: {}, data: { "ci-watch": { run: { jobs: ["lint"] } } } } });
    foldData(store, { type: "STATE_DELTA", delta: [{ op: "add", path: "/data/ci-watch/run/jobs/-", value: "e2e" }, { op: "add", path: "/ui/x", value: 1 }] });
    expect(dataAt(store, "/data/ci-watch/run")).toEqual({ jobs: ["lint", "e2e"] });
    expect(dataAt(store, "/data/ci-watch/gone")).toBeNull();
    foldData(store, { type: "STATE_SNAPSHOT", snapshot: { ui: {} } });
    expect(dataAt(store, "/data/ci-watch/run"), "a snapshot without data empties it").toBeNull();
  });
});

/** ci-watch's panel placed in the right pane, its jobs from `/data`. */
function placedPanel(given?: unknown): Screen {
  const structure = given ?? {
    catalogId: "https://getorrery.dev/a2ui/catalog/v1.json",
    components: [
      { id: "root", component: "Card", title: "Pipeline #1482", children: ["jobs", "views", "buttons"] },
      { id: "jobs", component: "List", style: "select", action: { event: { name: "open" } },
        items: { path: "/jobs", template: { value: { "@path": "v" }, label: { "@path": "v" } } } },
      { id: "views", component: "Tabs", tabs: [{ key: "runs", title: "Runs", child: "runs_t" }, { key: "logs", title: "Logs", child: "logs_t" }] },
      { id: "runs_t", component: "Text", text: "runs" },
      { id: "logs_t", component: "Text", text: "logs" },
      { id: "buttons", component: "Row", children: ["rerun", "cancel"] },
      { id: "rerun", component: "Button", child: "rerun_l", variant: "primary", action: { event: { name: "rerun" } } },
      { id: "rerun_l", component: "Text", text: "Rerun" },
      { id: "cancel", component: "Button", child: "cancel_l", variant: "danger", disabled: true, action: { event: { name: "cancel" } } },
      { id: "cancel_l", component: "Text", text: "Cancel" },
    ],
  };
  const ui = {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "dock", "input", "footer"], right: ["ci"] },
      thread: { type: "thread" },
      dock: { type: "dock" },
      input: { type: "input", placeholder: "Say something", mode: "prompt" },
      footer: { type: "footer" },
      ci: { type: "component", component: "ci-watch.panel", data: "/data/ci-watch/run" },
    },
    placed: { ci: { id: "run", placement: "pane.right", owner: "ext:ci-watch", title: "CI" } },
    components: { "ci-watch.panel": structure },
  };
  const frame = { type: "STATE_SNAPSHOT", seq: 1, snapshot: { ui, data: { "ci-watch": { run: { jobs: [{ v: "lint" }, { v: "e2e" }] } } } } } as unknown as Frame;
  const store = new SurfaceStore();
  foldData(store, frame);
  store.apply(frame);
  const s = new Screen(store, "graphite", () => 10_000);
  s.draw(120, 30);
  return s;
}

describe("a placed component", () => {
  it("draws its bound data in the pane", () => {
    const out = Screen.text(placedPanel().draw(120, 30));
    expect(out).toContain("Pipeline #1482");
    expect(out).toContain("e2e");
  });

  it("takes keys only after F6 and sends only actions", () => {
    const s = placedPanel();
    const ui = (o: unknown[]) => o.filter((x) => (x as { t: string }).t === "ui");
    // Arriving never takes focus: Enter is the prompt's until F6.
    expect(ui(s.key({ code: "enter" }))).toEqual([]);
    expect(s.key({ code: "f6" })).toEqual([]);
    expect(s.key({ code: "down" }), "moving is local").toEqual([]);
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "ci", action: "open", value: { sourceComponentId: "jobs", context: { value: "e2e" } } }]);
    expect(s.key({ code: "tab" })).toEqual([]);
    expect(s.key({ code: "right" }), "the selected tab is never sent").toEqual([]);
    expect(s.key({ code: "tab" })).toEqual([]);
    expect(s.key({ code: "char", ch: " " })).toEqual([{ t: "ui", node: "ci", action: "rerun", value: { sourceComponentId: "rerun", context: {} } }]);
    // The disabled button is skipped: Tab wraps to the list, whose cursor stayed.
    expect(s.key({ code: "tab" })).toEqual([]);
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "ci", action: "open", value: { sourceComponentId: "jobs", context: { value: "e2e" } } }]);
  });

  it("shift+F6 from the prompt focuses the last pane, and Esc dismisses it", () => {
    const s = placedPanel();
    s.key({ code: "f6", shift: true });
    expect(s.paneFocus).toBe("right");
    s.key({ code: "f6", shift: true });
    expect(s.paneFocus).toBeNull();
    s.key({ code: "f6" });
    s.key({ code: "esc" });
    expect(Screen.text(s.draw(120, 30))).not.toContain("Pipeline #1482");
  });

  it("a placed text field types, a press reads it, and Esc leaves typing before it dismisses", () => {
    const s = placedPanel({ catalogId: "https://getorrery.dev/a2ui/catalog/v1.json", components: [
      { id: "root", component: "Card", title: "Commit", children: ["msg", "go"] },
      { id: "msg", component: "TextField", variant: "longText", value: { "@path": "/message" } },
      { id: "go", component: "Button", child: "go_l", action: { event: { name: "commit", context: { message: { "@path": "/message" } } } } },
      { id: "go_l", component: "Text", text: "Commit" }] });
    s.key({ code: "f6" });
    expect(s.key({ code: "char", ch: "x" }), "x types: it does not close the pane").toEqual([]);
    s.key({ code: "enter", shift: true });
    s.key({ code: "char", ch: "y" });
    expect(s.key({ code: "enter" }), "Enter leaves typing; nothing is sent").toEqual([]);
    s.key({ code: "tab" });
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "ci", action: "commit", value: { sourceComponentId: "go", context: { message: "x\ny" } } }]);
    s.key({ code: "tab" });
    s.key({ code: "enter" });
    s.key({ code: "char", ch: "z" });
    expect(s.key({ code: "esc" }), "Esc leaves typing").toEqual([]);
    expect(Screen.text(s.draw(120, 30))).toContain("Commit");
    s.key({ code: "esc" });
    expect(Screen.text(s.draw(120, 30)), "the next Esc dismisses").not.toContain("Commit");
  });
});
