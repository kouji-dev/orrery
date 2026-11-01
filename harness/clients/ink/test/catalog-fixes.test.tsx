/**
 * Plan 42 audit, the drawing fixes Ink shares with `cells`' `catalog.rs`
 * (whose unit tests hold the same cases): a stat change's direction, flat
 * span wrapping, an unwrapped row cut at its last child, local stream times,
 * a component's band rows, a form `pattern` through `@getorrery/bind`, and an
 * `image` as a picture only where the terminal shows its type.
 */

import { describe, expect, it } from "vitest";

import { plain, t } from "@getorrery/cells";

import * as catalog from "../src/catalog.js";
import { IMAGE_MARK, findPictures, imageLines, showPictures } from "../src/picture.js";
import { componentBand } from "../src/screen.js";

const rows = (n: unknown, w: number, m = false) => catalog.draw(n as catalog.Node, {}, false, w, m).map((l) => plain(l).trimEnd());

describe("drawing fixes", () => {
  it("a stat change carries its direction without colour", () => {
    const stat = (change: string) => ({ type: "stat", label: "p95", value: "1 s", change });
    expect(rows(stat("+12%"), 40, true)[1]).toBe("1 s ▲ +12%");
    expect(rows(stat("−41s"), 40, true)[1]).toBe("1 s ▼ −41s");
    expect(rows(stat("±0%"), 40, true)[1]).toBe("1 s ±0%");
    expect(catalog.trend("+0.0")).toBe("");
  });

  it("wrapped span text starts at the left edge", () => {
    const r = rows({ type: "text", spans: [{ text: "e2e is running and the next words wrap" }] }, 20);
    expect(r.length).toBeGreaterThan(1);
    for (const l of r.slice(1)) expect(l.startsWith(" ")).toBe(false);
  });

  it("an unwrapped row cuts only its last child", () => {
    const row = { type: "row", children: [{ type: "badge", text: "passed", tone: "success" }, { type: "badge", text: "failing", tone: "error" }, { type: "badge", text: "skipped" }] };
    expect(rows(row, 24)).toEqual(["✓ passed  ✗ failing  · …"]);
  });

  it("stream times are local (UTC under test)", () => {
    const s = { type: "stream", id: "log", lines: [{ text: "up", ts: 1_761_900_000_000 }] };
    expect(rows(s, 40)[0]).toBe("08:40:00 up");
  });

  it("a form's pattern is checked by the binder, and a bad one shows its fix", () => {
    const f = { type: "form", key: "f", action: "go", fields: [{ name: "tag", label: "Tag", kind: { t: "text" }, required: false, pattern: "(" }] };
    const v: catalog.View = { values: { "f/tag": "x" } };
    catalog.enter(f as catalog.Node, v);
    expect(catalog.key(f as catalog.Node, v, "submit")).toEqual({ k: "moved" });
    expect(v.errors?.["f/tag"]).toMatch(/fix `pattern`/);
  });
});

describe("a component in the band", () => {
  it("shows its first 3 rows, then +N more", () => {
    const body = Array.from({ length: 5 }, (_, i) => [t(`row ${i}`, "i")]);
    const r = componentBand("CI", () => [[], ...body, []], 40).map((l) => plain(l));
    expect(r).toEqual(["CI  row 0", "    row 1", "    row 2", "    +2 more"]);
  });
});

describe("an image", () => {
  const img = { t: "image" as const, mime: "image/png", data: "iVBORw0KGgo=", alt: "the chart", title: "chart", w: 64, h: 32 };
  it("is its alt where the terminal shows no pictures", () => {
    showPictures(null);
    expect(imageLines(img, 40, false).map(plain).join("\n")).toContain("the chart");
  });
  it("is a box with its marker under Kitty, and found on screen", () => {
    showPictures("kitty");
    const l = imageLines(img, 40, false);
    expect(l).toHaveLength(3);
    expect(l[0]![0]).toMatchObject({ k: "t", text: "" });
    expect((l[0]![0] as { cls: string }).cls.startsWith(`${IMAGE_MARK}8x2:`)).toBe(true);
    expect(findPictures(l, 40)).toMatchObject([{ col: 0, row: 0, cols: 8, rows: 2 }]);
    expect(imageLines(img, 40, true).map(plain).join("\n"), "mono draws the alt").toContain("the chart");
    expect(imageLines({ ...img, mime: "image/jpeg" }, 40, false).map(plain).join("\n"), "Kitty takes PNG only").toContain("the chart");
    showPictures(null);
  });
});
