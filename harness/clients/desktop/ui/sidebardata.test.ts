// The sidebar's sections with no drawing, under node: `node --test harness/clients/desktop/ui/sidebardata.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { heights, places, wanted, type Ask } from "./sidebardata.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const KEEP = 116;
const top: Ask = { key: "backlog:list", at: "top", folded: false };
const bottom: Ask = { key: "prs:list", at: "bottom", height: "140px", folded: false };

test("Sidebar sections: %, px and the default height", () => {
  eq([wanted("30%", 560), wanted("240px", 560), wanted(undefined, 560), wanted("tall", 560), wanted("25%", 561)], [168, 240, 140, 140, 140], "wanted: %, px, the default");
});

test("Sidebar sections: heights open, folded, none, and the equal cut over the three-row floor", () => {
  eq(heights(560, [], KEEP), [], "no section");
  eq(heights(560, [top, bottom], KEEP), [140, 140], "both open: their own heights (board 01)");
  eq(heights(560, [{ ...top, folded: true }, { ...bottom, folded: true }], KEEP), [0, 0], "folded: the header only (board 02)");
  // 320 tall: 320 - 116 - 2 * 29 = 146 for 80 + 140 asked: each cut by the same share, whole points.
  const short = heights(320, [top, bottom], KEEP);
  eq(short, [53, 92], "a short window: the same share each (board 04)");
  eq(short[0] + short[1] <= 146 && 320 - short[0] - short[1] - 58 >= KEEP, true, "the folders keep three rows");
  eq(heights(100, [top], KEEP), [0], "no room at all: nothing, never below zero");
  const tall = heights(320, [top, bottom], 28 + 4 + 3 * 44);
  eq([tall, 320 - tall[0] - tall[1] - 58 >= 164], [[35, 62], true], "a described folder: two-line rows, three of them kept");
});

test("Sidebar sections: where each view goes", () => {
  eq(places(32, 560, 251, [top, bottom], [140, 140]), [
    { key: "backlog:list", x: 0, y: 60, w: 251, h: 140 },
    { key: "prs:list", x: 0, y: 452, w: 251, h: 140 },
  ], "under its header at the top; at the very bottom");
  const two: Ask[] = [top, { key: "machines:list", at: "top", folded: true }, { key: "notes:list", at: "top", height: "50px", folded: false }];
  eq(places(32, 560, 251, two, [112, 0, 50]).map((p) => [p.key, p.y]), [["backlog:list", 60], ["notes:list", 32 + 29 + 112 + 29 + 28]], "stacked in order, a folded one's header only (board 03)");
});
