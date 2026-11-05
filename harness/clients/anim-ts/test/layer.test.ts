import { describe, expect, it } from "vitest";

import { type Box, ImageLayer, type LayerOpts, backgroundOf, flatten, kitty, rasterize, sixel, spriteImage, svgFor } from "../src/index";
import { mark, toy } from "./def";

const box = (o: Partial<Box> = {}): Box => ({ def: toy, theme: "graphite", state: "spin", col: 5, row: 2, w: 3, h: 1, ...o });
const cellPx = { w: 4, h: 6 };

function layer(protocol: LayerOpts["protocol"], extra: Partial<LayerOpts> = {}) {
  const writes: string[] = [];
  const l = new ImageLayer({
    write: (s) => (writes.push(s), true),
    protocol,
    cellPx,
    screen: () => ({ cols: 80, rows: 24 }),
    ...extra,
  });
  return { l, writes };
}

describe("ImageLayer", () => {
  it("writes save, move, image, restore inside a sync bracket", () => {
    const { l, writes } = layer("sixel");
    l.boxes = [box()];
    l.draw(0);
    expect(writes).toHaveLength(1);
    expect(writes[0]!.startsWith("\x1b[?2026h\x1b7\x1b[3;6H\x1bP")).toBe(true);
    expect(writes[0]!.endsWith("\x1b\\\x1b8\x1b[?2026l")).toBe(true);
    l.boxes = [];
    l.draw(0);
    expect(writes).toHaveLength(1);
  });

  it("rasterises at the box's pixel size and caches the encoded frame", () => {
    const { l, writes } = layer("sixel");
    l.boxes = [box()];
    l.draw(0);
    l.draw(0);
    expect(writes[0]).toContain('"1;1;12;6');
    expect(writes[1]).toBe(writes[0]);
    expect(l.cached).toBe(1);
  });

  it("plays the clock: another frame, another image", () => {
    const { l, writes } = layer("sixel");
    l.boxes = [box()];
    l.draw(0);
    l.draw(500);
    expect(writes[1]).not.toBe(writes[0]);
  });

  it("skips a box that is not fully on the screen", () => {
    const { l, writes } = layer("sixel");
    l.boxes = [box({ row: 23, h: 2 }), box({ col: 79, w: 3 }), box({ row: -1 })];
    l.draw(0);
    expect(writes).toEqual([]);
  });

  it("deletes a Kitty placement whose box is gone, and all on clear", () => {
    const { l, writes } = layer("kitty");
    l.boxes = [box(), box({ col: 20 })];
    l.draw(0);
    expect(writes[0]).toContain("a=T,f=100,i=1,p=1");
    expect(writes[0]).toContain("i=2,p=1");
    l.boxes = [box()];
    l.draw(0);
    expect(writes[1]).toContain("a=d,d=I,i=2");
    l.clear();
    expect(writes[2]).toContain("a=d,d=A");
  });

  it("redraws after the host's writes and not after its own; its clock runs only while a box is visible", async () => {
    const inner: string[] = [];
    const stream = { write: (s: string): boolean => (inner.push(s), true) };
    const l = new ImageLayer({
      write: (s) => stream.write(s),
      protocol: "kitty",
      cellPx,
      screen: () => ({ cols: 80, rows: 24 }),
      fps: 100,
    });
    expect(l.ticking).toBe(false);
    const off = l.install(stream as never);
    l.boxes = [box({ w: 2 })];
    expect(l.ticking).toBe(true);
    stream.write("ink frame");
    await new Promise((r) => setTimeout(r, 40));
    expect(inner.filter((s) => s.includes("a=T")).length).toBeGreaterThan(0);
    l.boxes = [];
    expect(l.ticking).toBe(false);
    await new Promise((r) => setTimeout(r, 20));
    const n = inner.length;
    await new Promise((r) => setTimeout(r, 40));
    expect(inner.length).toBe(n);
    off();
  });

  it("draws nothing once uninstalled, even if a redraw was already queued", async () => {
    const inner: string[] = [];
    const stream = { write: (s: string): boolean => (inner.push(s), true) };
    const l = new ImageLayer({ write: (s) => stream.write(s), protocol: "kitty", cellPx, screen: () => ({ cols: 80, rows: 24 }) });
    l.boxes = [box({ w: 2 })];
    const off = l.install(stream as never);
    stream.write("ink frame");
    off();
    await new Promise((r) => setTimeout(r, 20));
    expect(inner.filter((s) => s.includes("a=T"))).toEqual([]);
    expect(inner[inner.length - 1]).toContain("a=d,d=A");
  });

  it("reports a rasteriser failure once and draws nothing for that box", () => {
    const errors: unknown[] = [];
    const bad = { ...toy, template: "<nope" };
    const { l, writes } = layer("sixel", { onError: (e) => errors.push(e) });
    l.boxes = [box({ def: bad })];
    l.draw(0);
    l.draw(0);
    expect(writes).toEqual([]);
    expect(errors).toHaveLength(1);
  });

  it("plays the pixel frames in a taller box, on their clock", () => {
    const { l, writes } = layer("kitty", { cellPx: { w: 10, h: 20 } });
    l.boxes = [box({ def: mark, state: "thinking", w: 16, h: 8 })];
    l.draw(0);
    expect(writes[0]).toContain(kitty(spriteImage(mark, "graphite", "thinking", 0, 160, 160)!, 1, 16, 8));
    writes.length = 0;
    l.draw(200); // past pixel frame 0 at 175 ms
    expect(writes[0]).toContain(kitty(spriteImage(mark, "graphite", "thinking", 1, 160, 160)!, 1, 16, 8));
  });

  it("draws a one-row box as the vector at four times its size, sized by what is displayed", () => {
    const { l, writes } = layer("kitty", { cellPx: { w: 10, h: 20 } });
    l.boxes = [box({ def: mark, state: "thinking", w: 2, h: 1 })];
    l.draw(100); // the vector's frame 1, at 12 fps
    const svg = svgFor(mark, "graphite", "thinking", 1, 20);
    expect(writes[0]).toContain(kitty(rasterize(svg, 80, 80), 1, 2, 1));
  });

  it("draws the banner's picture from the fine frames, 4 px squares on an 8 px cell", () => {
    const { l, writes } = layer("kitty", { cellPx: { w: 8, h: 16 } });
    l.boxes = [box({ def: mark, state: "static", w: 16, h: 8 })];
    l.draw(0);
    expect(writes[0]).toContain(kitty(spriteImage(mark, "graphite", "static", 0, 128, 128)!, 1, 16, 8));
    expect(mark.pixelFine!.size).toBe(32);
  });

  it("draws a banner from an older host's coarse frames", () => {
    const old = { ...mark, pixelFine: undefined };
    const { l, writes } = layer("kitty", { cellPx: { w: 8, h: 16 } });
    l.boxes = [box({ def: old, state: "static", w: 16, h: 8 })];
    l.draw(0);
    expect(writes[0]).toContain(kitty(spriteImage(old, "graphite", "static", 0, 128, 128)!, 1, 16, 8));
  });

  it("draws a one-row box in native pixels on Sixel, which cannot scale", () => {
    const { l, writes } = layer("sixel", { cellPx: { w: 10, h: 20 } });
    l.boxes = [box({ def: mark, state: "thinking", w: 2, h: 1 })];
    l.draw(0);
    expect(writes[0]).toContain(sixel(flatten(rasterize(svgFor(mark, "graphite", "thinking", 0, 20), 20, 20), backgroundOf("graphite"))));
  });

  it("draws the real mark in the banner box", () => {
    const { l, writes } = layer("sixel", { cellPx: { w: 10, h: 20 } });
    l.boxes = [box({ def: mark, state: "thinking", w: 16, h: 8 })];
    l.draw(0);
    // The pixel frames at 16 x 8 cells of 10 x 20: a real picture, in its raster size.
    expect(writes[0]).toContain('"1;1;160;160');
  });
});
