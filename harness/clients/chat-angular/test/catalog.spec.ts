/**
 * The catalog on the web shell (plan 42 W4.2, rows 1–30; boards ADE-16 and
 * Phone-03): each `catalog-*.jsonl` fixture played through the chat, its
 * `component` node bound by `@getorrery/bind` (awaited in `setup.ts`) and drawn
 * with kouji-ui inline in the thread; then the `/data` carrier, the states,
 * a pane, the band and Esc.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import type { Frame } from "@getorrery/client";
import type { Placed, UiDoc } from "@getorrery/protocol";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { type ChatVariant, FixtureConnection, OrreryChatComponent, dataAt, foldData } from "../src/public-api";
import { changeArrow, clipRows, rowFit, tableColumnsFor } from "../src/lib/catalog.component";
import { a2, pressed } from "./a2ui";
import { frames, settle, stubChart } from "./fixtures";
import { Script } from "./script";

// jsdom has no canvas for ECharts: every chart in this file is the stub,
// including after a mid-test reset (a reset drops the override).
beforeEach(stubChart);
function reset(): void {
  TestBed.resetTestingModule();
  stubChart();
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.body.innerHTML = "";
});

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" [variant]="variant()" />`,
})
class ChatHost {
  readonly connection = signal<FixtureConnection | null>(null);
  readonly variant = signal<ChatVariant | null>("session");
}

async function mount(fs: Frame[], variant: ChatVariant = "session") {
  const conn = new FixtureConnection(fs);
  const f = TestBed.createComponent(ChatHost);
  f.componentInstance.connection.set(conn);
  f.componentInstance.variant.set(variant);
  document.body.appendChild(f.nativeElement as HTMLElement);
  f.detectChanges();
  await settle();
  f.detectChanges();
  const el = f.nativeElement as HTMLElement;
  return { f, el, conn, comp: () => el.querySelector<HTMLElement>("orrery-component")! };
}

/** A catalog fixture, played through the chat: its one inline component. */
const fixture = (name: string) => mount(frames(`catalog-${name}`));

const texts = (root: Element, sel: string) => [...root.querySelectorAll(sel)].map((e) => e.textContent!.replace(/\s+/g, " ").trim());

describe("the catalog, one fixture per component, inline in the thread", () => {
  it("1 button: KjButton; primary, danger with `!`, disabled; a press sends ui.intent {node, action}", async () => {
    const { f, comp, conn } = await fixture("button");
    const c = comp();
    expect(c.getAttribute("data-state")).toBe("node");
    expect(c.querySelector(".own")?.textContent).toContain("ci-watch");
    const buttons = [...c.querySelectorAll("kj-button")];
    expect(buttons.map((b) => b.textContent!.replace(/\s+/g, " ").trim())).toEqual(["Rerun failed", "Open run", "! Cancel run", "Deploy"]);
    expect(buttons[3]!.querySelector("button")?.disabled || buttons[3]!.querySelector("[aria-disabled=true]") !== null).toBe(true);
    buttons[0]!.querySelector("button")!.click();
    f.detectChanges();
    expect(conn.sent).toContainEqual({ t: "ui", node: "ci", action: "rerun", value: pressed("rerun") });
  });

  it("2 list: KjList; select style sends its action with the item's value; a disabled item is inert", async () => {
    const { f, comp, conn } = await fixture("list");
    const c = comp();
    expect(c.querySelector("kj-list")).not.toBeNull();
    const opts = [...c.querySelectorAll<HTMLButtonElement>("kj-list-item button")];
    expect(opts.map((o) => o.querySelector(".lab")!.textContent)).toEqual(["webhooks.retry", "checkout.e2e", "auth.refresh", "search.index"]);
    expect(opts[0]!.querySelector("small")?.textContent).toBe("7 of 20 runs");
    expect(opts[3]!.disabled).toBe(true);
    opts[1]!.click();
    f.detectChanges();
    expect(conn.sent).toContainEqual({ t: "ui", node: "ci", action: "open-test", value: pressed("root", { value: "checkout.e2e" }) });
    expect(opts[1]!.getAttribute("aria-current")).toBe("true");
  });

  it("3 command: the shell draws the line, the output and an exit badge (KjBadge)", async () => {
    const { comp } = await fixture("command");
    const cmd = comp().querySelector(".cmd")!;
    expect(cmd.getAttribute("data-state")).toBe("error");
    expect(cmd.querySelector(".line")?.textContent).toBe("pnpm deploy:preview");
    expect(cmd.querySelector("kj-badge")?.textContent?.trim()).toBe("exit 1");
    expect(cmd.querySelector("pre.out")?.textContent).toBe("building preview… done\n✗ upload: 403 from preview host\ntoken expired at 14:02");
  });

  it("4 collapsible: KjAccordion, closed as declared; open is local and sends nothing", async () => {
    const { f, comp, conn } = await fixture("collapsible");
    const c = comp();
    expect(c.querySelector("kj-accordion")).not.toBeNull();
    expect(c.textContent).toContain("Failed job · preview-deploy");
    const trigger = c.querySelector<HTMLButtonElement>("kj-accordion-item button")!;
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    trigger.click();
    f.detectChanges();
    await settle();
    f.detectChanges();
    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    expect(c.textContent).toContain("✗ upload: 403 from preview host");
    expect(conn.sent.filter((s) => s.t === "ui")).toEqual([]);
  });

  it("5 row, column: flex with weight, gap and wrap", async () => {
    const { comp } = await fixture("row");
    const rows = [...comp().querySelectorAll<HTMLElement>(".row")];
    expect(rows).toHaveLength(2);
    const [a, b] = [...rows[0]!.children] as HTMLElement[];
    expect(a!.style.flexGrow).toBe("2");
    expect(b!.style.flexGrow).toBe("1");
    expect(rows[1]!.hasAttribute("data-wrap")).toBe(true);
    expect(rows[1]!.querySelectorAll("kj-badge")).toHaveLength(6);
    const col = await fixture("column");
    const c = col.comp().querySelector<HTMLElement>(".col")!;
    expect(c.style.gap).toBe("4px");
    expect(c.children).toHaveLength(3);
  });

  it("6 box: KjCard with its title, a nested box inside", async () => {
    const { comp } = await fixture("box");
    const cards = comp().querySelectorAll("kj-card");
    expect(cards).toHaveLength(2);
    expect(texts(comp(), "kj-card-title")).toEqual(["Pipeline #1482", "Jobs"]);
  });

  it("7 divider: KjDivider, with and without a label", async () => {
    const { comp } = await fixture("divider");
    const ds = [...comp().querySelectorAll("kj-divider")];
    expect(ds).toHaveLength(2);
    expect(ds[0]!.textContent?.trim()).toBe("Jobs");
    expect(ds[1]!.textContent?.trim()).toBe("");
  });

  it("8 tabs: KjTabs, the structure's tab first; switching is local", async () => {
    const { f, comp, conn } = await fixture("tabs");
    const c = comp();
    const tabs = [...c.querySelectorAll<HTMLElement>("kj-tab [role=tab], [role=tab]")];
    expect(tabs.map((t) => t.textContent!.trim())).toEqual(["Runs", "Flaky (4)", "Logs", "Artifacts", "Settings", "History"]);
    expect(tabs[4]!.getAttribute("aria-selected")).toBe("true");
    tabs[0]!.click();
    f.detectChanges();
    await settle();
    f.detectChanges();
    expect(tabs[0]!.getAttribute("aria-selected")).toBe("true");
    expect(conn.sent.filter((s) => s.t === "ui")).toEqual([]);
  });

  it("9 heading: levels 1-3 as headings, read without colour", async () => {
    const { comp } = await fixture("heading");
    const hs = [...comp().querySelectorAll("[role=heading]")];
    expect(hs.map((h) => [h.getAttribute("aria-level"), h.textContent])).toEqual([
      ["1", "Pipeline #1482"],
      ["2", "Failed jobs"],
      ["3", "preview-deploy"],
    ]);
  });

  it("10 text: spans; kbd is KjKbd, a file reference KjLink", async () => {
    const { comp } = await fixture("text");
    const p = comp().querySelector("p.text")!;
    expect(p.querySelector("b")?.textContent).toBe("e2e");
    expect(p.querySelector("kj-kbd")?.textContent?.trim()).toBe("Enter");
    expect(p.querySelector("kj-link.file")?.textContent?.trim()).toBe("test/webhooks/retry.test.ts");
    expect(p.querySelector("code")?.textContent).toBe("pnpm test");
    expect(p.textContent!.replace(/\s+/g, " ")).toContain("is running 4:05 · press");
  });

  it("11 badge: KjBadge per tone, the glyph carries it", async () => {
    const { comp } = await fixture("badge");
    expect(texts(comp(), "kj-badge")).toEqual(["✓ passed", "✗ failing", "! flaky", "● running", "– skipped"]);
  });

  it("12 callout: KjAlert, error with a title, warning without", async () => {
    const { comp } = await fixture("callout");
    const [err, warn] = [...comp().querySelectorAll("kj-alert")];
    expect(err!.getAttribute("kjVariant") ?? err!.querySelector("[data-variant]")?.getAttribute("data-variant")).toBe("error");
    expect(err!.querySelector("kj-alert-icon")?.textContent).toBe("✗");
    expect(err!.querySelector("kj-alert-title")?.textContent).toBe("preview-deploy failed");
    expect(warn!.querySelector("kj-alert-title")).toBeNull();
    expect(warn!.querySelector("kj-alert-description")?.textContent).toBe("4 tests flaked in the last 20 runs.");
  });

  it("13 kv: a dl grid the shell draws; it stacks when narrow (container query)", async () => {
    const { comp } = await fixture("kv");
    const dl = comp().querySelector("dl.kv")!;
    expect(texts(dl, "dt")).toEqual(["branch", "started", "trigger"]);
    expect(texts(dl, "dd")[0]).toBe("feat/retry-webhooks-against-the-test-clock");
  });

  it("14 link: KjLink with its real target shown; opening goes through the host", async () => {
    const { f, comp, conn } = await fixture("link");
    const href = "https://ci.example.com/acme/app/runs/1482";
    const c = comp();
    expect(c.querySelector("kj-link")?.textContent).toContain("run #1482");
    expect(c.querySelector(".target")?.textContent).toBe(href);
    const a = c.querySelector<HTMLAnchorElement>("kj-link a")!;
    expect(a.getAttribute("href")).toBe(href);
    const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
    a.dispatchEvent(ev);
    f.detectChanges();
    expect(ev.defaultPrevented).toBe(true);
    expect(conn.sent).toContainEqual({ t: "ui", node: "ci", action: "open", value: href });
  });

  it("15 code: line numbers from `start`, the highlighted line marked, a language chip", async () => {
    const { comp } = await fixture("code");
    const code = comp().querySelector("figure.code")!;
    expect(code.querySelector(".lang")?.textContent).toBe("ts");
    const lines = [...code.querySelectorAll(".cl")];
    expect(lines.map((l) => l.querySelector(".ln")?.textContent)).toEqual(["41", "42", "43", "44"]);
    expect(lines.map((l) => l.hasAttribute("data-hl"))).toEqual([false, true, false, false]);
    expect(lines[1]!.querySelector(".src")?.textContent).toBe("  vi.useFakeTimers();");
  });

  it("16 markdown: the chat's own renderer", async () => {
    const { comp } = await fixture("markdown");
    const md = comp().querySelector("orrery-markdown")!;
    expect(md).not.toBeNull();
    expect(md.textContent).toContain("Flaky tests");
    expect(md.querySelector("strong")?.textContent).toBe("webhooks.retry");
  });
});

describe("the /data carrier", () => {
  it("folds a snapshot, then a delta under /data, copy on write", () => {
    const fs = frames("catalog-component-data");
    let root = foldData({}, fs[0]);
    expect(dataAt(root, "/data/ci-watch/runs")).toEqual({ runs: [{ name: "build", status: "running" }] });
    const before = root;
    root = foldData(root, fs[1]);
    expect(dataAt(root, "/data/ci-watch/runs")).toEqual({ runs: [{ name: "build", status: "ok" }, { name: "test", status: "failed" }] });
    expect(dataAt(before, "/data/ci-watch/runs/runs/0/status")).toBe("running");
    expect(foldData(root, { type: "STATE_DELTA", delta: [{ op: "replace", path: "/ui/x", value: 1 }] })).toBe(root);
  });

  it("the component redraws from the delta", async () => {
    const fs = frames("catalog-component-data");
    const { f, el, conn } = await mount(fs.slice(0, 1));
    const lines = () => texts(el.querySelector("orrery-component")!, "p.text");
    expect(lines()).toEqual(["build: running"]);
    conn.push(fs[1]!);
    await settle();
    f.detectChanges();
    expect(lines()).toEqual(["build: ok", "test: failed"]);
  });
});

// ---- states, a pane, the band ----

const STRUCT = { type: "box", title: "Pipeline", children: [{ type: "list", key: "jobs", items: { $data: "/jobs" }, empty: "No runs yet", loading: { $data: "/loading" } }] };

function doc(extra: { left?: string[]; band?: string[]; thread?: string[]; components?: Record<string, unknown>; nodes?: Record<string, unknown>; placed?: Record<string, Placed> }): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "dock", "input"], left: extra.left ?? [], right: [] },
      thread: { type: "thread", children: extra.thread ?? [] },
      dock: { type: "dock", band: extra.band ?? [] },
      input: { type: "input", placeholder: "Type", mode: "prompt", commands: [] },
      ...extra.nodes,
    },
    components: extra.components ?? {},
    placed: extra.placed ?? {},
  } as unknown as UiDoc;
}
const snap = (ui: UiDoc, data: unknown = {}): Frame[] => [{ seq: 1, type: "STATE_SNAPSHOT", snapshot: { ui, data } } as unknown as Frame];
const comp = (name: string, data: string) => ({ type: "component", component: name, data });

describe("states (H2-Feedback-39, ADE-16 §07)", () => {
  it("loading: the structure not here yet draws the owner's spinner", async () => {
    const { comp: c } = await mount(snap(doc({ thread: ["n"], nodes: { n: comp("ci-watch.panel", "/data/ci-watch/panel") } })));
    expect(c().getAttribute("data-state")).toBe("loading");
    expect(c().getAttribute("aria-busy")).toBe("true");
    expect(c().textContent).toContain("ci-watch · loading");
  });

  it("empty: a list with no items says its `empty`; loading data says loading", async () => {
    const ui = doc({ thread: ["n"], nodes: { n: comp("ci-watch.panel", "/data/ci-watch/panel") }, components: { "ci-watch.panel": a2(STRUCT) } });
    const empty = await mount(snap(ui, { "ci-watch": { panel: { jobs: [], loading: false } } }));
    expect(empty.comp().querySelector(".empty")?.textContent).toBe("No runs yet");
    reset();
    const loading = await mount(snap(ui, { "ci-watch": { panel: { jobs: [], loading: true } } }));
    expect(loading.comp().querySelector(".loading")?.textContent).toContain("loading");
  });

  it("refused: a structure the catalog refuses names the path and the fix", async () => {
    const ui = doc({ thread: ["n"], nodes: { n: comp("ci-watch.panel", "/data/ci-watch/panel") }, components: { "ci-watch.panel": a2({ type: "box", children: [{ type: "hologram" }] }) } });
    const { comp: c } = await mount(snap(ui));
    expect(c().getAttribute("data-state")).toBe("refused");
    expect(c().querySelector(".err")?.textContent).toContain("ci-watch's panel was refused");
    expect(c().querySelector(".err")?.textContent).toContain("/ext restart ci-watch");
  });
});

describe("placed: a pane, the band, Esc", () => {
  const id = "placed:ext:ci-watch:panel";
  const ui = (where: "pane.left" | "band") =>
    doc({
      ...(where === "band" ? { band: [id] } : { left: [id] }),
      nodes: { [id]: comp("ci-watch.panel", "/data/ci-watch/panel") },
      components: { "ci-watch.panel": a2({ type: "column", children: [{ type: "text", value: "✗ CI · 2/4 · preview-deploy failed" }, { type: "button", label: "Rerun", action: "rerun" }] }) },
      placed: { [id]: { id: "panel", owner: "ext:ci-watch", placement: where, title: "CI" } as Placed },
    });

  it("a pane draws the component; a button's action names the placed node", async () => {
    const { f, el, conn } = await mount(snap(ui("pane.left")));
    const pane = el.querySelector("aside.pane.left orrery-placed")!;
    expect(pane.querySelector(".own")?.textContent).toBe("ci-watch");
    pane.querySelector<HTMLElement>("orrery-component kj-button button")!.click();
    f.detectChanges();
    expect(conn.sent).toContainEqual({ t: "ui", node: id, action: "rerun", value: pressed("n2") });
  });

  it("a band row draws the component's first 3 rows, then +N more (not its text form's first line)", async () => {
    const { el } = await mount(snap(ui("band")));
    const row = el.querySelector("section.band orrery-placed[data-row] orrery-component")!;
    expect(row.querySelector("p.text")?.textContent).toContain("✗ CI · 2/4 · preview-deploy failed");
    expect(row.querySelector("kj-button")).not.toBeNull();
    expect(row.querySelector(".more")).toBeNull();
    const five = doc({
      band: [id],
      nodes: { [id]: comp("ci-watch.panel", "/data/ci-watch/panel") },
      components: { "ci-watch.panel": a2({ type: "box", title: "CI", children: [{ type: "list", items: ["a", "b", "c", "d", "e"].map((v) => ({ value: v, label: v })) }] }) },
      placed: { [id]: { id: "panel", owner: "ext:ci-watch", placement: "band", title: "CI" } as Placed },
    });
    reset();
    const m = await mount(snap(five));
    const r = m.el.querySelector("section.band orrery-placed[data-row] orrery-component")!;
    expect(texts(r, "kj-list-item .lab")).toEqual(["a", "b", "c"]);
    expect(r.querySelector(".more")?.textContent).toBe("+2 more");
  });

  it("Esc on a focused pane dismisses it for this session; nothing is sent, the turn is not stopped", async () => {
    const { f, el, conn } = await mount(snap(ui("pane.left")));
    const btn = el.querySelector<HTMLElement>("aside.pane orrery-component kj-button button")!;
    btn.focus();
    btn.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    f.detectChanges();
    expect(el.querySelector("aside.pane")).toBeNull();
    expect(conn.sent).toEqual([]);
  });

  it("the phone: touch targets (kjSize lg) on the component's controls", async () => {
    const ui2 = doc({ thread: ["n"], nodes: { n: comp("ci-watch.button", "/data/ci-watch/button") }, components: { "ci-watch.button": a2({ type: "button", label: "Rerun", action: "rerun" }) } });
    const { comp: c } = await mount(snap(ui2), "phone");
    expect(c().querySelector('kj-button[data-size="lg"], kj-button [data-size="lg"]')).not.toBeNull();
  });
});

// ---- rows 17–30 ----

/** One structure drawn inline in the thread as `ci-watch.x`. */
const one = (structure: unknown, data: unknown = {}) =>
  mount(snap(doc({ thread: ["n"], nodes: { n: comp("ci-watch.x", "/data/ci-watch/x") }, components: { "ci-watch.x": a2(structure) } }), { "ci-watch": { x: data } }));
const click = (e: Element | null | undefined) => (e as HTMLElement).click();
const ui = (conn: FixtureConnection) => conn.sent.filter((s) => s.t === "ui");

describe("the catalog, rows 17–30", () => {
  it("17 table: KjTable; align, a row with a key sends it, else its index; empty and loading", async () => {
    const t = {
      type: "table",
      rowAction: "open-job",
      columns: ["job", { title: "time", align: "right", priority: 1 }],
      rows: [{ key: "lint", cells: ["lint", "0:41"] }, ["e2e", { text: "4:05", style: "warning" }]],
    };
    const { f, comp: c, conn } = await one(t);
    expect(c().querySelector("kj-table")).not.toBeNull();
    const cells = [...c().querySelectorAll<HTMLElement>(".cell")];
    expect(cells.map((x) => x.textContent!.trim())).toEqual(["lint", "0:41", "e2e", "4:05"]);
    expect(cells[1]!.getAttribute("data-align")).toBe("right");
    expect(cells[3]!.getAttribute("data-style")).toBe("warning");
    click(cells[0]!.closest("tr"));
    click(cells[2]!.closest("tr"));
    f.detectChanges();
    expect(ui(conn)).toEqual([
      { t: "ui", node: "n", action: "open-job", value: pressed("root", { value: "lint" }) },
      { t: "ui", node: "n", action: "open-job", value: pressed("root", { value: 1 }) },
    ]);
    reset();
    const empty = await one({ ...t, rows: [], empty: "No jobs" });
    expect(empty.comp().textContent).toContain("No jobs");
    reset();
    const loading = await one({ ...t, rows: [], loading: true });
    expect(loading.comp().textContent).toContain("loading");
  });

  it("17 table: narrow drops the lowest priority first, then the rightmost; never the first", () => {
    const cols = ["job", { title: "duration", priority: 2 }, { title: "by", priority: 1 }, { title: "status", priority: 3 }];
    expect(tableColumnsFor(cols, null)).toEqual([0, 1, 2, 3]);
    expect(tableColumnsFor(cols, 400)).toEqual([0, 1, 2, 3]);
    expect(tableColumnsFor(cols, 300)).toEqual([0, 1, 3]);
    expect(tableColumnsFor(cols, 200)).toEqual([0, 3]);
    expect(tableColumnsFor(cols, 50)).toEqual([0]);
    expect(tableColumnsFor(["a", "b", "c"], 200)).toEqual([0, 1]);
  });

  it("18 tree: KjTree; each branch opens on its own `expanded`, locally; a chosen node sends its id, else its label", async () => {
    const { f, comp: c, conn } = await one({
      type: "tree",
      action: "reveal",
      nodes: [
        { label: "src", id: "src", expanded: true, children: [{ label: "main.rs" }] },
        { label: "docs", children: [{ label: "a.md" }] },
      ],
    });
    expect(c().querySelector("kj-tree [role=tree]")).not.toBeNull();
    const rows = () => [...c().querySelectorAll<HTMLElement>(".kj-tree-label")].map((r) => r.textContent!.trim());
    const item = (label: string) => [...c().querySelectorAll<HTMLElement>("[role=treeitem]")].find((e) => e.querySelector(".kj-tree-label")!.textContent!.trim() === label)!;
    expect(rows()).toEqual(["src", "main.rs", "docs"]);
    click(item("main.rs").querySelector(".kj-tree-row"));
    f.detectChanges();
    click(item("src").querySelector(".kj-tree-row"));
    f.detectChanges();
    expect(item("src").getAttribute("aria-expanded")).toBe("false");
    expect(rows()).toEqual(["src", "docs"]);
    expect(ui(conn).map((s) => (s as { value: { context: { value: unknown } } }).value.context.value)).toEqual(["main.rs", "src"]);
  });

  it("19 stream: each line's level (glyph and word) and its local time", async () => {
    const ts = new Date(2026, 9, 31, 14, 2, 7).getTime();
    const { comp: c } = await one({ type: "stream", id: "deploy", lines: [{ text: "upload: 403", level: "error", ts }, { text: "retrying" }] });
    const ls = [...c().querySelectorAll(".sl")];
    expect(ls[0]!.getAttribute("data-level")).toBe("error");
    expect(ls[0]!.querySelector(".ts")?.textContent).toBe("14:02:07");
    expect(ls[0]!.querySelector(".lv")?.textContent?.replace(/\s+/g, " ").trim()).toBe("✗ error");
    expect(ls[1]!.querySelector(".ts")).toBeNull();
  });

  it("20 stat: KjStat; label, value, the change with its arrow; empty and loading", async () => {
    const { comp: c } = await fixture("stat");
    expect(c().querySelector("kj-stat .kj-stat__label")?.textContent).toBe("p95 latency");
    expect(c().querySelector(".kj-stat__value")?.textContent?.trim()).toBe("1,240 ms");
    expect(c().querySelector(".kj-stat__change")?.textContent?.replace(/\s+/g, "")).toBe("▲+12%");
    expect([changeArrow("+3"), changeArrow("-3"), changeArrow("−3"), changeArrow("0")]).toEqual(["▲", "▼", "▼", ""]);
    reset();
    const e = await one({ type: "stat", label: "p95", value: "", empty: "no data" });
    expect(e.comp().querySelector(".kj-stat__empty")?.textContent).toBe("no data");
    reset();
    const l = await one({ type: "stat", label: "p95", value: "", loading: true });
    expect(l.comp().querySelector(".kj-stat")?.getAttribute("aria-busy")).toBe("true");
    expect(l.comp().querySelector("kj-skeleton")).not.toBeNull();
  });

  it("21 files: status letter, +/−; choosing one sends its path", async () => {
    const { f, comp: c, conn } = await fixture("files");
    const rows = [...c().querySelectorAll<HTMLButtonElement>("button.frow")];
    expect(rows.map((r) => r.querySelector("kj-badge")!.textContent!.trim())).toEqual(["M", "A", "D"]);
    expect(rows[0]!.querySelector(".nums")?.textContent?.replace(/\s+/g, " ").trim()).toBe("+12 −3");
    rows[1]!.click();
    f.detectChanges();
    expect(conn.sent).toContainEqual({ t: "ui", node: "ci", action: "show-diff", value: pressed("root", { value: "src/webhooks/clock.rs" }) });
  });

  it("22 inputs: TextField, CheckBox and ChoicePicker write the data model; a press reads it (decision 0122 §4)", async () => {
    const at = (path: string) => ({ "@path": path });
    const { f, comp: c, conn } = await mount(snap(doc({
      thread: ["n"],
      nodes: { n: comp("ci-watch.x", "/data/ci-watch/x") },
      components: { "ci-watch.x": { catalogId: "https://getorrery.dev/a2ui/catalog/v1.json", components: [
        { id: "root", component: "Column", children: ["env", "canary", "note", "go"] },
        { id: "env", component: "ChoicePicker", label: "Env", style: "radio", value: at("/env"),
          options: [{ value: "stg", label: "staging" }, { value: "prod", label: "prod" }] },
        { id: "canary", component: "CheckBox", label: "Canary", style: "toggle", value: at("/canary") },
        { id: "note", component: "TextField", label: "Note", placeholder: "why", value: at("/note"), validationRegexp: "[a-z]+" },
        { id: "go", component: "Button", child: "go_l",
          action: { event: { name: "deploy", context: { env: at("/env"), canary: at("/canary"), note: at("/note") } } } },
        { id: "go_l", component: "Text", text: "Deploy" },
      ] } },
    }), { "ci-watch": { x: { env: ["stg"], canary: false, note: "" } } }));
    expect(c().querySelector("kj-radio-group")).not.toBeNull();
    expect(c().querySelector("kj-toggle")).not.toBeNull();
    const note = c().querySelector<HTMLInputElement>("[data-field='/note'] input")!;
    expect(note.placeholder).toBe("why");
    note.value = "HOT";
    note.dispatchEvent(new Event("input", { bubbles: true }));
    f.detectChanges();
    expect(c().querySelector("[data-field='/note'] kj-field-error")?.textContent).toContain("[a-z]+");
    note.value = "hotfix";
    note.dispatchEvent(new Event("input", { bubbles: true }));
    f.detectChanges();
    expect(ui(conn)).toEqual([]);
    click(c().querySelector("kj-button button"));
    f.detectChanges();
    expect(ui(conn)).toEqual([{ t: "ui", node: "n", action: "deploy", value: pressed("go", { env: ["stg"], canary: false, note: "hotfix" }) }]);
  });

  it("23 textfield longText: KjTextarea; typing sends nothing, it stays in the client", async () => {
    const { f, comp: c, conn } = await fixture("textfield");
    expect(c().querySelector("kj-field-label")?.textContent).toBe("Commit message");
    const ta = c().querySelector<HTMLTextAreaElement>("kj-textarea textarea")!;
    expect(ta.placeholder).toBe("What changed, and why");
    ta.value = "fix: retry\n\nwith the test clock";
    ta.dispatchEvent(new Event("input", { bubbles: true }));
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    f.detectChanges();
    expect(ui(conn)).toEqual([]);
  });

  it("24 question: pick one from a KjButtonGroup; multi sends the picks in order", async () => {
    const q = { type: "question", prompt: "Rerun which?", choices: [{ value: "e2e", label: "e2e" }, { value: "all", label: "all" }], default: "e2e" };
    const { f, comp: c, conn } = await one(q);
    expect(c().querySelector("kj-button-group")).not.toBeNull();
    click(c().querySelectorAll("kj-button-group kj-button button")[1]);
    f.detectChanges();
    expect(ui(conn)).toEqual([{ t: "ui", node: "n", action: "answer", value: "all" }]);
    reset();
    const m = await one({ ...q, multi: true });
    const boxes = [...m.comp().querySelectorAll<HTMLElement>("kj-checkbox")];
    for (const b of boxes.reverse()) click(b.querySelector(".kj-checkbox-box"));
    m.f.detectChanges();
    click(m.comp().querySelector("kj-button button"));
    m.f.detectChanges();
    expect(ui(m.conn)).toEqual([{ t: "ui", node: "n", action: "answer", value: ["e2e", "all"] }]);
  });

  it("25 progress: KjProgressBar with a total, KjSpinner without", async () => {
    const { comp: c } = await one({ type: "progress", label: "uploading", done: 3, total: 8 });
    expect(c().querySelector("kj-progress-bar")).not.toBeNull();
    expect(c().querySelector(".count")?.textContent).toBe("3/8");
    reset();
    const s = await one({ type: "progress", label: "waiting" });
    expect(s.comp().querySelector("kj-spinner")).not.toBeNull();
    expect(s.comp().querySelector("kj-progress-bar")).toBeNull();
  });

  it("26 task: a KjList, or a vertical KjStepper as a pipeline; empty", async () => {
    const items = [{ label: "build", status: "done" }, { label: "test", status: "running" }, { label: "deploy", status: "pending" }];
    const { comp: c } = await one({ type: "task", items });
    expect(texts(c(), "kj-list-item .g")).toEqual(["✓", "●", "○"]);
    reset();
    const p = await one({ type: "task", style: "pipeline", items });
    expect(p.comp().querySelectorAll("kj-stepper kj-step")).toHaveLength(3);
    reset();
    const e = await one({ type: "task", items: [], empty: "no steps" });
    expect(e.comp().querySelector(".empty")?.textContent).toBe("no steps");
  });

  it("27 chart: KjChart through the surface; no values is its empty", async () => {
    const { comp: c } = await one({ type: "chart", kind: "columns", title: "Runs", labels: ["mon", "tue"], series: [{ label: "runs", values: [3, 5] }] });
    expect(c().querySelector("orrery-surface kj-chart")).not.toBeNull();
    reset();
    const e = await one({ type: "chart", kind: "line", series: [{ label: "runs", values: [] }], empty: "no runs yet" });
    expect(e.comp().querySelector(".empty")?.textContent).toBe("no runs yet");
  });

  it("28 image, raster: drawn as their surfaces", async () => {
    const { comp: c } = await one({ type: "image", mime: "image/png", data: "iVBORw0KGgo=", alt: "a dot" });
    expect(c().querySelector("orrery-surface img")?.getAttribute("alt")).toBe("a dot");
    reset();
    const r = await one({ type: "raster", w: 2, h: 1, cells: [0xff0000, 0x00ff00], alt: "two cells" });
    expect(r.comp().querySelector("orrery-surface figure.raster")?.getAttribute("aria-label")).toBe("two cells");
  });

  it("29 diff: one file, its lines signed", async () => {
    const { comp: c } = await one({ type: "diff", path: "src/a.rs", hunks: [{ old_start: 1, old_lines: 1, new_start: 1, new_lines: 1, lines: [{ kind: "remove", text: "a" }, { kind: "add", text: "b" }] }] });
    expect(c().querySelector(".diff .path")?.textContent).toBe("src/a.rs");
    expect(texts(c(), ".dl .sign")).toEqual(["-", "+"]);
  });

  it("30 custom: the sender's fallback; without one it is refused, naming the fix (decision 0123 §7)", async () => {
    const { comp: c } = await one({ type: "custom", kind: "gantt.chart", props: { span: 3 }, fallback: { type: "badge", text: "3 tasks", tone: "info" } });
    expect(c().querySelector("kj-badge")?.textContent).toContain("3 tasks");
    reset();
    const t = await one({ type: "custom", kind: "gantt.chart", props: { span: 3 } });
    expect(t.comp().getAttribute("data-state")).toBe("refused");
    expect(t.comp().querySelector(".err")?.textContent).toContain("fallback");
  });
});

describe("the gaps (plan 42 audit, the web shell)", () => {
  it("a row's maxRows: children on the first lines, then +N more", () => {
    expect(rowFit([0, 0, 0], 1)).toEqual({ shown: 3, height: null });
    expect(rowFit([0, 0, 30, 30, 60], 1)).toEqual({ shown: 2, height: 30 });
    expect(rowFit([0, 0, 30, 30, 60], 2)).toEqual({ shown: 4, height: 60 });
  });

  it("a band row clips to 3 rows through single-child containers; a row is one line", () => {
    const list = { type: "list", items: [1, 2, 3, 4].map((i) => ({ value: `${i}`, label: `${i}` })) };
    const got = clipRows({ type: "box", children: [list] } as never);
    expect(got.more).toBe(1);
    expect((got.node as unknown as { children: { items: unknown[] }[] }).children[0]!.items).toHaveLength(3);
    expect(clipRows({ type: "row", children: [list, list, list, list] } as never).more).toBe(0);
  });

  it("a row of buttons is a KjButtonGroup", async () => {
    const { comp: c } = await fixture("button");
    expect(c().querySelectorAll("kj-button-group kj-button")).toHaveLength(4);
  });

  it("a file span opens through the host: intent open with its path", async () => {
    const { f, comp: c, conn } = await fixture("text");
    const a = c().querySelector<HTMLElement>("kj-link.file a") ?? c().querySelector<HTMLElement>("kj-link.file")!;
    const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
    a.dispatchEvent(ev);
    f.detectChanges();
    expect(ev.defaultPrevented).toBe(true);
    expect(conn.sent).toContainEqual({ t: "ui", node: "ci", action: "open", value: "test/webhooks/retry.test.ts" });
  });
});

// ---- attached under the host's parts, a pane's tabs (decision 0124 §3 §4) ----

const CAT = "https://getorrery.dev/a2ui/catalog/v1.json";
const line = (v: string) => ({ catalogId: CAT, components: [{ id: "root", component: "Text", text: { "@call": "formatString", args: { value: v } } }] });

describe("attached: after.tool and after.message (decision 0124 §3)", () => {
  const exit = "placed:ext:pr-board:exit-code";
  const words = "placed:ext:words:count";
  const ui = doc({
    nodes: { [exit]: comp("pr-board.exit-code", "/data/pr-board/exit-code"), [words]: comp("words.count", "/data/words/count") },
    components: { "pr-board.exit-code": line("${/site/status} · exit ${/site/exit}"), "words.count": line("${/site/words} words · ${/site/tools} tools") },
    placed: {
      [exit]: { id: "exit-code", owner: "ext:pr-board", placement: "after.tool", match: "bash", title: "Exit code" } as Placed,
      [words]: { id: "count", owner: "ext:words", placement: "after.message", title: "Words" } as Placed,
    },
  });
  const turn = (end: boolean) => {
    const s = new Script(1).started("t1").tool("c1", "builtin.bash", { command: "ls" }, "a.txt\nexit 0").tool("c2", "builtin.read", { path: "a.txt" }, "hi").say("m1", "Listed the files here.");
    return (end ? s.finished("t1") : s).frames;
  };
  const attached = (el: HTMLElement, place: string) => texts(el, `orrery-attached[place="${place}"] .o-attached`);

  it("after.tool: one line under each finished call its match names, filled from that call's /site, labelled with its mod", async () => {
    const { el } = await mount([...snap(ui), ...turn(true)]);
    const got = attached(el, "after.tool");
    expect(got).toHaveLength(1);
    expect(got[0]).toContain("Exit code");
    expect(got[0]).toContain("ok · exit 0");
  });

  it("after.message: under the settled answer only, with its words and tools; not while the turn runs", async () => {
    const running = await mount([...snap(ui), ...turn(false)]);
    expect(attached(running.el, "after.message")).toEqual([]);
    reset();
    const { el } = await mount([...snap(ui), ...turn(true)]);
    const got = texts(el, '[data-kind="asst"] orrery-attached .o-attached');
    expect(got).toHaveLength(1);
    expect(got[0]).toContain("Words");
    expect(got[0]).toContain("4 words · 2 tools");
  });

  it("on the phone too: the exit-code line under bash and the words line under the answer", async () => {
    const { el } = await mount([...snap(ui), ...turn(true)], "phone");
    expect(attached(el, "after.tool")[0]).toContain("ok · exit 0");
    expect(texts(el, '[data-kind="asst"] orrery-attached .o-attached')[0]).toContain("4 words · 2 tools");
  });

  it("with nothing attached, no row draws one", async () => {
    const { el } = await mount([...snap(doc({})), ...turn(true)]);
    expect(el.querySelector("orrery-attached .o-attached")).toBeNull();
  });
});

describe("a pane holding several mods draws them as tabs (decision 0124 §4)", () => {
  const ci = "placed:ext:ci-watch:panel";
  const tk = "placed:ext:tickets:list";
  const ui = doc({
    left: [ci, tk],
    nodes: { [ci]: comp("ci-watch.panel", "/data/ci-watch/panel"), [tk]: comp("tickets.list", "/data/tickets/list") },
    components: { "ci-watch.panel": line("1 failed of 3"), "tickets.list": line("ENG-12 Fix the login") },
    placed: {
      [ci]: { id: "panel", owner: "ext:ci-watch", placement: "pane.left", title: "CI" } as Placed,
      [tk]: { id: "list", owner: "ext:tickets", placement: "pane.left", title: "Tickets" } as Placed,
    },
  });

  it("tabs named after their mods; one shows at a time; a click and ← → switch, and the pick stays", async () => {
    const { f, el } = await mount(snap(ui));
    const pane = () => el.querySelector("aside.pane.left")!;
    expect(texts(pane(), '[role="tab"]')).toEqual(["CI", "Tickets"]);
    expect(pane().querySelector('[role="tab"][aria-selected="true"]')?.textContent).toBe("CI");
    expect(pane().querySelectorAll("orrery-placed")).toHaveLength(1);
    expect(pane().textContent).toContain("1 failed of 3");
    pane().querySelectorAll<HTMLElement>('[role="tab"]')[1]!.click();
    f.detectChanges();
    expect(pane().textContent).toContain("ENG-12 Fix the login");
    expect(pane().textContent).not.toContain("1 failed of 3");
    pane().querySelector(".o-tabs")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    f.detectChanges();
    expect(pane().querySelector('[role="tab"][aria-selected="true"]')?.textContent).toBe("CI");
  });

  it("one mod in a pane draws no tabs", async () => {
    const one = doc({ left: [ci], nodes: { [ci]: comp("ci-watch.panel", "/data/ci-watch/panel") }, components: { "ci-watch.panel": line("1 failed of 3") }, placed: { [ci]: { id: "panel", owner: "ext:ci-watch", placement: "pane.left", title: "CI" } as Placed } });
    const { el } = await mount(snap(one));
    expect(el.querySelector("aside.pane.left .o-tabs")).toBeNull();
  });
});

describe("a secret TextField (decision 0127)", () => {
  it("is a password input, autocomplete off, and its value is never in the page's text", async () => {
    const id = "placed:ext:keys:key";
    const ui = doc({
      left: [id],
      nodes: { [id]: comp("keys.key", "/data/keys/key") },
      components: { "keys.key": { catalogId: CAT, components: [
        { id: "root", component: "TextField", label: "API key", value: { "@path": "/key" }, metadata: { extensions: { dev_getorrery: { secret: true } } } }] } },
      placed: { [id]: { id: "key", owner: "ext:keys", placement: "pane.left", title: "Keys" } as Placed },
    });
    const { el } = await mount(snap(ui, { keys: { key: { key: "sk-live-123" } } }));
    const input = el.querySelector<HTMLInputElement>("aside.pane.left kj-input input");
    expect(input?.type).toBe("password");
    expect(input?.getAttribute("autocomplete")).toBe("off");
    expect(el.textContent).not.toContain("sk-live-123");
  });
});
