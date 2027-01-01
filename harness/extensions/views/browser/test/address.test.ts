// The address bar's rules, moved here from the desktop's `arrange.ts` self-check with the web page (decision 0184 §9).
import { describe, expect, it } from "vitest";
import { ago, bare, cleanUrl, fromLoopback, hasOtherScheme, isLocal, loopbackBase, matching, originOf, ownPage, plainTitle, toUrl, webName } from "../views/address";

describe("an address", () => {
  it("gets its scheme when typed without one", () => {
    expect([toUrl("localhost:5173"), toUrl("example.com/x"), toUrl(" https://a.b "), toUrl("")]).toEqual(["http://localhost:5173", "https://example.com/x", "https://a.b", ""]);
  });
  it("keeps a non-web scheme as typed; file: is not another scheme", () => {
    expect([toUrl("file:///Users/x/a.html"), toUrl(" javascript://x ")]).toEqual(["file:///Users/x/a.html", "javascript://x"]);
    expect(["file:///a", "javascript://x", "localhost:5173", "http://a"].map(hasOtherScheme)).toEqual([false, true, false, false]);
  });
  it("tells a file or folder of this computer apart (decision 0181)", () => {
    expect(["/Users/me/a.html", "~/site", "~", "C:\\site\\i.html", "c:/site", "file:///C:/a", " file:///x "].map(isLocal)).toEqual([true, true, true, true, true, true, true]);
    expect(["localhost:3000", "example.com/a", "http://a", "~me", "site/index.html", "C:site", "javascript://x"].map(isLocal)).toEqual([false, false, false, false, false, false, false]);
    expect([toUrl("C:\\site\\index.html"), toUrl(" ~/site "), toUrl("/tmp/a.html")]).toEqual(["C:\\site\\index.html", "~/site", "/tmp/a.html"]);
  });
  it("shows a loopback address as the disk's", () => {
    const bases = { "http://127.0.0.1:5000/ab12/": "file:///C:/site/" };
    expect(loopbackBase("http://127.0.0.1:5000/ab12/index.html")).toBe("http://127.0.0.1:5000/ab12/");
    expect([
      fromLoopback("http://127.0.0.1:5000/ab12/docs/a%20b.html#x", bases),
      fromLoopback("http://127.0.0.1:5000/ab12/", bases),
      fromLoopback("http://127.0.0.1:5000/zz/x.html", bases),
      fromLoopback("https://example.com/", bases),
    ]).toEqual(["file:///C:/site/docs/a%20b.html#x", "file:///C:/site/", "http://127.0.0.1:5000/zz/x.html", "https://example.com/"]);
  });
  it("names a page by its file or folder, else its address", () => {
    expect([webName("file:///C:/site/a%20b.html"), webName("file:///C:/site/"), webName("http://localhost:3000/"), webName("")]).toEqual(["a b.html", "site", "localhost:3000", "Web page"]);
  });
});

describe("what leaves a folder's page", () => {
  it("never has the name and password of an address", () => {
    expect(["https://me:pw@a.b/x?t=1", "https://me@a.b", "https://a.b/@me/x@y", "file:///C:/me@a.html"].map(bare)).toEqual(["https://a.b/x", "https://a.b", "https://a.b/@me/x@y", "file:///C:/me@a.html"]);
    expect(plainTitle("https://me:pw@a.b/x?t=1", "me:pw@a.b/x?t=1")).toBe("a.b/x");
    expect(plainTitle("https://me:pw@a.b/x", "Loading https://me:pw@a.b/x")).toBe("Loading https://a.b/x");
  });
  it("is the address without query and fragment; a path keeps its #", () => {
    expect(["https://a.b/x?t=1#z", "https://a.b/#t", "file:///C:/a.html?q", "C:\\C#\\a.html", ""].map(bare)).toEqual(["https://a.b/x", "https://a.b/", "file:///C:/a.html", "C:\\C#\\a.html", ""]);
  });
  it("is the page's title, never the query a page without one shows", () => {
    expect(plainTitle("https://a.b/x?t=1", "What is new? · Issue #12")).toBe("What is new? · Issue #12");
    expect(plainTitle("https://a.b/x?t=1", "a.b/x?t=1")).toBe("a.b/x");
    expect(plainTitle("https://a.b/x?next=/y/", webName("https://a.b/x?next=/y/"))).toBe("a.b/x");
    expect([plainTitle("https://a.b/", ""), plainTitle("~/site/index.html", ""), plainTitle("", "")]).toEqual(["a.b", "index.html", "Web page"]);
  });
});

describe("a page that can be commented on", () => {
  it("a page of this computer is told by its host alone", () => {
    for (const url of ["http://localhost:3000", "http://app.localhost/x", "http://127.1.2.3/", "http://[::1]:3000/a", "https://LOCALHOST/?q=1", "file:///C:/site/index.html", "http://me:pw@localhost:3000/"]) expect(ownPage(url), url).toBe(true);
    for (const url of ["http://localhost.evil.com", "http://127.0.0.1.evil.com/", "http://localhost@evil.com/", "http://localhost:3000@evil.com/", "http://evil.com\\@localhost/", "http://10.0.0.1:3000", "https://example.com/localhost", "http://evil.com/?http://localhost/", "javascript://localhost/", ""]) expect(ownPage(url), url).toBe(false);
  });
  it("its origin is the one a browser says", () => {
    expect(["http://localhost:80/a", "http://Localhost:3000/a?b#c", "https://localhost:443", "javascript://x"].map(originOf)).toEqual(["http://localhost", "http://localhost:3000", "https://localhost", ""]);
  });
  it("an address is kept without its values", () => {
    expect(cleanUrl("http://me:pw@localhost:3000/cart?token=s3cret&tab=2#access_token=s3cret")).toBe("http://localhost:3000/cart?token=&tab=");
    expect(cleanUrl("http://localhost:3000/#/orders/4")).toBe("http://localhost:3000/#/orders/4");
    expect(cleanUrl("http://localhost:3000/?s3cret,x")).toBe("http://localhost:3000/");
    expect(cleanUrl(`http://localhost:3000/${"a".repeat(1000)}`)).toBe("http://localhost:3000");
  });
});

describe("history", () => {
  it("matches what is typed against addresses and titles, six at most", () => {
    const hist = Array.from({ length: 8 }, (_, i) => ({ url: `https://example.com/${i}`, title: i === 0 ? "Retry queue" : "", at: 0 }));
    expect(matching(hist, " RETRY ").map((h) => h.url)).toEqual(["https://example.com/0"]);
    expect(matching(hist, "example").length).toBe(6);
    expect(matching(hist, "  ")).toEqual([]);
  });
  it("says how long ago", () => {
    expect([ago(0), ago(5 * 60000), ago(3 * 3600000), ago(30 * 3600000), ago(3 * 86400000)]).toEqual(["now", "5 min ago", "3 h ago", "yesterday", "3 days ago"]);
  });
});
