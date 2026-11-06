/**
 * The mark (decision 0043, plan 38): the banner's logo and the status' two
 * cells, drawn from the host's definition through `@getorrery/anim`: an image
 * layer over reserved cells, the pixel sprite, or the glyph.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { render } from "ink-testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { ImageLayer } from "@getorrery/anim";
import { type Line, t } from "@getorrery/cells";
import { type Frame, SurfaceStore } from "@getorrery/client";
import type { AnimDef } from "@getorrery/protocol";

import { Row, frameKey } from "../src/paint.js";
import { type Anims, boxWidth, findBoxes, markCells, parseMarker, setGraphics } from "../src/mark.js";
import { Screen } from "../src/screen.js";

const here = dirname(fileURLToPath(import.meta.url));
const mark: AnimDef = JSON.parse(
  readFileSync(join(here, "../../../core/crates/orrery-client-host/assets/orrery.anim.json"), "utf8"),
);
const anims: Anims = { orrery: mark };

const none = { protocol: null, cell: { w: 10, h: 20 } } as const;
afterEach(() => setGraphics(none));

const block = (state: string, rows = 8, from = 0, to = rows): Line[] =>
  Array.from({ length: to - from }, (_, i) => [t("  ", ""), t(" ".repeat(17), `pixel:orrery:${state}:${from + i}:${rows}`), t("facts", "")]);

describe("the marker", () => {
  it("names the animation, the state, the row and the block's height", () => {
    expect(parseMarker("pixel:orrery:thinking:3:8")).toEqual({ anim: "orrery", state: "thinking", row: 3, rows: 8 });
    expect(parseMarker("ac")).toBeNull();
  });

  it("is what the screen puts where the banner's logo goes", () => {
    const store = new SurfaceStore();
    const frames = [
      {
        seq: 1,
        type: "STATE_SNAPSHOT",
        snapshot: {
          ui: {
            root: "r",
            nodes: {
              r: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
              banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "m" },
              thread: { type: "thread" },
              input: { type: "input", placeholder: "x", mode: "prompt", commands: [] },
              footer: { type: "footer", children: ["status"] },
              status: { type: "status", state: "idle", title: "ready" },
            },
          },
        },
      },
    ];
    for (const f of frames) store.apply(f as unknown as Frame);
    const s = new Screen(store, "graphite");
    s.sync();
    const rows = s.draw(100, 30);
    const markers = rows.flatMap((l) => l.flatMap((x) => (x.k === "t" && x.cls.startsWith("pixel:") ? [x.cls] : [])));
    expect(markers).toHaveLength(8);
    // At rest the banner is the logo, in brand colours, not the status line's grey `idle`.
    markers.forEach((m, r) => expect(m).toBe(`pixel:orrery:static:${r}:8`));
  });
});

describe("the boxes an image is drawn over", () => {
  it("finds the banner block (the sprite's width, not the margin) and the status mark", () => {
    const rows = [...block("idle"), [t("x", "")], [t("ab ", ""), { k: "px" as const, anim: "orrery", state: "thinking" }]];
    const boxes = findBoxes(rows, 100, anims, "graphite");
    expect(boxes.map(({ def: _d, ...b }) => b)).toEqual([
      { theme: "graphite", state: "idle", col: 2, row: 0, w: 16, h: 8 },
      { theme: "graphite", state: "thinking", col: 3, row: 9, w: 2, h: 1 },
    ]);
  });

  it("skips a banner block the viewport cuts, top or bottom", () => {
    expect(findBoxes(block("idle", 8, 3, 8), 100, anims, "graphite")).toEqual([]);
    expect(findBoxes(block("idle", 8, 0, 5), 100, anims, "graphite")).toEqual([]);
  });

  it("has none without the definition, and takes the paper theme on paper", () => {
    expect(findBoxes(block("idle"), 100, undefined, "graphite")).toEqual([]);
    expect(findBoxes(block("idle"), 100, anims, "paper")[0]!.theme).toBe("paper");
  });

  it("has none where the width cuts the box off", () => {
    expect(boxWidth(mark, 17)).toBe(16);
    expect(findBoxes(block("idle"), 8, anims, "graphite")[0]!.w).toBeLessThan(16);
  });
});

describe("the pixel path", () => {
  it("draws the banner's rows from the definition: half blocks, 17 wide", () => {
    const rows = Array.from({ length: 8 }, (_, r) => markCells(anims, "graphite", "orrery", "idle", 0, r, 17, 8));
    expect(rows.every((r) => r.length === 17)).toBe(true);
    const glyphs = new Set(rows.flat().map((c) => c.ch));
    expect([...glyphs].every((g) => g === " " || g === "▀" || g === "▄")).toBe(true);
    expect(rows.flat().some((c) => c.ch === "▀" && c.fg !== undefined && c.bg !== undefined)).toBe(true);
    expect(rows.every((r) => r[15]!.ch === " " && r[16]!.ch === " ")).toBe(true);
  });

  it("draws the status mark as one dot that grows and shrinks, not braille (decision 0121)", () => {
    const cells = markCells(anims, "graphite", "orrery", "idle", 0, 0, 2, 1);
    expect(cells.map((c) => c.ch)).toEqual(["◉", " "]);
    const seen = [0, 140, 280, 420, 560, 700].map((ms) => markCells(anims, "graphite", "orrery", "thinking", ms, 0, 2, 1)[0]!.ch);
    expect(seen).toEqual(["·", "•", "●", "◉", "●", "•"]);
  });

  it("animates on the clock, and the paper frames differ", () => {
    const at = (ms: number) => JSON.stringify(markCells(anims, "graphite", "orrery", "executing", ms, 3, 17, 8));
    expect(at(0)).not.toBe(at(500));
    const paper = markCells(anims, "paper", "orrery", "idle", 0, 3, 17, 8);
    expect(JSON.stringify(paper)).not.toBe(JSON.stringify(markCells(anims, "graphite", "orrery", "idle", 0, 3, 17, 8)));
  });

  it("paints through Ink as truecolor half blocks", () => {
    const ui = render(<>{block("idle").map((l, i) => <Row key={i} line={l} w={80} kind="graphite" now={0} anims={anims} />)}</>);
    expect(ui.lastFrame()).toContain("▀");
    ui.unmount();
  });
});

describe("the image path", () => {
  it("reserves the box as blank cells for the layer to draw over, and its frame key does not move", () => {
    setGraphics({ protocol: "sixel", cell: { w: 10, h: 20 } });
    const ui = render(<>{block("idle").map((l, i) => <Row key={i} line={l} w={80} kind="graphite" now={0} anims={anims} />)}</>);
    const frame = ui.lastFrame() ?? "";
    expect(frame).not.toMatch(/[▀▄]/);
    expect(frame).toContain("facts");
    ui.unmount();
    const keys = [0, 300, 600, 900].map((now) => frameKey(block("thinking"), 80, "graphite", now, anims));
    expect(new Set(keys).size).toBe(1);
  });

  it("is mono's glyph, not an image, in mono", () => {
    setGraphics({ protocol: "kitty", cell: { w: 10, h: 20 } });
    const rows = Array.from({ length: 8 }, (_, r) => markCells(anims, "mono", "orrery", "idle", 0, r, 17, 8));
    expect(rows.flat().filter((c) => c.ch !== " ")).toHaveLength(1);
  });

  it("draws the banner box through the layer at the cell size it was told", () => {
    const writes: string[] = [];
    const layer = new ImageLayer({
      write: (s) => (writes.push(s), true),
      protocol: "sixel",
      cellPx: { w: 10, h: 20 },
      screen: () => ({ cols: 100, rows: 30 }),
    });
    layer.boxes = findBoxes(block("thinking"), 100, anims, "graphite");
    layer.draw(0);
    expect(writes[0]).toContain('"1;1;160;160');
    expect(writes[0]!.startsWith("\x1b[?2026h\x1b7\x1b[1;3H\x1bP")).toBe(true);
  });
});

describe("the glyph path", () => {
  it("draws the state's glyph in the middle of the box without truecolor", () => {
    const rows = Array.from({ length: 8 }, (_, r) => markCells(anims, "ansi-16", "orrery", "error", 0, r, 17, 8));
    const lit = rows.flatMap((r, i) => r.flatMap((c, j) => (c.ch !== " " ? [[i, j, c.ch]] : [])));
    expect(lit).toEqual([[3, 8, "◉"]]);
  });

  it("is the status' glyph in two cells", () => {
    const cells = markCells(anims, "ansi-16", "orrery", "idle", 0, 0, 2, 1);
    expect(cells.map((c) => c.ch)).toEqual(["◉", " "]);
  });
});

describe("a host that sent no definition", () => {
  it("leaves the box blank, in every mode", () => {
    for (const kind of ["graphite", "ansi-16", "mono"] as const) {
      expect(markCells(undefined, kind, "orrery", "idle", 0, 3, 17, 8).every((c) => c.ch === " ")).toBe(true);
    }
  });
});
