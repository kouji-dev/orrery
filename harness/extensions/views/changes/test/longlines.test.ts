import { describe, expect, it } from "vitest";
import { LONG_DIFF_LINE as FILES } from "../../files/views/files";
import { LONG_LINE as REVIEW } from "../../review/views/review";
import { hasLongLine, LONG_LINE } from "../views/changes";
import { cutPatch, cutTexts } from "../views/longlines";

/** A JSON of `n` records on one line; no two alike. */
const json = (n: number, seed = 1) => `[${Array.from({ length: n }, (_, i) => `{"id":${i * seed},"name":"user ${(i * 7919 * seed) % 100003}","active":${i % 3 === 0}}`).join(",")}]`;
const swap = (t: string, at: number, was: string, now: string) => {
  const i = t.indexOf(was, at);
  return t.slice(0, i) + now + t.slice(i + was.length);
};
const line = json(3000);
const LEFT = /… ([\d,]+) unchanged characters …/g;

describe("a long line, cut to what changed in it", () => {
  it("one word in it: the word with some text around it, and how much is on each side", () => {
    const now = swap(line, 90_000, '"name"', '"nom"');
    const at = line.indexOf('"name"', 90_000);
    const r = cutTexts(line, now);
    expect(r.old).toContain('"name":"user');
    expect(r.new).toContain('"nom":"user');
    expect(r.old.length).toBeLessThan(250);
    // What is cut is the same text on both sides, so it says the same.
    expect(r.old.match(LEFT)).toEqual(r.new.match(LEFT));
    const [before] = [...r.old.matchAll(LEFT)].map((m) => Number(m[1].replace(/,/g, "")));
    // `"n` is the same on both sides.
    expect(before).toBe(at + 2 - 60);
    expect(line.slice(before).startsWith(r.old.split("…")[2])).toBe(true);
  });

  it("several changes: each one, with what is between them counted", () => {
    let now = line;
    for (const at of [20_000, 60_000, 100_000]) now = swap(now, at, '"active"', '"on"');
    const r = cutTexts(line, now);
    expect(r.new.match(/"on"/g)).toHaveLength(3);
    expect(r.old.match(/"active"/g)!.length).toBeGreaterThanOrEqual(3);
    expect(r.new.match(LEFT)).toHaveLength(4);
    expect(r.old.match(LEFT)).toEqual(r.new.match(LEFT));
  });

  it("an insertion at the start and a change further on: the text between them is counted the same on both sides", () => {
    const r = cutTexts(line, `x${swap(line, 90_000, '"name"', '"nom"')}`);
    expect(r.old.match(LEFT)).toHaveLength(2);
    expect(r.old.match(LEFT)).toEqual(r.new.match(LEFT));
  });

  it("two changes close together are drawn as one place", () => {
    const now = swap(swap(line, 90_000, '"name"', '"nom"'), 90_000, '"active"', '"on"');
    expect(cutTexts(line, now).new).toMatch(/"nom".*"on"/);
    expect(cutTexts(line, now).new.match(LEFT)).toHaveLength(2);
  });

  it("an insertion, a removal, and a change at either end", () => {
    const long = "y".repeat(5000);
    const added = cutTexts(line, `${line.slice(0, 50_000)}${long}${line.slice(50_000)}`);
    expect(added.new).toMatch(/y… 4,640 characters with changes …y/);
    expect(added.old).not.toContain("with changes");
    expect(added.old).not.toBe(added.new);
    expect(cutTexts(line, `${line},`)).toEqual({ old: expect.stringMatching(/^… [\d,]+ unchanged characters ….{60}$/), new: expect.stringMatching(/^… [\d,]+ unchanged characters ….{60},$/) });
    expect(cutTexts(line, `x${line}`).new).toMatch(/^x.{60}… [\d,]+ unchanged characters …$/);
    expect(cutTexts(line, "")).toEqual({ old: expect.stringMatching(/^.{300}… [\d,]+ more characters, removed …$/), new: "" });
  });

  it("more changes than it tells apart: the last part holds the rest, and the end shows", () => {
    const now = line.replace(/"active"/g, '"on"');
    const r = cutTexts(line, now);
    expect(r.new).toContain("characters with changes …");
    expect(r.new.length).toBeLessThan(5000);
    expect(r.new.endsWith(now.slice(-2))).toBe(true);
  });

  it("a text that repeats is not shifted by one change", () => {
    const zeros = "0,".repeat(50_000);
    const now = `${zeros.slice(0, 40_000)}1${zeros.slice(40_001)}`;
    expect(cutTexts(zeros, now).new.match(LEFT)).toHaveLength(2);
  });

  it("never cuts an emoji in two", () => {
    // Every offset of the pair against the cut.
    for (const lead of ["", "a"])
      for (const head of ["", "b"]) {
        const [a, b] = [`${lead}${"😀".repeat(3000)}X${head}${"😀".repeat(3000)}`, `${lead}${"😀".repeat(3000)}Y${head}${"😀".repeat(3000)}`];
        for (const t of [...Object.values(cutTexts(a, b)), cutTexts("", a).new]) expect(t).not.toMatch(/\p{Surrogate}/u);
      }
  });
});

describe("the lines of a file", () => {
  const rows = (t: string) => t.split("\n");
  it("stay as many, short ones untouched, the same ones the same and the others not", () => {
    const [a, b, c] = [json(80), json(80, 3), json(80, 7)];
    const [old, now] = [`{\n${a}\n${b}\n${c}\n}\n`, `{\n${a}\n${swap(b, 2000, '"name"', '"nom"')}\n${c}\n}\n`];
    const r = cutTexts(old, now);
    expect(rows(r.old)).toHaveLength(rows(old).length);
    expect(rows(r.new)).toHaveLength(rows(now).length);
    expect(rows(r.old).map((l, i) => l === rows(r.new)[i])).toEqual([true, true, false, true, true, true]);
    expect(rows(r.old)[0]).toBe("{");
    expect(rows(r.old)[1]).toMatch(/… [\d,]+ more characters …$/);
    expect(rows(r.new)[2]).toContain('"nom"');
    expect(hasLongLine(r.old) || hasLongLine(r.new)).toBe(false);
  });

  it("a new long line above a changed one does not take its place", () => {
    const [a, b] = [json(80), json(80, 3)];
    const r = rows(cutTexts(a, `${b}\n${swap(a, 2000, '"name"', '"nom"')}`).new);
    expect(r[0]).toMatch(/more characters, added …$/);
    expect(r[1]).toMatch(/unchanged characters ….*"nom"/);
  });

  it("a new line and a removed one with the same start and length are not the same line", () => {
    const [a, b] = [json(80), json(80, 3)];
    const twin = (t: string) => `${"x".repeat(400)}${t.slice(0, 3000)}`;
    const r = cutTexts(`${twin(a)}\n${"q ".repeat(2000)}`, twin(b));
    expect(rows(r.old)).not.toContain(r.new);
  });

  it("a line that grew past the limit is compared with what it was", () => {
    const was = json(80).slice(0, 1900);
    const r = cutTexts(was, `${was.slice(0, 900)}${"w".repeat(200)}${was.slice(900)}`);
    expect(r.new).toMatch(/^… 840 unchanged characters …/);
    expect(r.old).toMatch(/^… 840 unchanged characters …/);
  });
});

describe("git's patch", () => {
  it("keeps its hunks: as many lines, each with its sign, the header as it was", () => {
    const now = swap(line, 90_000, '"name"', '"nom"');
    const head = "diff --git a/b.json b/b.json\n--- a/b.json\n+++ b/b.json\n@@ -1,2 +1,2 @@\n";
    const { patch } = cutPatch(`${head} ${json(80)}\n-${line}\n\\ No newline at end of file\n+${now}\n\\ No newline at end of file\n`);
    expect(patch.startsWith(head)).toBe(true);
    const lines = patch.slice(head.length).split("\n");
    expect(lines.map((l) => l[0])).toEqual([" ", "-", "\\", "+", "\\", undefined]);
    expect(lines[1]).toContain('"name"');
    expect(lines[3]).toContain('"nom"');
    expect(hasLongLine(patch)).toBe(false);
  });
});

it("Changes, Review and Files stop the syntax colours at the same length: one nsh diff draws all three", () => {
  expect([REVIEW, FILES]).toEqual([LONG_LINE, LONG_LINE]);
});
