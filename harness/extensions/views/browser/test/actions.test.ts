// The `browser.*` described actions (views/actions.ts): one test each, a refusal each, and the manifest agreeing with the code.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { setShared, shared } from "@getorrery/app";
import { createDouble, refuse, type Double } from "@getorrery/app/testing";
import { actions, keys, registerActions, submitAddress, type Cmd, type PageState } from "../views/actions";

const pane = (id: string, tab: string, kind: string, extra: Record<string, unknown> = {}) => ({ id, tab, kind, title: kind, items: [], focused: false, ...extra });
const DESK = {
  folders: [],
  tabs: [{ id: "t1", title: "a", layout: "row" as const, panes: ["term", "w1"], active: true }, { id: "t2", title: "b", layout: "one" as const, panes: ["term2", "w2"], active: false }],
  panes: [pane("term", "t1", "terminal", { session: "s1", focused: true }), pane("w1", "t1", "browser:page"), pane("term2", "t2", "terminal", { session: "s2" }), pane("w2", "t2", "browser:page")],
  sessions: [],
};
const seen = (url: string, title = ""): PageState => ({ url, title, loading: false, error: "", back: true, forward: false, visits: [{ url, title, at: 1 }] });

let app: Double;
let stops: (() => void)[] = [];
/** Stands in for a page's VM: publishes its state and answers every order. */
function page(id: string, state: PageState) {
  setShared(keys(id).state, state);
  const done = new Set<string>();
  const t = setInterval(() => {
    const c = shared<Cmd>(keys(id).cmd);
    if (!c || done.has(c.n)) return;
    done.add(c.n);
    orders.push({ id, ...c });
    setShared(keys(id).ans, { n: c.n, ok: true });
  }, 5);
  stops.push(() => clearInterval(t));
}
const orders: ({ id: string } & Cmd)[] = [];
const run = (name: string, input: Record<string, unknown> = {}, session = "s1") => app.runAction(`browser.${name}`, input, { kind: "agent", session });
const ok = (r: any) => (expect(r.ok, JSON.stringify(r)).toBe(true), r.value);

afterEach(() => {
  stops.forEach((s) => s());
  stops = [];
  orders.length = 0;
  app?.uninstall();
});
function start(answers: Record<string, unknown> = {}) {
  app = createDouble({ state: { desk: DESK }, answers }).install();
  registerActions();
}

describe("the manifest and the code describe the same actions", () => {
  const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8");
  it("every action is in orrery.toml with its title, description and exposed", () => {
    for (const a of actions) {
      const name = a.id.slice("browser.".length);
      // The action's table with its `.input` and `.returns` tables.
      const block = toml.split(/^\[action\./m).filter((b) => b.startsWith(`${name}]`) || b.startsWith(`${name}.`)).join("\n") || undefined;
      expect(block, name).toBeDefined();
      expect(block).toContain(`title       = ${JSON.stringify(a.title)}`);
      expect(block).toContain(`description = ${JSON.stringify(a.description)}`);
      expect(block).toContain("exposed     = true");
      for (const f of Object.keys(a.input ?? {})) expect(block, `${name}.${f}`).toMatch(new RegExp(`^${f}\\s+=`, "m"));
      for (const f of Object.keys(a.returns ?? {})) expect(block, `${name}.${f}`).toMatch(new RegExp(`^${f}\\s+=`, "m"));
    }
  });
  it("none is named open: that is the globe button", () => {
    expect(actions.some((a) => a.id === "browser.open")).toBe(false);
  });
});

describe("open-page", () => {
  it("opens beside the asking session's pane and returns the page id", async () => {
    start({ "openPane browser:page": { pane: "w9" } });
    setShared(keys("w9").state, seen("http://localhost:3000"));
    const v = ok(await run("open-page", { url: "localhost:3000" }, "s2"));
    expect(v).toEqual({ page: "w9", url: "http://localhost:3000" });
    expect(app.calls.find((c) => c.fn === "tabsAsk")?.args).toEqual(["openPane", { kind: "browser:page", where: "beside", of: "term2", state: "http://localhost:3000" }]);
  });
  it("falls back to the focused pane and keeps a local path as typed", async () => {
    start({ "openPane browser:page": { pane: "w9" } });
    setShared(keys("w9").state, seen("file:///a/"));
    ok(await run("open-page", { url: "~/site/index.html", session: "gone" }));
    expect((app.calls.find((c) => c.fn === "tabsAsk")?.args[1] as any).of).toBe("term");
    expect((app.calls.find((c) => c.fn === "tabsAsk")?.args[1] as any).state).toBe("~/site/index.html");
  });
  it("refuses a custom scheme and an empty address, saying what to pass", async () => {
    start();
    const r: any = await run("open-page", { url: "javascript://x" });
    expect(r.ok).toBe(false);
    expect(r.error).toContain("Only http, https");
    expect(((await run("open-page", { url: " " })) as any).error).toContain("empty");
  });
});

describe("navigating", () => {
  it("go sends the normalised address to the page beside the session", async () => {
    start();
    page("w1", seen("https://a.b"));
    page("w2", seen("https://c.d"));
    expect(ok(await run("go", { url: "example.com" }, "s2"))).toEqual({ page: "w2", url: "https://example.com" });
    expect(orders).toMatchObject([{ id: "w2", op: "go", arg: "https://example.com" }]);
  });
  it("go refuses another scheme", async () => {
    start();
    page("w1", seen(""));
    expect(((await run("go", { url: "ftp://x" })) as any).error).toContain("Only http");
  });
  it("back, forward and reload order the page", async () => {
    start();
    page("w1", { ...seen("https://a.b"), forward: true });
    for (const op of ["back", "forward", "reload"]) expect(ok(await run(op, { page: "w1" }))).toEqual({ page: "w1", url: "https://a.b" });
    expect(orders.map((o) => o.op)).toEqual(["back", "forward", "reload"]);
  });
  it("back is refused when there is nothing behind, naming browser.go", async () => {
    start();
    page("w1", { ...seen("https://a.b"), back: false });
    expect(((await run("back")) as any).error).toContain("browser.go");
    expect(orders).toEqual([]);
  });
});

describe("reading", () => {
  it("pages lists every open page with its url and title", async () => {
    start();
    page("w1", seen("https://a.b", "A"));
    expect(ok(await run("pages"))).toEqual({ pages: [{ page: "w1", url: "https://a.b", title: "A" }, { page: "w2", url: "", title: "browser:page" }] });
  });
  it("current reads url, title, loading and error", async () => {
    start();
    page("w1", { ...seen("https://a.b", "A"), loading: true, error: "boom" });
    expect(ok(await run("current"))).toEqual({ page: "w1", url: "https://a.b", title: "A", loading: true, error: "boom" });
  });
  it("history lists the visits", async () => {
    start();
    page("w1", seen("https://a.b", "A"));
    expect(ok(await run("history"))).toEqual({ visits: [{ url: "https://a.b", title: "A", at: 1 }] });
  });
  it("an unknown page is refused with the way to list them", async () => {
    start();
    expect(((await run("current", { page: "nope" })) as any).error).toContain("browser.pages");
  });
  it("no page open is refused with the way to open one", async () => {
    app = createDouble({ state: { desk: { ...DESK, panes: DESK.panes.filter((p) => p.kind === "terminal") } } }).install();
    registerActions();
    expect(((await run("current")) as any).error).toContain("browser.open-page");
  });
});

describe("closing and the browser", () => {
  it("close closes the page's pane", async () => {
    start();
    expect(ok(await run("close", { page: "w2" }))).toEqual({ page: "w2" });
    expect(app.calls.find((c) => c.fn === "tabsAsk")?.args).toEqual(["closePane", { pane: "w2" }]);
  });
  it("open-in-browser opens a web address", async () => {
    start();
    page("w1", seen("https://a.b/x"));
    expect(ok(await run("open-in-browser"))).toEqual({ url: "https://a.b/x" });
    expect(app.calls.find((c) => c.fn === "openUrl")?.args).toEqual(["https://a.b/x"]);
  });
  it("open-in-browser refuses a file of this computer", async () => {
    start();
    page("w1", seen("file:///C:/site/a.html"));
    expect(((await run("open-in-browser")) as any).error).toContain("cannot open in a browser");
    expect(app.calls.some((c) => c.fn === "openUrl")).toBe(false);
  });
});

describe("the descriptor is checked before the handler", () => {
  it("a missing url and a typo are refused naming the field", async () => {
    start();
    expect(((await run("go", {})) as any).refused.why).toContain("url");
    expect(((await run("current", { pge: "w1" })) as any).refused.why).toContain("pge");
  });
});

describe("the Open a web page dialog", () => {
  it("closes itself once the page opened, and stays open when none did", async () => {
    start();
    expect(await submitAddress("localhost:3000")).toBe(true);
    expect(app.calls.filter((c) => c.fn === "closeSelf").length).toBe(1);
    app.answers["openPane browser:page"] = refuse("no focused pane", "focus a session first");
    expect(await submitAddress("localhost:3000")).toBe(false);
    expect(app.calls.filter((c) => c.fn === "closeSelf").length).toBe(1);
    expect(app.notices.at(-1)).toContain("no focused pane");
  });
});
