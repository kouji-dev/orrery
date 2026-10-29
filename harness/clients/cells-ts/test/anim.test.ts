import { describe, expect, it } from "vitest";

import { golden, px, render, type Item } from "../src/index";

const banner = (state: string): Item[] =>
  render("banner", { harness: "h", version: "1", path: "~/p", branch: "main", trusted: true, model: "m", provider: "p", state }, 80, false);

describe("the mark names an animation and a state (decision 0043)", () => {
  it("px() is the orrery mark in a state", () => {
    expect(px("idle")).toEqual({ k: "px", anim: "orrery", state: "idle" });
  });

  it("the banner's block carries { anim, state } and the element's box", () => {
    const items = banner("loading");
    const first = items[0]!;
    expect(first.k).toBe("blk");
    if (first.k !== "blk") return;
    expect(first.blk.fill).toEqual({ k: "pixel", anim: "orrery", state: "loading" });
    expect([first.blk.w, first.blk.h]).toEqual([17, 8]);
    const row = golden.rows(items, 80)[0] as unknown as { blk: unknown };
    expect(row.blk).toEqual({ w: 17, h: 8, state: "loading", kind: "pixel", anim: "orrery" });
  });

  it("the status mark is two cells naming the animation", () => {
    const items = render("status", { state: "thinking", title: "T", elapsed: "1s", detail: "d" }, 80, false);
    const first = items[0]!;
    expect(first.k).toBe("line");
    if (first.k !== "line") return;
    expect(first.line[0]).toEqual({ k: "px", anim: "orrery", state: "thinking" });
  });
});
