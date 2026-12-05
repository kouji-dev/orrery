import { describe, expect, it } from "vitest";
import { forPreview, isMarkdown, isOutsideLink, nextMd } from "../views/markdown";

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

  it("leaves every image out for its alt text, and fetches nothing", () => {
    expect(forPreview("see ![the logo](img/logo.png) here")).toBe("see _[image: the logo]_ here");
    expect(forPreview('![a](x.png "title")')).toBe("_[image: a]_");
    expect(forPreview("![](x.png)")).toBe("_[image]_");
    expect(forPreview("![ref][logo]")).toBe("_[image: ref]_");
    expect(forPreview('<img src="x.png" alt="A chart" width="40">')).toBe("_[image: A chart]_");
    expect(forPreview("<IMG src=x.png>")).toBe("_[image]_");
    // An image in a link keeps the link.
    expect(forPreview("[![badge](b.svg)](https://ci.example)")).toBe("[_[image: badge]_](https://ci.example)");
  });

  it("keeps code blocks as they are", () => {
    const md = ["```md", "![a](b.png)", "```", "![c](d.png)", "~~~", "![e](f.png)", "```", "still code", "~~~", "![g](h.png)"].join("\n");
    expect(forPreview(md).split("\n")).toEqual(["```md", "![a](b.png)", "```", "_[image: c]_", "~~~", "![e](f.png)", "```", "still code", "~~~", "_[image: g]_"]);
  });

  it("keeps links, headings, lists and tables", () => {
    const md = "# Title\n\n- [site](https://a.example)\n1. two\n\n| a | b |\n|---|---|\n| 1 | 2 |";
    expect(forPreview(md)).toBe(md);
  });

  it("opens outside the app only a link with a scheme", () => {
    expect(isOutsideLink("https://a.example")).toBe(true);
    expect(isOutsideLink("mailto:a@b.c")).toBe(true);
    expect(isOutsideLink("#title")).toBe(false);
    expect(isOutsideLink("docs/a.md")).toBe(false);
    expect(isOutsideLink("C:\\docs\\a.md")).toBe(false);
  });
});
