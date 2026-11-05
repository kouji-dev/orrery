import { inflateSync } from "node:zlib";

import { describe, expect, it } from "vitest";

import { type Rgba, atCell, backgroundOf, flatten, iterm2, kitty, kittyDelete, pngOf, rasterize, sixel, svgFor } from "../src/index";
import { mark } from "./def";

describe("flatten", () => {
  it("blends an edge pixel onto the background and leaves a clear one clear", () => {
    const img: Rgba = { w: 3, h: 1, data: Uint8Array.from([255, 255, 255, 128, 10, 20, 30, 255, 9, 9, 9, 0]) };
    const { data } = flatten(img, [0, 0, 0]);
    expect([...data.slice(0, 4)]).toEqual([128, 128, 128, 255]);
    expect([...data.slice(4, 8)]).toEqual([10, 20, 30, 255]);
    expect(data[11]).toBe(0);
  });

  it("makes a faint edge a Sixel used to drop into a colour it draws", () => {
    const faint: Rgba = { w: 1, h: 1, data: Uint8Array.from([255, 255, 255, 51]) };
    expect(sixel(faint)).not.toContain("#0;2;");
    expect(sixel(flatten(faint, [0, 0, 0]))).toContain("#0;2;20;20;20");
  });

  it("knows each theme's background", () => {
    expect(backgroundOf("paper")).toEqual([0xf2, 0xf2, 0xf2]);
    expect(backgroundOf("graphite")).toEqual([0x12, 0x13, 0x15]);
  });
});

const solid = (w: number, h: number, px: number[]): Rgba => ({
  w,
  h,
  data: Uint8Array.from(Array.from({ length: w * h }, () => px).flat()),
});

const SQUARE = (extra: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#ff0000" ${extra}/></svg>`;

describe("rasterize", () => {
  it("renders the mark at the asked size, with straight alpha", () => {
    const img = rasterize(svgFor(mark, "graphite", "idle", 0, 150), 150, 160);
    expect([img.w, img.h, img.data.length]).toEqual([150, 160, 150 * 160 * 4]);
    expect(img.data.some((v, i) => i % 4 === 3 && v > 0)).toBe(true);
    const half = rasterize(SQUARE('fill-opacity="0.5"'), 4, 4);
    expect([...half.data.slice(0, 4)]).toEqual([255, 0, 0, 128]);
  });

  it("letterboxes: a square in a wide box leaves the sides clear", () => {
    const img = rasterize(SQUARE(""), 40, 20);
    expect(img.data[3]).toBe(0);
    expect(img.data[(10 * 40 + 20) * 4 + 3]).toBe(255);
  });

  it("throws on a malformed svg", () => {
    expect(() => rasterize("<nope", 10, 10)).toThrow();
  });
});

describe("pngOf", () => {
  it("is a valid PNG of the pixels", () => {
    const png = pngOf(solid(3, 2, [1, 2, 3, 255]));
    expect(png.subarray(0, 8).toString("hex")).toBe("89504e470d0a1a0a");
    expect(png.readUInt32BE(16)).toBe(3);
    expect(png.readUInt32BE(20)).toBe(2);
    const idat = png.indexOf("IDAT");
    const len = png.readUInt32BE(idat - 4);
    const raw = inflateSync(png.subarray(idat + 4, idat + 4 + len));
    expect([...raw.subarray(0, 4)]).toEqual([0, 1, 2, 3]);
  });
});

describe("sixel", () => {
  it("has the DCS header with a transparent background and the string terminator", () => {
    const s = sixel(solid(4, 12, [255, 0, 0, 255]));
    expect(s.startsWith("\x1bP0;1;0q")).toBe(true);
    expect(s.endsWith("\x1b\\")).toBe(true);
    expect(s).toContain('"1;1;4;12');
    expect(s.match(/-/g)).toHaveLength(2);
  });

  it("defines no colour for an empty image and at most 256 for a rich one", () => {
    expect(sixel(solid(3, 6, [0, 0, 0, 0]))).not.toContain(";2;");
    const img = rasterize(svgFor(mark, "graphite", "thinking", 5, 150), 150, 160);
    const s = sixel(img);
    expect(s.match(/#\d+;2;/g)!.length).toBeLessThanOrEqual(256);
    expect(s.length).toBeGreaterThan(500);
  });

  it("keeps the palette close to the picture: a flat colour survives to a percent", () => {
    // 38,192,239 -> 15%,75%,94%
    expect(sixel(solid(2, 6, [38, 192, 239, 255]))).toContain("#0;2;15;75;94");
  });

  it("leaves transparent pixels unset", () => {
    const img = solid(2, 6, [0, 0, 0, 0]);
    img.data.set([255, 255, 255, 255], 0);
    expect(sixel(img).split("q")[1]).toMatch(/#0@\?/);
  });
});

describe("kitty", () => {
  it("chunks at 4096 with m flags, a placement id and the cell box", () => {
    let seed = 1;
    const noisy = { w: 64, h: 64, data: Uint8Array.from({ length: 64 * 64 * 4 }, () => ((seed = (seed * 1103515245 + 12345) >>> 0) >>> 16) & 255) };
    const s = kitty(noisy, 7, 15, 8);
    const parts = s.split("\x1b\\").filter(Boolean);
    expect(parts.length).toBeGreaterThan(2);
    expect(parts[0]!.startsWith("\x1b_Ga=T,f=100,i=7,p=1,c=15,r=8,C=1,q=2,m=1;")).toBe(true);
    for (const p of parts) expect(p.split(";")[1]!.length).toBeLessThanOrEqual(4096);
    expect(parts[parts.length - 1]).toMatch(/^\x1b_Gm=0/);
    for (const p of parts.slice(0, -1)) expect(p).toMatch(/m=1/);
  });
  it("deletes by id", () => {
    expect(kittyDelete(9)).toBe("\x1b_Ga=d,d=I,i=9,q=2\x1b\\");
  });
});

describe("iterm2 and positioning", () => {
  it("is an OSC 1337 inline file sized in cells", () => {
    const s = iterm2(solid(4, 4, [9, 9, 9, 255]), 15, 8);
    expect(s.startsWith("\x1b]1337;File=inline=1;size=")).toBe(true);
    expect(s).toContain("width=15;height=8;preserveAspectRatio=0:iVBOR");
    expect(s.endsWith("\x07")).toBe(true);
  });
  it("saves and restores the cursor around a write", () => {
    expect(atCell(2, 3, "X")).toBe("\x1b7\x1b[4;3HX\x1b8");
  });
});
