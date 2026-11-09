/**
 * Placements (plan 41 W3.4, decisions 0086, 0087, 0090): the fallback order,
 * the text form, the new kinds (chart, raster, image), a pane beside the
 * thread, the band's three rows then `+N more`, owner, loading, stopped,
 * ✕ for the session, and the phone's pane chip opening a sheet.
 */

import { Component, input, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { KjChartComponent, KjSheetService } from "@kouji-ui/components";
import type { Frame } from "@getorrery/client";
import type { Placed, Surface, SurfaceKind, UiDoc } from "@getorrery/protocol";
import { afterEach, describe, expect, it, vi } from "vitest";

import { chartOption, gauge, pairs } from "../src/lib/chart";
import { OrrerySurfaceComponent } from "../src/lib/surface.component";
import {
  BAND_ROWS,
  type ChatVariant,
  FixtureConnection,
  OrreryChatComponent,
  OrreryPlacedSheetComponent,
  placedView,
  propsText,
  textForm,
} from "../src/public-api";
import { settle, stubChart } from "./fixtures";

afterEach(() => {
  TestBed.resetTestingModule();
  document.body.innerHTML = "";
});

const chart = (kind: string, extra: Partial<Extract<SurfaceKind, { t: "chart" }>> = {}): Surface => ({
  kind: { t: "chart", kind: kind as never, title: "Flaky tests", labels: ["retry", "e2e"], series: [{ label: "runs", values: [7, 4] }], ...extra },
});

describe("text form (Rust text_form, line for line)", () => {
  it("gives each kind's lines", () => {
    expect(textForm({ kind: { t: "text", value: "hi" } as SurfaceKind })).toBe("hi");
    expect(textForm({ kind: { t: "table", columns: ["a", "b"], rows: [[{ text: "1" }, { text: "2" }]] } as SurfaceKind })).toBe("a | b\n1 | 2");
    expect(textForm({ kind: { t: "progress", label: "deploy", done: 3, total: 5 } as SurfaceKind })).toBe("deploy 3/5");
    expect(textForm({ kind: { t: "progress", label: "deploy" } as SurfaceKind })).toBe("deploy");
    expect(textForm({ kind: { t: "task", items: [{ id: "1", label: "lint", status: "done" }] } as SurfaceKind })).toBe("[Done] lint");
    expect(textForm({ kind: { t: "stream", id: "s1" } as SurfaceKind })).toBe("<stream s1>");
    expect(textForm(chart("bars", { unit: "x" }))).toBe("Flaky tests\nruns: retry 7x, e2e 4x");
    expect(textForm({ kind: { t: "raster", w: 1, h: 1, cells: [0], alt: "a heatmap" } as SurfaceKind })).toBe("a heatmap");
    expect(textForm({ kind: { t: "image", mime: "image/png", data: "AA==", alt: "a logo" } as SurfaceKind })).toBe("a logo");
  });

  it("a custom: its fallback, else its payload as sorted `key value` lines", () => {
    const fb: Surface = { kind: { t: "text", value: "fallback" } as SurfaceKind };
    expect(textForm({ kind: { t: "custom", kind: "x.y", payload: { b: 2, a: "one" }, fallback: fb } as SurfaceKind })).toBe("fallback");
    expect(textForm({ kind: { t: "custom", kind: "x.y", payload: { b: 2, a: "one" } } as SurfaceKind })).toBe("a one\nb 2");
    expect(propsText(null)).toBe("");
  });
});

describe("fallback order: native → stored fallback → text form", () => {
  const text = (v: string): Surface => ({ kind: { t: "text", value: v } as SurfaceKind });
  const custom = (fallback?: Surface): Surface => ({ kind: { t: "custom", kind: "ci.graph", payload: { runs: 3 }, ...(fallback ? { fallback } : {}) } as SurfaceKind });

  it("draws a kind it knows as itself", () => {
    expect(placedView(chart("line"), { fallback: text("no") }).surface?.kind.t).toBe("chart");
  });
  it("a custom: its own fallback first, then the placement's stored one", () => {
    expect(placedView(custom(text("own")), { fallback: text("stored") }).surface).toEqual(text("own"));
    expect(placedView(custom(), { fallback: text("stored") }).surface).toEqual(text("stored"));
  });
  it("else the text form", () => {
    expect(placedView(custom(), null)).toEqual({ text: "runs 3" });
    expect(placedView({ kind: { t: "hologram", depth: 3 } as never }, null)).toEqual({ text: "depth 3" });
  });
});

describe("chart options, one per kind", () => {
  const types = (o: ReturnType<typeof chartOption>) => (o.series as { type: string }[]).map((s) => s.type);
  it.each([
    ["bars", "bar"], ["columns", "bar"], ["stacked", "bar"], ["line", "line"], ["area", "line"],
    ["scatter", "scatter"], ["sparkline", "line"], ["donut", "pie"], ["gauge", "gauge"],
  ])("%s draws as an ECharts %s, labelled", (kind, type) => {
    const o = chartOption(chart(kind).kind as never);
    expect(types(o)).toEqual([type]);
    // Readable without colour: patterns on (a sparkline is one series, nothing to tell apart).
    if (kind !== "sparkline") expect((o.aria as { decal?: { show?: boolean } }).decal?.show).toBe(true);
  });
  it("stacked stacks, area fills, donut takes the labels", () => {
    expect((chartOption(chart("stacked").kind as never).series as { stack?: string }[])[0]!.stack).toBe("all");
    expect((chartOption(chart("area").kind as never).series as { areaStyle?: unknown }[])[0]!.areaStyle).toBeDefined();
    expect((chartOption(chart("donut").kind as never).series as { data: { name: string }[] }[])[0]!.data.map((d) => d.name)).toEqual(["retry", "e2e"]);
  });
  it("scatter reads x, y pairs; gauge is used against max", () => {
    expect(pairs([1, 2, 3, 4, 5])).toEqual([[1, 2], [3, 4]]);
    expect(gauge(chart("gauge", { series: [{ label: "used", values: [1640, 3000] }] }).kind as never)).toEqual([1640, 3000]);
    expect(gauge(chart("gauge", { series: [{ label: "cpu", values: [40] }] }).kind as never)).toEqual([40, 100]);
  });
});

@Component({
  standalone: true,
  imports: [OrrerySurfaceComponent],
  template: `<orrery-surface [surface]="surface()" />`,
})
class SurfaceHost {
  readonly surface = signal<Surface>({ kind: { t: "text", value: "" } as SurfaceKind });
}

function drawSurface(s: Surface): HTMLElement {
  const f = TestBed.createComponent(SurfaceHost);
  f.componentInstance.surface.set(s);
  f.detectChanges();
  return f.nativeElement as HTMLElement;
}

describe("the new kinds, drawn", () => {
  it("chart: kj-chart, named by its title, with the text form for screen readers", () => {
    stubChart();
    const el = drawSurface(chart("bars"));
    const kj = el.querySelector('kj-chart[role="img"]');
    expect(kj?.getAttribute("aria-label")).toBe("Flaky tests");
    expect(el.querySelector("figcaption")?.textContent).toBe("Flaky tests");
  });

  it("raster: a w × h grid, legend steps as glyphs and names", () => {
    const el = drawSurface({
      kind: { t: "raster", w: 3, h: 2, cells: [0xff0000, 0x00ff00, 0xff0000, 0, 0, 0x00ff00], alt: "pass/fail by day", legend: [{ colour: 0xff0000, label: "fail" }, { colour: 0x00ff00, label: "pass" }] } as SurfaceKind,
    });
    expect(el.querySelector(".raster")?.getAttribute("aria-label")).toBe("pass/fail by day");
    const px = [...el.querySelectorAll(".grid .px")];
    expect(px).toHaveLength(6);
    expect(px[0]!.textContent).toBe("░");
    expect(px[0]!.getAttribute("title")).toBe("fail");
    expect(px[1]!.textContent).toBe("▒");
    expect(el.querySelector(".legend")?.textContent).toContain("fail");
  });

  it("image: an <img> from inline data, with alt; a non-image type draws alt", () => {
    let el = drawSurface({ kind: { t: "image", mime: "image/png", data: "iVBORw0KGgo=", alt: "the logo", title: "Logo" } as SurfaceKind });
    const img = el.querySelector("img")!;
    expect(img.getAttribute("src")).toBe("data:image/png;base64,iVBORw0KGgo=");
    expect(img.getAttribute("alt")).toBe("the logo");
    TestBed.resetTestingModule();
    el = drawSurface({ kind: { t: "image", mime: "text/html", data: "PGI+", alt: "not drawn" } as SurfaceKind });
    expect(el.querySelector("img")).toBeNull();
    expect(el.textContent).toContain("not drawn");
  });

  it("custom without fallback: its payload as text", () => {
    const el = drawSurface({ kind: { t: "custom", kind: "ci.graph", payload: { runs: 3 } } as SurfaceKind });
    expect(el.querySelector(".textform")?.textContent).toBe("runs 3");
  });
});

// ---- the chat: panes, band, phone sheet ----

const text = (value: string): Surface => ({ kind: { t: "text", value } as SurfaceKind });

function doc(opts: { left?: string[]; right?: string[]; band?: string[]; placed: Record<string, [Placed, Surface]> }): UiDoc {
  const nodes: UiDoc["nodes"] = {
    root: { type: "layout", mode: "fullscreen", children: ["thread", "dock", "input"], left: opts.left ?? [], right: opts.right ?? [] },
    thread: { type: "thread" },
    dock: { type: "dock", band: opts.band ?? [] },
    input: { type: "input", placeholder: "Type", mode: "prompt", commands: [] } as never,
  };
  const placed: Record<string, Placed> = {};
  for (const [id, [p, s]] of Object.entries(opts.placed)) {
    nodes[id] = { type: "surface", surface: s } as never;
    placed[id] = p;
  }
  return { root: "root", nodes, placed } as UiDoc;
}

const snap = (ui: UiDoc): Frame[] => [{ seq: 1, type: "STATE_SNAPSHOT", snapshot: { ui } } as unknown as Frame];
const pl = (id: string, owner: string, placement: Placed["placement"], extra: Partial<Placed> = {}): Placed => ({ id, owner, placement, ...extra });

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" [variant]="variant()" />`,
})
class ChatHost {
  readonly connection = signal<FixtureConnection | null>(null);
  readonly variant = signal<ChatVariant | null>("session");
}

async function mountChat(ui: UiDoc, variant: ChatVariant = "session") {
  const f = TestBed.createComponent(ChatHost);
  f.componentInstance.connection.set(new FixtureConnection(snap(ui)));
  f.componentInstance.variant.set(variant);
  document.body.appendChild(f.nativeElement as HTMLElement);
  f.detectChanges();
  await settle();
  f.detectChanges();
  return { f, el: f.nativeElement as HTMLElement };
}

describe("panes and the band in the chat", () => {
  it("a right pane is a column beside the thread, titled, with its owner", async () => {
    const ui = doc({ right: ["placed:ext:ci-watch:ci"], placed: { "placed:ext:ci-watch:ci": [pl("ci", "ext:ci-watch", "pane.right", { title: "CI · main" }), text("lint ✓")] } });
    const { el } = await mountChat(ui);
    const pane = el.querySelector('aside.pane.right[aria-label="Right pane"]')!;
    expect(pane).not.toBeNull();
    expect(pane.querySelector(".t")?.textContent).toBe("CI · main");
    expect(pane.querySelector(".own")?.textContent).toBe("ci-watch");
    expect(pane.textContent).toContain("lint ✓");
    // after the thread
    expect(pane.previousElementSibling?.classList.contains("main")).toBe(true);
  });

  it("✕ closes it for this session; nothing is sent", async () => {
    const ui = doc({ left: ["placed:agent:flaky"], placed: { "placed:agent:flaky": [pl("flaky", "agent", "pane.left"), text("7 flaky")] } });
    const { f, el } = await mountChat(ui);
    el.querySelector<HTMLElement>("aside.pane.left kj-button")!.click();
    f.detectChanges();
    expect(el.querySelector("aside.pane")).toBeNull();
  });

  it("loading: a spinner in the owner's name; stopped: dimmed under the fix", async () => {
    const ui = doc({
      right: ["placed:ext:a:x", "placed:ext:b:y"],
      placed: {
        "placed:ext:a:x": [pl("x", "ext:a", "pane.right", { state: "loading" }), text("…")],
        "placed:ext:b:y": [pl("y", "ext:b", "pane.right", { state: "stopped" }), text("old")],
      },
    });
    const { f, el } = await mountChat(ui);
    // Two in one pane are tabs (decision 0124 §4): the first shows, the second is a click away.
    const loading = el.querySelector("aside.pane orrery-placed");
    expect(loading!.getAttribute("aria-busy")).toBe("true");
    expect(loading!.textContent).toContain("a · loading");
    el.querySelectorAll<HTMLElement>('aside.pane [role="tab"]')[1]!.click();
    f.detectChanges();
    const stopped = el.querySelector("aside.pane orrery-placed");
    expect(stopped!.getAttribute("data-state")).toBe("stopped");
    expect(stopped!.querySelector(".stop")?.textContent).toContain("/ext restart b");
  });

  it("PR board and Standup are tabs in the right pane; its toggle hides the whole pane and brings it back on the same tab", async () => {
    const ui = doc({
      right: ["placed:ext:pr-board:board", "placed:ext:pr-board:standup"],
      placed: {
        "placed:ext:pr-board:board": [pl("board", "ext:pr-board", "pane.right", { title: "PR board" }), text("20 open")],
        "placed:ext:pr-board:standup": [pl("standup", "ext:pr-board", "pane.right", { title: "Standup" }), text("Today · 2026-11-08.md")],
      },
    });
    const { f, el } = await mountChat(ui);
    const tabs = () => [...el.querySelectorAll<HTMLElement>('aside.pane.right [role="tab"]')].map((t) => t.textContent!.trim());
    expect(tabs()).toEqual(["PR board", "Standup"]);
    el.querySelectorAll<HTMLElement>('aside.pane.right [role="tab"]')[1]!.click();
    f.detectChanges();
    expect(el.querySelector("aside.pane.right orrery-placed")!.textContent).toContain("Today · 2026-11-08.md");
    const toggle = () => el.querySelector<HTMLButtonElement>(".pane-toggle")!;
    expect(toggle().textContent).toBe("Right pane · 2");
    expect(toggle().getAttribute("aria-pressed")).toBe("true");
    toggle().click();
    f.detectChanges();
    expect(el.querySelector("aside.pane.right")).toBeNull();
    expect(toggle().getAttribute("aria-pressed")).toBe("false");
    toggle().click();
    f.detectChanges();
    expect(el.querySelector("aside.pane.right orrery-placed")!.textContent).toContain("Today · 2026-11-08.md");
  });

  it(`the band shows ${BAND_ROWS} rows, then +N more`, async () => {
    const ids = ["r1", "r2", "r3", "r4", "r5"].map((r) => `placed:ext:ci:${r}`);
    const placed = Object.fromEntries(ids.map((id, i) => [id, [pl(`r${i}`, "ext:ci", "band"), text(`row ${i}`)] as [Placed, Surface]]));
    const { f, el } = await mountChat(doc({ band: ids, placed }));
    const rows = () => el.querySelectorAll('section.band[aria-label="Band"] orrery-placed[data-row]');
    expect(rows()).toHaveLength(3);
    const more = el.querySelector<HTMLButtonElement>(".band-more")!;
    expect(more.textContent).toBe("+2 more");
    more.click();
    f.detectChanges();
    expect(rows()).toHaveLength(5);
    expect(el.querySelector(".band-more")).toBeNull();
  });

  it("a band row draws a progress natively, a table as its text form's first line", async () => {
    const ui = doc({
      band: ["placed:ext:d:p", "placed:ext:d:t"],
      placed: {
        "placed:ext:d:p": [pl("p", "ext:d", "band"), { kind: { t: "progress", label: "deploy", done: 62, total: 100 } as SurfaceKind }],
        "placed:ext:d:t": [pl("t", "ext:d", "band"), { kind: { t: "table", columns: ["test", "n"], rows: [] } as SurfaceKind }],
      },
    });
    const { el } = await mountChat(ui);
    const [p, t] = [...el.querySelectorAll("section.band orrery-placed")];
    expect(p!.querySelector("kj-progress-bar")).not.toBeNull();
    expect(t!.querySelector(".textform")?.textContent).toBe("test | n");
  });
});

describe("the phone", () => {
  it("draws no column: a chip above the composer opens the pane as a sheet", async () => {
    const open = vi.fn();
    TestBed.configureTestingModule({ providers: [{ provide: KjSheetService, useValue: { open } }] });
    const ui = doc({ right: ["placed:ext:ci-watch:ci"], placed: { "placed:ext:ci-watch:ci": [pl("ci", "ext:ci-watch", "pane.right", { title: "CI 2/4" }), text("lint ✓")] } });
    const { el } = await mountChat(ui, "phone");
    expect(el.querySelector("aside.pane")).toBeNull();
    const chip = el.querySelector<HTMLElement>(".pane-chips kj-button")!;
    expect(chip.textContent).toContain("◧");
    expect(chip.textContent).toContain("CI 2/4");
    chip.click();
    expect(open).toHaveBeenCalledTimes(1);
    const [component, opts] = open.mock.calls[0]!;
    expect(component).toBe(OrreryPlacedSheetComponent);
    expect(opts.data.id).toBe("placed:ext:ci-watch:ci");
    expect(opts.data.doc()?.placed?.["placed:ext:ci-watch:ci"]?.title).toBe("CI 2/4");
  });

  it("PR board and Standup are a chip each, and each opens its own sheet; no pane toggle on the phone", async () => {
    const open = vi.fn();
    TestBed.configureTestingModule({ providers: [{ provide: KjSheetService, useValue: { open } }] });
    const ui = doc({
      right: ["placed:ext:pr-board:board", "placed:ext:pr-board:standup"],
      placed: {
        "placed:ext:pr-board:board": [pl("board", "ext:pr-board", "pane.right", { title: "PR board" }), text("30 open")],
        "placed:ext:pr-board:standup": [pl("standup", "ext:pr-board", "pane.right", { title: "Standup" }), text("Today · 2026-11-08.md")],
      },
    });
    const { el } = await mountChat(ui, "phone");
    const chips = [...el.querySelectorAll<HTMLElement>(".pane-chips kj-button")];
    expect(chips.map((c) => c.textContent!.replace("◧", "").trim())).toEqual(["PR board", "Standup"]);
    expect(el.querySelector(".pane-toggle")).toBeNull();
    chips[1]!.click();
    expect(open.mock.calls[0]![1].data.id).toBe("placed:ext:pr-board:standup");
    chips[0]!.click();
    expect(open.mock.calls[1]![1].data.id).toBe("placed:ext:pr-board:board");
  });
});
