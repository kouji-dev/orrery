import { describe, expect, it } from "vitest";
import { AUTO_DEAD, autoSpeed, blocksOf, capped, filterHeadings, forPreview, imageAt, isMarkdown, linkTo, nextMd, openingForm, stepSel, whereOf, gapAbove, headingsOf, currentHeading, outlineFrame } from "../views/markdown";

describe("markdown", () => {
  it("knows a Markdown file by its name", () => {
    expect(isMarkdown("/p/README.md")).toBe(true);
    expect(isMarkdown("C:\\p\\notes.MARKDOWN")).toBe(true);
    expect(isMarkdown("/p/a.mdx")).toBe(true);
    expect(isMarkdown("/p/a.ts")).toBe(false);
    expect(isMarkdown("/p/md")).toBe(false);
  });

  it("goes source, preview, both, source", () => {
    expect(nextMd("source")).toBe("preview");
    expect(nextMd("preview")).toBe("both");
    expect(nextMd("both")).toBe("source");
  });

  it("keeps Markdown images for the preview to show, and an HTML image as its alt text", () => {
    expect(forPreview("see ![the logo](img/logo.png) here")).toBe("see ![the logo](img/logo.png) here");
    expect(forPreview("![ref][logo]")).toBe("![ref][logo]");
    expect(forPreview('<img src="x.png" alt="A chart" width="40">')).toBe("_[image: A chart]_");
    expect(forPreview("<IMG src=x.png>")).toBe("_[image]_");
    expect(forPreview("[![badge](b.svg)](https://ci.example)")).toBe("[![badge](b.svg)](https://ci.example)");
  });

  it("finds an image beside the file, above it, at an absolute path or a URL", () => {
    const win = String.raw`C:\p\shop\docs\readme.md`;
    expect(imageAt("./img.png", win)).toEqual({ path: String.raw`C:\p\shop\docs\img.png` });
    expect(imageAt("img/a%20b.png?raw=1#top", win)).toEqual({ path: String.raw`C:\p\shop\docs\img\a b.png` });
    expect(imageAt("../assets/logo.svg", win)).toEqual({ path: String.raw`C:\p\shop\assets\logo.svg` });
    // Never above the drive or the root.
    expect(imageAt("../../../../../x.png", win)).toEqual({ path: String.raw`C:\x.png` });
    expect(imageAt("../../../x.png", "/p/a.md")).toEqual({ path: "/x.png" });
    expect(imageAt("img.png", "/home/a/notes.md")).toEqual({ path: "/home/a/img.png" });
    expect(imageAt(String.raw`D:\pics\a.png`, win)).toEqual({ path: String.raw`D:\pics\a.png` });
    expect(imageAt("/srv/a.png", "/home/a/notes.md")).toEqual({ path: "/srv/a.png" });
    expect(imageAt("file:///C:/pics/a%20b.png", win)).toEqual({ path: "C:/pics/a b.png" });
    expect(imageAt("file:///srv/a.png", "/home/a/notes.md")).toEqual({ path: "/srv/a.png" });
    expect(imageAt("https://ci.example/badge.svg", win)).toEqual({ url: "https://ci.example/badge.svg" });
    expect(imageAt("data:image/png;base64,AAAA", win)).toEqual({ url: "data:image/png;base64,AAAA" });
    expect(imageAt("javascript:alert(1)", win)).toBeNull();
    expect(imageAt("data:text/html,x", win)).toBeNull();
    expect(imageAt("  ", win)).toBeNull();
  });

  it("keeps code blocks as they are", () => {
    const md = ["```md", '<img alt="a">', "```", '<img alt="c">', "~~~", '<img alt="e">', "```", "still code", "~~~", '<img alt="g">'].join("\n");
    expect(forPreview(md).split("\n")).toEqual(["```md", '<img alt="a">', "```", "_[image: c]_", "~~~", '<img alt="e">', "```", "still code", "~~~", "_[image: g]_"]);
  });

  it("keeps links, headings, lists and tables", () => {
    const md = "# Title\n\n- [site](https://a.example)\n1. two\n\n| a | b |\n|---|---|\n| 1 | 2 |";
    expect(forPreview(md)).toBe(md);
  });

  it("cuts a long file at a line end under the cap, and says so", () => {
    expect(capped("short", 10)).toEqual({ text: "short", cut: false });
    expect(capped("0123456789", 10)).toEqual({ text: "0123456789", cut: false });
    expect(capped("line one\nline two\nline three", 12)).toEqual({ text: "line one", cut: true });
    // One line longer than the cap: cut inside it.
    expect(capped("x".repeat(20), 8)).toEqual({ text: "x".repeat(8), cut: true });
    expect(capped("", 8)).toEqual({ text: "", cut: false });
  });

  it("sends web and mail links out, a file of the folder to a tab, and nothing else", () => {
    const file = "/p/docs/a.md";
    expect(linkTo("https://a.example", file, "/p")).toEqual({ web: "https://a.example" });
    expect(linkTo("HTTP://a.example", file, "/p")).toEqual({ web: "HTTP://a.example" });
    expect(linkTo("mailto:a@b.c", file, "/p")).toEqual({ web: "mailto:a@b.c" });
    expect(linkTo("b.md", file, "/p")).toEqual({ file: "/p/docs/b.md" });
    expect(linkTo("../README.md#usage", file, "/p")).toEqual({ file: "/p/README.md" });
    expect(linkTo("../../etc/passwd", file, "/p")).toBeNull();
    expect(linkTo("/p2/x.md", file, "/p")).toBeNull();
    expect(linkTo("#title", file, "/p")).toBeNull();
    expect(linkTo("ftp://a.example", file, "/p")).toBeNull();
    expect(linkTo("javascript:alert(1)", file, "/p")).toBeNull();
    expect(linkTo("", file, "/p")).toBeNull();
    expect(linkTo("b.md", "C:\\p\\a.md", "c:\\p")).toEqual({ file: "C:\\p\\b.md" });
  });

  it("names a block's lines as Review does", () => {
    expect(whereOf({ start: 12, end: 12 })).toBe("line 12");
    expect(whereOf({ start: 12, end: 14 })).toBe("lines 12-14");
  });

  it("cuts the text into blocks with the lines they came from", () => {
    const fence = "```";
    const md = ["---", "title: x", "---", "# Title", "", "One", "two", "", "- a", "  more", "- b", "", `${fence}ts`, "x", fence, "", "| a | b |", "| - | - |", "| 1 | 2 |", "", "> quote", "", "See [x].", "", "[x]: https://a.example"].join("\n");
    const blocks = blocksOf(md);
    expect(blocks.map((b) => [b.kind, b.start, b.end])).toEqual([
      ["other", 1, 3],
      ["heading", 4, 4],
      ["paragraph", 6, 7],
      ["item", 9, 10],
      ["item", 11, 11],
      ["code", 13, 15],
      ["table", 17, 19],
      ["other", 21, 21],
      ["paragraph", 23, 23],
    ]);
    // A reference link still resolves in its own block; a code block is left as it is.
    expect(blocks[8].text).toContain("[x]: https://a.example");
    expect(blocks[5].text).toBe(`${fence}ts\nx\n${fence}`);
    // An unclosed fence runs to the end; equal blocks get different keys.
    expect(blocksOf(`${fence}\na\nb`).map((b) => [b.kind, b.start, b.end])).toEqual([["code", 1, 3]]);
    const twice = blocksOf("Same\n\nSame");
    expect(twice[0].key).not.toBe(twice[1].key);
    expect(blocksOf("")).toEqual([]);
  });

  it("opens a Markdown file on its preview, changed or not; another changed file on its changes", () => {
    expect(openingForm("/p/README.md", true, false)).toBe("preview");
    expect(openingForm("/p/README.md", false, false)).toBe("preview");
    expect(openingForm("/p/a.ts", true, false)).toBe("changes");
    expect(openingForm("/p/a.ts", false, false)).toBe("file");
    // A line asked for: the text, to put the caret there.
    expect(openingForm("/p/README.md", true, true)).toBe("file");
    expect(openingForm("/p/a.ts", true, true)).toBe("file");
  });
});

describe("middle-button autoscroll", () => {
  it("does nothing near where it was pressed", () => {
    expect(autoSpeed(0)).toBe(0);
    expect(autoSpeed(AUTO_DEAD)).toBe(0);
    expect(autoSpeed(-AUTO_DEAD)).toBe(0);
  });
  it("goes the pointer's way, faster the farther, up to a cap", () => {
    expect(autoSpeed(AUTO_DEAD + 6)).toBe(1);
    expect(autoSpeed(-(AUTO_DEAD + 6))).toBe(-1);
    expect(autoSpeed(AUTO_DEAD + 120)).toBeGreaterThan(autoSpeed(AUTO_DEAD + 60));
    expect(autoSpeed(10_000)).toBe(60);
    expect(autoSpeed(-10_000)).toBe(-60);
  });
});

it("blocks drawn apart keep nsh's spacing", () => {
  expect(gapAbove(undefined, "heading")).toBe(0);
  expect(gapAbove("item", "item")).toBe(4);
  expect(gapAbove("paragraph", "item")).toBe(11);
  expect(gapAbove("paragraph", "heading")).toBe(24);
});

describe("the outline", () => {
  const md = ["# **Title** `x`", "", "text", "", "### Deep [link](u) ###", "", "```", "# not one", "```", "", "## Sec", "", "#### Four", "", "##### Five", "", "###### Six", "", "# Next", "", "## Sub"].join("\n");
  it("reads headings, strips marks, nests by the nearest shallower one, caps depth at 3", () => {
    const h = headingsOf(blocksOf(md));
    expect(h.map((x) => x.title)).toEqual(["Title x", "Deep link", "Sec", "Four", "Five", "Six", "Next", "Sub"]);
    expect(h.map((x) => x.depth)).toEqual([1, 2, 2, 3, 3, 3, 1, 2]);
    expect(h.map((x) => x.level)).toEqual([1, 3, 2, 4, 5, 6, 1, 2]);
  });
  it("finds the current heading from the scroll", () => {
    expect(currentHeading([0, 100, 300], 0, 200)).toBe(0);
    expect(currentHeading([0, 100, 300], 60, 200)).toBe(1);
    expect(currentHeading([0, 100, 300], 260, 200)).toBe(2);
    expect(currentHeading([], 0, 200)).toBe(0);
  });
  it("is one frame from k: rows 8 to 26 (5 when over 20), width 34 to 252, 226 narrow, never past the pane", () => {
    expect(outlineFrame(0, 9, 800)).toMatchObject({ row: 8, width: 34, name: 0, slide: -10, panel: 0 });
    expect(outlineFrame(1, 9, 800)).toMatchObject({ row: 26, width: 252, name: 1, slide: 0, panel: 1 });
    expect(outlineFrame(0, 21, 800).row).toBe(5);
    expect(outlineFrame(1, 9, 300).width).toBe(226);
    expect(outlineFrame(1, 9, 200).width).toBe(184);
    expect(outlineFrame(0.5, 9, 800).row).toBe(17);
  });
  it("filters the names by a case-insensitive substring; a blank query keeps all", () => {
    const h = headingsOf(blocksOf(md));
    expect(filterHeadings(h, "s").map((x) => x.title)).toEqual(["Sec", "Six", "Sub"]);
    expect(filterHeadings(h, "  SIX ").map((x) => x.title)).toEqual(["Six"]);
    expect(filterHeadings(h, "zzz")).toEqual([]);
    expect(filterHeadings(h, "")).toBe(h);
    expect(filterHeadings(h, "   ")).toBe(h);
  });
  it("moves the keys' row within the list and stops at its ends; none in an empty list", () => {
    expect(stepSel(-1, 3, 1)).toBe(0);
    expect(stepSel(-1, 3, -1)).toBe(0);
    expect(stepSel(0, 3, -1)).toBe(0);
    expect(stepSel(1, 3, 1)).toBe(2);
    expect(stepSel(2, 3, 1)).toBe(2);
    expect(stepSel(0, 0, 1)).toBe(-1);
  });
});
