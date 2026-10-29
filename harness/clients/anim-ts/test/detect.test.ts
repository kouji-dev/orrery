import { EventEmitter } from "node:events";

import { describe, expect, it } from "vitest";

import { choose, parseReplies, probe, resolve } from "../src/index";

const none = (): string | undefined => undefined;
const env =
  (o: Record<string, string>) =>
  (k: string): string | undefined =>
    o[k];

describe("parseReplies", () => {
  it("reads Kitty ok and error as supported, other ids as not", () => {
    expect(parseReplies("\x1b_Gi=31;OK\x1b\\").kitty).toBe(true);
    expect(parseReplies("\x1b_Gi=31;ENOTSUPPORTED:x\x1b\\").kitty).toBe(true);
    expect(parseReplies("\x1b_Gi=99;OK\x1b\\").kitty).toBe(false);
  });
  it("reads the DA1 sixel bit", () => {
    expect(parseReplies("\x1b[?62;4;6;22c").da1).toEqual([62, 4, 6, 22]);
    expect(parseReplies("\x1b[?62;4;6c").sixel).toBe(true);
    expect(parseReplies("\x1b[?62;22c").sixel).toBe(false);
    expect(parseReplies("").sixel).toBe(false);
  });
  it("reads the cell and window sizes", () => {
    expect(parseReplies("\x1b[6;20;10t").cellPx).toEqual([10, 20]);
    expect(parseReplies("\x1b[4;800;1200t").windowPx).toEqual([1200, 800]);
    expect(parseReplies("\x1b[6;0;0t").cellPx).toBeUndefined();
  });
  it("reads XTVERSION and survives noise", () => {
    expect(parseReplies("\x1bP>|iTerm2 3.5.0\x1b\\").xtversion).toBe("iTerm2 3.5.0");
    const r = parseReplies("xx\x1b_Gi=31;OK\x1b\\\x1b[6;16;8t\x1b[?64;4c");
    expect([r.kitty, r.sixel, r.cellPx]).toEqual([true, true, [8, 16]]);
  });
});

describe("resolve", () => {
  it("prefers Kitty, then iTerm2, then Sixel; none when silent", () => {
    expect(resolve(none, parseReplies("\x1b_Gi=31;OK\x1b\\\x1b[?4c"), [80, 24]).protocol).toBe("kitty");
    expect(resolve(none, parseReplies("\x1b[?4c"), [80, 24]).protocol).toBe("sixel");
    expect(resolve(env({ TERM_PROGRAM: "iTerm.app" }), parseReplies(""), [80, 24]).protocol).toBe("iterm2");
    expect(resolve(none, parseReplies(""), [80, 24]).protocol).toBeNull();
  });
  it("takes the cell size from the reply, the window, or the default", () => {
    expect(resolve(none, parseReplies("\x1b[6;20;10t"), [80, 24]).cellPx).toEqual([10, 20]);
    expect(resolve(none, parseReplies("\x1b[4;480;800t"), [80, 24]).cellPx).toEqual([10, 20]);
    expect(resolve(none, parseReplies(""), [80, 24]).cellPx).toEqual([8, 16]);
  });
  it("lets ORRERY_GRAPHICS win, and ignores a bogus value", () => {
    const kitty = parseReplies("\x1b_Gi=31;OK\x1b\\");
    expect(resolve(env({ ORRERY_GRAPHICS: "sixel" }), kitty, [80, 24]).protocol).toBe("sixel");
    expect(resolve(env({ ORRERY_GRAPHICS: "none" }), kitty, [80, 24]).protocol).toBeNull();
    expect(resolve(env({ ORRERY_GRAPHICS: "KITTY" }), parseReplies(""), [80, 24]).protocol).toBe("kitty");
    expect(resolve(env({ ORRERY_GRAPHICS: "bogus" }), kitty, [80, 24]).protocol).toBe("kitty");
  });
});

class Input extends EventEmitter {
  raw: boolean[] = [];
  setRawMode(b: boolean): this {
    this.raw.push(b);
    return this;
  }
  resume(): this {
    return this;
  }
  pause(): this {
    return this;
  }
}

describe("probe", () => {
  it("writes the queries, stops at the DA1 reply and restores raw mode", async () => {
    const input = new Input();
    const out: string[] = [];
    const p = probe({ input: input as never, write: (s) => out.push(s), env: none, grid: [80, 24] });
    input.emit("data", Buffer.from("\x1b[6;16;8t"));
    input.emit("data", Buffer.from("\x1b[?62;4c"));
    const caps = await p;
    expect(caps).toEqual({ protocol: "sixel", cellPx: [8, 16] });
    expect(out.join("")).toMatch(/^\x1b_Gi=31/);
    expect(out.join("")).toContain("\x1b[16t");
    expect(out.join("").endsWith("\x1b[c")).toBe(true);
    expect(input.raw).toEqual([true, false]);
    expect(input.listenerCount("data")).toBe(0);
  });

  it("gives up after the deadline: a silent terminal has no protocol", async () => {
    const t0 = Date.now();
    const caps = await probe({ input: new Input() as never, write: () => {}, env: none, grid: [80, 24], timeoutMs: 40 });
    expect(caps.protocol).toBeNull();
    expect(Date.now() - t0).toBeLessThan(500);
  });

  it("writes nothing with ORRERY_GRAPHICS=none", async () => {
    const out: string[] = [];
    const caps = await probe({
      input: new Input() as never,
      write: (s) => out.push(s),
      env: env({ ORRERY_GRAPHICS: "none" }),
      grid: [80, 24],
    });
    expect(out).toEqual([]);
    expect(caps.protocol).toBeNull();
  });
});

describe("choose", () => {
  it("is the mode table", () => {
    expect(choose("kitty", true, false)).toEqual({ mode: "image", protocol: "kitty" });
    expect(choose("sixel", false, false)).toEqual({ mode: "image", protocol: "sixel" });
    expect(choose("iterm2", true, true)).toEqual({ mode: "glyphs" });
    expect(choose(null, true, false)).toEqual({ mode: "pixel" });
    expect(choose(null, false, false)).toEqual({ mode: "glyphs" });
    expect(choose(null, true, true)).toEqual({ mode: "glyphs" });
  });
});
