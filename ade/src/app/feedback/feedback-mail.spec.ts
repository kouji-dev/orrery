import { describe, expect, it } from "vitest";
import { roundTripHtml } from "../shared/rich-editor/rich-editor.lexical";
import { buildFeedbackMailto, htmlToPlainText } from "./feedback-mail";

describe("htmlToPlainText", () => {
  it("separates blocks and keeps links as text (url)", () => {
    const html = `<h2>Title</h2><p>See <a href="https://x.dev/a">the docs</a> and <a href="https://x.dev">https://x.dev</a></p><p>line<br>two</p>`;
    expect(htmlToPlainText(html)).toBe("Title\n\nSee the docs (https://x.dev/a) and https://x.dev\n\nline\ntwo");
  });

  it("renders bullet and numbered lists", () => {
    expect(htmlToPlainText("<ul><li>a</li><li>b</li></ul><ol><li>x</li><li>y</li></ol>")).toBe("- a\n- b\n\n1. x\n2. y");
  });

  it("quotes blockquotes", () => {
    expect(htmlToPlainText("<blockquote>said<br>this</blockquote>")).toBe("> said\n> this");
  });

  it("drops images", () => {
    expect(htmlToPlainText(`<p>a<img src="data:image/png;base64,AAAA">b</p>`)).toBe("ab");
  });
});

describe("images are restricted in the editor", () => {
  it("pasted <img> markup does not survive the editor's import", () => {
    const out = roundTripHtml(`<p>before</p><p><img src="https://x.dev/a.png"></p><p>after</p>`);
    expect(out).not.toContain("<img");
    expect(out).toContain("before");
  });
});

describe("buildFeedbackMailto", () => {
  it("addresses the feedback inbox with a typed subject and an encoded body", () => {
    const url = buildFeedbackMailto("bug", "<p>It broke &amp; crashed</p>", "0.24.10");
    expect(url.startsWith("mailto:kouji.dev1@gmail.com?subject=")).toBe(true);
    const params = new URLSearchParams(url.slice(url.indexOf("?") + 1));
    expect(params.get("subject")).toBe("[Orrery] Bug report");
    expect(params.get("body")).toMatch(/^It broke & crashed\n\n--\nOrrery 0\.24\.10 · /);
  });
});
