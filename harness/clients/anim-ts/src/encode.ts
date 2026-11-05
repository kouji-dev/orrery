/** Escape sequences that put an image in the terminal. */

import { deflateSync } from "node:zlib";

import type { Rgba } from "./raster.js";

const ESC = "\x1b";

// ── PNG ─────────────────────────────────────────────────────────────────────

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n += 1) {
    let c = n;
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf: Buffer): number {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type: string, body: Buffer): Buffer {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(body.length, 0);
  head.write(type, 4, "latin1");
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), body])), 0);
  return Buffer.concat([head, body, tail]);
}

/** A PNG of the pixels (iTerm2 and Kitty want a file format). */
export function pngOf(img: Rgba): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(img.w, 0);
  ihdr.writeUInt32BE(img.h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const stride = img.w * 4;
  const raw = Buffer.alloc((stride + 1) * img.h);
  for (let y = 0; y < img.h; y += 1) {
    raw[y * (stride + 1)] = 0; // filter: none
    raw.set(img.data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// ── Kitty and iTerm2 ────────────────────────────────────────────────────────

/**
 * Kitty graphics: a PNG in base64 chunks of at most 4096, `m=1` on every chunk
 * but the last. Image id and placement id are fixed, so a new frame replaces the
 * previous one in place. `cols` x `rows` is the cell box; `C=1` leaves the cursor.
 */
export function kitty(img: Rgba, id: number, cols: number, rows: number): string {
  const b64 = pngOf(img).toString("base64");
  let out = "";
  for (let i = 0; i < b64.length; i += 4096) {
    const more = i + 4096 < b64.length ? 1 : 0;
    const head = i === 0 ? `a=T,f=100,i=${id},p=1,c=${cols},r=${rows},C=1,q=2,m=${more}` : `m=${more},q=2`;
    out += `${ESC}_G${head};${b64.slice(i, i + 4096)}${ESC}\\`;
  }
  return out;
}

/** Delete the image and its placement (and free the data). */
export function kittyDelete(id: number): string {
  return `${ESC}_Ga=d,d=I,i=${id},q=2${ESC}\\`;
}

/** Delete every image this terminal screen holds. */
export function kittyDeleteAll(): string {
  return `${ESC}_Ga=d,d=A,q=2${ESC}\\`;
}

/** iTerm2 inline image (OSC 1337), sized in cells. */
export function iterm2(img: Rgba, cols: number, rows: number): string {
  const png = pngOf(img);
  return `${ESC}]1337;File=inline=1;size=${png.length};width=${cols};height=${rows};preserveAspectRatio=0:${png.toString("base64")}\x07`;
}

// ── Sixel ───────────────────────────────────────────────────────────────────

interface Bin {
  key: number; // 0xRRGGBB
  n: number;
}

/** Median cut over a colour histogram: `bins` split into at most `max` boxes. */
function medianCut(bins: Bin[], max: number): Bin[][] {
  const boxes: Bin[][] = [bins];
  const chan = (k: number, c: number): number => (k >> (16 - 8 * c)) & 0xff;
  while (boxes.length < max) {
    // Split the box with the most pixels that still has two colours.
    let at = -1;
    let most = 0;
    boxes.forEach((b, i) => {
      if (b.length < 2) return;
      const w = b.reduce((s, x) => s + x.n, 0);
      if (w > most) {
        most = w;
        at = i;
      }
    });
    if (at < 0) break;
    const box = boxes[at]!;
    let c = 0;
    let span = -1;
    for (let k = 0; k < 3; k += 1) {
      let lo = 255;
      let hi = 0;
      for (const x of box) {
        const v = chan(x.key, k);
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
      if (hi - lo > span) {
        span = hi - lo;
        c = k;
      }
    }
    box.sort((a, b) => chan(a.key, c) - chan(b.key, c));
    const total = box.reduce((s, x) => s + x.n, 0);
    let run = 0;
    let cut = 1;
    for (let i = 0; i < box.length - 1; i += 1) {
      run += box[i]!.n;
      cut = i + 1;
      if (run * 2 >= total) break;
    }
    boxes.splice(at, 1, box.slice(0, cut), box.slice(cut));
  }
  return boxes;
}

/**
 * The background a picture is flattened onto for a theme. Paper sets the
 * terminal's default background to this (decision 0017); graphite draws on the
 * terminal's own, which nothing asks for, so this is the theme's.
 */
export function backgroundOf(theme: string): [number, number, number] {
  return theme === "paper" ? [0xf2, 0xf2, 0xf2] : [0x12, 0x13, 0x15];
}

/**
 * `img` with its partly transparent pixels blended onto `bg`, for Sixel, whose
 * pixels are on or off. A fully transparent pixel stays so.
 */
export function flatten(img: Rgba, bg: [number, number, number]): Rgba {
  const data = img.data.slice();
  for (let p = 0; p < data.length; p += 4) {
    const a = data[p + 3]!;
    if (a === 0) continue;
    for (let c = 0; c < 3; c += 1) data[p + c] = Math.floor((data[p + c]! * a + bg[c]! * (255 - a) + 127) / 255);
    data[p + 3] = 255;
  }
  return { w: img.w, h: img.h, data };
}

/**
 * Sixel with at most 256 colours, picked from the picture by median cut (a
 * picture with fewer colours keeps them exactly). `P2=1`: pixels with alpha under
 * 128 are left unset, so the terminal's background shows through.
 */
export function sixel(img: Rgba): string {
  const { w, h, data } = img;
  const hist = new Map<number, number>();
  for (let i = 0; i < w * h; i += 1) {
    if (data[i * 4 + 3]! < 128) continue;
    const k = (data[i * 4]! << 16) | (data[i * 4 + 1]! << 8) | data[i * 4 + 2]!;
    hist.set(k, (hist.get(k) ?? 0) + 1);
  }
  const boxes = hist.size === 0 ? [] : medianCut([...hist].map(([key, n]) => ({ key, n })), 256);
  const index = new Map<number, number>();
  const palette: number[] = [];
  boxes.forEach((b, i) => {
    let r = 0;
    let g = 0;
    let bl = 0;
    let n = 0;
    for (const x of b) {
      r += ((x.key >> 16) & 0xff) * x.n;
      g += ((x.key >> 8) & 0xff) * x.n;
      bl += (x.key & 0xff) * x.n;
      n += x.n;
      index.set(x.key, i);
    }
    palette.push((Math.round(r / n) << 16) | (Math.round(g / n) << 8) | Math.round(bl / n));
  });
  const pct = (v: number): number => Math.round((v * 100) / 255);

  let out = `${ESC}P0;1;0q"1;1;${w};${h}`;
  palette.forEach((c, i) => {
    out += `#${i};2;${pct((c >> 16) & 0xff)};${pct((c >> 8) & 0xff)};${pct(c & 0xff)}`;
  });
  for (let y0 = 0; y0 < h; y0 += 6) {
    const rows = Math.min(6, h - y0);
    const lines = new Map<number, Uint8Array>();
    for (let r = 0; r < rows; r += 1) {
      for (let x = 0; x < w; x += 1) {
        const p = ((y0 + r) * w + x) * 4;
        if (data[p + 3]! < 128) continue;
        const c = index.get((data[p]! << 16) | (data[p + 1]! << 8) | data[p + 2]!)!;
        let line = lines.get(c);
        if (!line) lines.set(c, (line = new Uint8Array(w)));
        line[x] = line[x]! | (1 << r);
      }
    }
    let first = true;
    for (const [c, line] of lines) {
      if (!first) out += "$";
      first = false;
      out += `#${c}`;
      let i = 0;
      while (i < w) {
        const ch = String.fromCharCode(63 + line[i]!);
        let n = 1;
        while (i + n < w && line[i + n] === line[i]) n += 1;
        out += n > 3 ? `!${n}${ch}` : ch.repeat(n);
        i += n;
      }
    }
    out += "-";
  }
  return `${out}${ESC}\\`;
}

/**
 * Draw `seq` with its top-left at 0-based cell (`col`, `row`), leaving the
 * cursor where it was (DECSC / DECRC around the write).
 */
export function atCell(col: number, row: number, seq: string): string {
  return `${ESC}7${ESC}[${row + 1};${col + 1}H${seq}${ESC}8`;
}
