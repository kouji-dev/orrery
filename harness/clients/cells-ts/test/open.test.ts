/** `open.ts`: chart, raster and image in cells, the text form, panes and the band (plan 41 W3.3; decisions 0086, 0087, 0090). */

import { describe, expect, it } from "vitest";

import type { Placed, Surface, SurfaceKind } from "@getorrery/protocol";

import { type Line, len, plain } from "../src/cells";
import { surfaceLines } from "../src/from";
import {
  BAND_MAX,
  type PlacedView,
  bandLines,
  bandRow,
  chart,
  foldedRow,
  image,
  paneLines,
  paneWidth,
  panesFold,
  raster,
  resolved,
  textForm,
} from "../src/open";

type Chart = Extract<SurfaceKind, { t: "chart" }>;
type Raster = Extract<SurfaceKind, { t: "raster" }>;

const txt = (ls: Line[]) => ls.map((l) => plain(l).trimEnd());
const BRAILLE = /[⠁-⣿]/;

const FLAKY: Chart = { t: "chart", kind: "bars", title: "Flaky tests, last 20 runs", labels: ["webhooks.retry", "checkout.e2e", "auth.refresh", "search.index"], series: [{ label: "flakes", values: [7, 4, 2, 1] }] };
const KINDS: Record<string, Chart> = {
  bars: FLAKY,
  columns: { t: "chart", kind: "columns", title: "CI runs per day", labels: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], series: [{ label: "runs", values: [14, 18, 11, 22, 16, 4, 3] }] },
  stacked: {
    t: "chart",
    kind: "stacked",
    title: "Runs by outcome",
    labels: ["Mon", "Tue", "Wed"],
    series: [
      { label: "pass", values: [12, 14, 8] },
      { label: "flaky", values: [2, 3, 2] },
      { label: "fail", values: [0, 1, 1] },
    ],
  },
  line: { t: "chart", kind: "line", title: "Requests/min", labels: ["−60m", "now"], series: [{ label: "rpm", values: [820, 840, 900, 1010, 1240, 1150, 940] }] },
  area: { t: "chart", kind: "area", title: "Webhook backlog", series: [{ label: "backlog", values: [2, 3, 9, 31, 38, 20, 6, 1] }] },
  scatter: { t: "chart", kind: "scatter", title: "Minutes by files", series: [{ label: "runs", values: [2, 3, 5, 4, 11, 6, 24, 8, 40, 12] }] },
  sparkline: { t: "chart", kind: "sparkline", unit: "ms", series: [{ label: "p95 latency", values: [120, 180, 160, 240, 380, 520, 460, 300, 260, 210] }] },
  donut: { t: "chart", kind: "donut", title: "Where CI time goes", labels: ["test", "build", "deploy", "lint"], series: [{ label: "share", values: [62, 21, 11, 6] }] },
  gauge: { t: "chart", kind: "gauge", series: [{ label: "CI minutes, this month", values: [1240, 2000] }] },
};

describe("chart", () => {
  for (const [kind, k] of Object.entries(KINDS)) {
    it(`${kind}: draws within the width, in colour and in mono`, () => {
      for (const w of [120, 80, 40, 20]) {
        for (const m of [false, true]) {
          const rows = chart(k, w, m);
          expect(rows.length, `${kind} ${w} ${m}`).toBeGreaterThan(0);
          for (const l of rows) expect(len(l), `${kind} ${w} ${m}`).toBeLessThanOrEqual(w);
        }
      }
    });
  }

  it("bars: label, bar in eighths, value right-aligned in its own column", () => {
    const rows = txt(chart(FLAKY, 80, false));
    expect(rows[0]).toBe("Flaky tests, last 20 runs");
    expect(rows[1]).toMatch(/^ {2}webhooks\.retry {2}█+ +7$/);
    expect(rows[4]).toMatch(/^ {2}search\.index {4}█+[▏▎▍▌▋▊▉]? +1$/);
    // Every value ends in the same column.
    expect(new Set(rows.slice(1).map((r) => r.length)).size).toBe(1);
  });

  it("bars: narrower than label + 14, the label sits over its bar", () => {
    const rows = txt(chart(FLAKY, 24, false));
    expect(rows[1]).toBe("webhooks.retry");
    expect(rows[2]).toMatch(/█ +7$/);
  });

  it("columns: six rows of eighths, labels and values under each", () => {
    const rows = txt(chart(KINDS.columns!, 80, false));
    expect(rows).toHaveLength(1 + 6 + 2);
    expect(rows[7]).toContain("Mon");
    expect(rows[8]).toMatch(/22/);
    expect(rows.slice(1, 7).join("")).toMatch(/[▁▂▃▄▅▆▇█]/);
  });

  it("stacked: patterns in mono, a value column per part, a legend", () => {
    const mono = txt(chart(KINDS.stacked!, 80, true));
    expect(mono.join("\n")).toMatch(/▓/);
    expect(mono[1]).toMatch(/pass +flaky +fail$/);
    expect(mono.at(-1)).toContain("█ pass");
    expect(mono.at(-1)).toContain("▓ flaky");
    const colour = txt(chart(KINDS.stacked!, 80, false));
    expect(colour.at(-1)).toContain("■ pass");
  });

  it("line, area and scatter: a braille field on an axis", () => {
    for (const kind of ["line", "area", "scatter"]) {
      const rows = txt(chart(KINDS[kind]!, 80, false));
      expect(rows.join("\n"), kind).toMatch(BRAILLE);
      expect(rows.join("\n"), kind).toContain("┤");
      expect(rows.join("\n"), kind).toContain("└");
    }
    const line = txt(chart(KINDS.line!, 80, false));
    expect(line[0]).toMatch(/^Requests\/min +940$/);
    expect(line.at(-1)).toMatch(/−60m +now$/);
  });

  it("sparkline: one row a series, the last value right-aligned with its unit", () => {
    const rows = txt(chart(KINDS.sparkline!, 80, false));
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatch(/^ {2}p95 latency +▁.*█.* +210 ms$/);
  });

  it("donut: a braille ring with a legend in colour; a 100% bar in mono", () => {
    const colour = txt(chart(KINDS.donut!, 80, false)).join("\n");
    expect(colour).toMatch(BRAILLE);
    expect(colour).toMatch(/test +62%/);
    const mono = txt(chart(KINDS.donut!, 80, true)).join("\n");
    expect(mono).not.toMatch(BRAILLE);
    expect(mono).toMatch(/█+▓+▒+░+/);
    expect(mono).toMatch(/▓ build +21%/);
  });

  it("gauge: eighths over a ░ track, the value and its share", () => {
    const rows = txt(chart(KINDS.gauge!, 80, false));
    expect(rows[0]).toBe("  CI minutes, this month");
    expect(rows[1]).toMatch(/█+[▏▎▍▌▋▊▉]?░+ +1240 \/ 2000 +62%$/);
  });

  it("an empty chart says so", () => {
    expect(txt(chart({ t: "chart", kind: "bars", title: "Nothing", series: [] }, 40, false))).toEqual(["Nothing", "  no values"]);
  });

  it("dims every value when stopped", () => {
    for (const l of chart(FLAKY, 80, false, { dim: true }).slice(1)) for (const s of l) if (s.k === "t" && s.text.trim()) expect(s.cls).toBe("dd");
  });
});

describe("raster", () => {
  const HEAT: Raster = {
    t: "raster",
    w: 4,
    h: 3,
    cells: [0x2b2f36, 0xe06c7a, 0x2b2f36, 0x5d3a42, 0x5d3a42, 0x2b2f36, 0xe06c7a, 0x2b2f36, 0x2b2f36, 0x2b2f36, 0x2b2f36, 0xe06c7a],
    labels: { rows: ["webhooks", "checkout", "auth"], cols: ["Oct 18", "Oct 31"] },
    legend: [
      { colour: 0x2b2f36, label: "0" },
      { colour: 0x5d3a42, label: "1" },
      { colour: 0xe06c7a, label: "5+" },
    ],
    alt: "Test failures, 4 days × 3 suites",
  };

  it("draws half-blocks, two pixels a cell, labelled ▀ left and ▄ right", () => {
    const rows = raster(HEAT, 80, false);
    const text = txt(rows);
    // Header, two cell rows for three pixel rows, the legend.
    expect(rows).toHaveLength(1 + 2 + 1);
    expect(text[1]).toMatch(/^▀ webhooks {2}▀▀▀▀ {2}▄ checkout$/);
    expect(text[2]).toMatch(/^▀ auth {6}▀▀▀▀$/);
    const px = rows[1]!.filter((s) => s.k === "t" && s.text === "▀" && s.cls.startsWith("fg#"));
    expect(px).toHaveLength(4);
    expect(px[1]!.k === "t" && px[1]!.cls).toBe("fg#e06c7a bg#2b2f36");
    // The last pixel row has nothing under it.
    const last = rows[2]!.filter((s) => s.k === "t" && s.cls.startsWith("fg#"));
    expect(last.every((s) => s.k === "t" && !s.cls.includes("bg#"))).toBe(true);
    expect(text[3]).toContain("■ 5+");
  });

  it("mono: one pixel a cell, its legend step as a pattern, no colour", () => {
    const rows = raster(HEAT, 80, true);
    expect(txt(rows)[1]).toMatch(/^webhooks {2}· ▒ · ░$/);
    expect(txt(rows).at(-1)).toBe("          · 0  ░ 1  ▒ 5+"); // under the grid, past the row labels
    for (const l of rows) for (const s of l) expect(s.k === "t" && /fg#|bg#/.test(s.cls)).toBe(false);
  });

  it("caps at 64 × 32 pixels and never draws past the width", () => {
    const big: Raster = { t: "raster", w: 100, h: 50, cells: Array(5000).fill(0xffffff), alt: "big" };
    const rows = raster(big, 200, false);
    expect(rows).toHaveLength(16);
    expect(rows[0]!.filter((s) => s.k === "t" && s.text === "▀")).toHaveLength(64);
    for (const l of raster(big, 40, false)) expect(len(l)).toBeLessThanOrEqual(40);
    for (const l of raster(big, 40, true)) expect(len(l)).toBeLessThanOrEqual(40);
  });
});

describe("image", () => {
  const IMG = { t: "image", mime: "image/png", data: "A".repeat(4 * 1024), alt: "Checkout page with the Pay button disabled", title: "checkout-page.png", w: 1280, h: 800 } as const;

  it("draws its alt under a caption", () => {
    expect(txt(image(IMG, 80, false))).toEqual(["▧ checkout-page.png · 1280×800 · 3 KB", "  Checkout page with the Pay button disabled"]);
    // Narrow drops the size in pixels first.
    expect(txt(image(IMG, 40, false))[0]).toBe("▧ checkout-page.png · 3 KB");
    expect(txt(image(IMG, 80, true))[0]).toMatch(/^\[image\] checkout-page\.png/);
  });

  it("is drawn from a surface the same way", () => {
    expect(txt(surfaceLines({ kind: IMG }, {}, 80, false))).toContain("  Checkout page with the Pay button disabled");
  });
});

// The same vectors as `orrery_proto::surface::text_form`: one string each, line for line.
describe("the text form", () => {
  const cases: [Surface, string][] = [
    [{ kind: { t: "text", value: "hi" } }, "hi"],
    [{ kind: { t: "table", columns: ["a", "b"], rows: [[{ text: "1" }, { text: "2" }]] } }, "a | b\n1 | 2"],
    [{ kind: { t: "progress", label: "copy", done: 3, total: 9 } }, "copy 3/9"],
    [{ kind: { t: "progress", label: "copy" } }, "copy"],
    [{ kind: { t: "stream", id: "s1" } }, "<stream s1>"],
    [{ kind: { t: "task", items: [{ id: "1", label: "lint", status: "done" }, { id: "2", label: "e2e", status: "running" }] } }, "[Done] lint\n[Running] e2e"],
    [{ kind: { t: "question", free: false, multi: false, prompt: "Go?", choices: [{ label: "Yes", value: "y" }, { label: "No", value: "n" }] } }, "Go? [Yes, No]"],
    [{ kind: { t: "form", fields: [], submit: "Save" } }, "0 fields, submit `Save`"],
    [{ kind: { t: "diff", path: "a.ts", hunks: [] } }, "a.ts (0 hunks)"],
    [{ kind: { t: "stack", dir: "column", collapsed: false, title: "T", children: [{ kind: { t: "text", value: "x" } }] } }, "T\nx"],
    [{ kind: { t: "custom", kind: "linear.issue", payload: { title: "Drops", id: "PAY-412", n: 2 } } }, "id PAY-412\nn 2\ntitle Drops"],
    [{ kind: { t: "custom", kind: "linear.issue", payload: { id: "x" }, fallback: { kind: { t: "text", value: "PAY-412" } } } }, "PAY-412"],
    [{ kind: { t: "chart", kind: "bars", title: "Flaky", unit: "x", labels: ["a", "b"], series: [{ label: "n", values: [7, 1.5] }] } }, "Flaky\nn: a 7x, b 1.5x"],
    [{ kind: { t: "chart", kind: "line", series: [{ label: "p95", values: [1, 2, 3] }], labels: ["x"] } }, "p95: x 1, 2, 3"],
    [{ kind: { t: "raster", w: 1, h: 1, cells: [0], alt: "a dot" } }, "a dot"],
    [{ kind: { t: "image", mime: "image/png", data: "", alt: "a picture" } }, "a picture"],
  ];
  for (const [s, want] of cases) it(`${s.kind.t}: ${JSON.stringify(want)}`, () => expect(textForm(s)).toBe(want));
});

const placed = (o: Partial<Placed> = {}): Placed => ({ id: "ci.pipeline", owner: "ext:ci-watch", placement: "pane.right", title: "CI · feat/retry", ...o });
const view = (o: Partial<Placed> = {}, surface: Surface | null = { kind: { t: "text", value: "✓ lint 0:42" } }): PlacedView => ({ node: "placed:ext:ci-watch:ci.pipeline", placed: placed(o), surface });
const draw = (s: Surface, w: number) => surfaceLines(s, {}, w, false);

describe("panes", () => {
  it("are 25% of the width and fold under 18 columns or a thread under 40", () => {
    expect(paneWidth(120)).toBe(30);
    expect(paneWidth(80)).toBe(20);
    expect(panesFold(120, 1)).toBe(false);
    expect(panesFold(80, 1)).toBe(false);
    expect(panesFold(80, 2)).toBe(false); // 80 − 2 × 20 leaves the thread its 40
    expect(panesFold(78, 2)).toBe(true);
    expect(panesFold(60, 1)).toBe(true);
    expect(panesFold(40, 1)).toBe(true);
  });

  it("head each surface with its title, ✕ and owner", () => {
    const rows = txt(paneLines([view()], 28, false, draw));
    expect(rows[0]).toMatch(/^CI · feat\/retry +✕$/);
    expect(rows[1]).toBe("ci-watch");
    expect(rows).toContain("✓ lint 0:42");
    for (const l of paneLines([view()], 28, false, draw)) expect(len(l)).toBeLessThanOrEqual(28);
  });

  it("several are tabs in arrival order: both titles, only the shown one drawn (decision 0124 §4)", () => {
    const two = [view(), view({ id: "two", title: "Second", owner: "agent" })];
    const first = txt(paneLines(two, 40, false, draw));
    expect(first[0]).toContain("Second");
    expect(first[0]!.indexOf("Second")).toBeGreaterThan(0);
    expect(first).toContain("ci-watch");
    expect(first).not.toContain("agent");
    const second = txt(paneLines(two, 40, false, draw, 1));
    expect(second).toContain("agent");
    expect(second).not.toContain("ci-watch");
  });

  it("draw loading with a spinner in the owner's name", () => {
    const rows = paneLines([view({ state: "loading" }, null)], 28, false, draw);
    expect(rows.some((l) => l[0]?.k === "spin")).toBe(true);
    expect(txt(rows).join("\n")).toContain("ci-watch starting");
  });

  it("draw stopped dimmed, with the fix", () => {
    const rows = paneLines([view({ state: "stopped" })], 28, false, draw);
    const text = txt(rows);
    expect(text).toContain("✗ ci-watch stopped");
    expect(text).toContain("  /ext restart ci-watch");
    const bodyRow = rows.find((l) => plain(l).includes("lint"))!;
    expect(bodyRow.every((s) => s.k !== "t" || s.cls === "dd" || s.text.trim() === "")).toBe(true);
    expect(txt(paneLines([view({ state: "stopped" })], 28, true, draw))).toContain("[error] ci-watch stopped");
  });

  it("take the sender's stored fallback for a custom they cannot draw, else the text form", () => {
    const custom: Surface = { kind: { t: "custom", kind: "ci.jobs", payload: { lint: "ok" } } };
    const fb: Surface = { kind: { t: "text", value: "lint ok (fallback)" } };
    expect(resolved(view({ fallback: fb }, custom))?.kind).toMatchObject({ fallback: fb });
    expect(txt(paneLines([view({ fallback: fb }, custom)], 28, false, draw)).join("\n")).toContain("lint ok (fallback)");
    expect(txt(paneLines([view({}, custom)], 28, false, draw)).join("\n")).toContain("lint ok");
  });
});

describe("the band", () => {
  it("draws one row each: owner in a fixed column, one row of body", () => {
    const rows = txt(bandLines([bandRow(view(), false, draw), bandRow(view({ owner: "ext:deploy-bot" }, { kind: { t: "progress", label: "staging deploy", done: 62, total: 100 } }), false, draw)], 80));
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatch(/^ci-watch {4}✓ lint 0:42/);
    expect(rows[1]).toMatch(/^deploy-bot {2}/);
  });

  it(`shows at most ${BAND_MAX} rows, then +N more`, () => {
    const rows = txt(bandLines(Array.from({ length: 5 }, () => bandRow(view(), false, draw)), 80));
    expect(rows).toHaveLength(BAND_MAX + 1);
    expect(rows.at(-1)).toBe("+2 more · /ui lists every placement");
  });

  it("draws nothing when nothing is placed", () => {
    expect(bandLines([], 80)).toEqual([]);
  });

  it("draws a chart row without its title", () => {
    const rows = txt(bandLines([bandRow(view({ owner: "agent" }, { kind: KINDS.sparkline! }), false, draw)], 80));
    expect(rows[0]).toMatch(/^agent {2} {2}p95 latency .* 210 ms$/);
  });

  it("marks a stopped row with the fix, and a loading one", () => {
    expect(txt(bandLines([bandRow(view({ state: "stopped" }), false, draw)], 80))[0]).toMatch(/✗ stopped · \/ext restart ci-watch$/);
    expect(txt(bandLines([bandRow(view({ state: "loading" }, null), false, draw)], 80))[0]).toContain("ci-watch starting");
  });

  it("folds a narrow pane into one row: ▸ and its title", () => {
    expect(txt(bandLines([foldedRow([view(), view()])], 40))[0]).toBe("ci-watch  ▸ CI · feat/retry · +1");
  });

  it("never draws past the width", () => {
    for (const w of [80, 40]) for (const l of bandLines([bandRow(view(), false, draw), foldedRow([view()])], w)) expect(len(l)).toBeLessThanOrEqual(w);
  });
});
