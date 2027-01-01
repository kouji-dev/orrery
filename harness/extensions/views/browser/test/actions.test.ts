// The `browser.*` described actions (views/actions.ts): one test each, a refusal each, and the manifest agreeing with the code.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { desk, setShared, shared } from "@getorrery/app";
import { createDouble, refuse, type Double } from "@getorrery/app/testing";
import { actions, keys, registerActions, showComment, submitAddress, type Cmd, type PageState } from "../views/actions";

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
  it("its page fills a folder, as many as the person makes", () => {
    expect(toml).toMatch(/^\[app\.folder\]\r?\npane = "page"\r?\nmany = true/m);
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
    expect(ok(await run("pages"))).toEqual({ pages: [{ page: "w1", url: "https://a.b", title: "A", place: "pane" }, { page: "w2", url: "", title: "browser:page", place: "pane" }] });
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

describe("a page in a folder of its own", () => {
  const TOKEN = "https://a.b/cb?code=s3cret#top";
  /** `DESK`, and Browser's folder with its page `w3`, in front. */
  const withFolder = (panes = DESK.panes) => ({
    ...DESK,
    folders: [{ id: "Browser", name: "Browser", dir: "", machine: "local", tabs: ["t3"], view: "browser:page" }],
    tabs: [...DESK.tabs, { id: "t3", folder: "Browser", title: "Web page", layout: "one" as const, panes: ["w3"], active: true }],
    panes: [...panes.map((p) => ({ ...p, focused: false })), pane("w3", "t3", "browser:page", { focused: true })],
  });
  const begin = (desk = withFolder()) => (start(), app.setState({ desk }));
  const tabsAsks = () => app.calls.filter((c) => c.fn === "tabsAsk").map((c) => c.args);

  it("open-page with place folder makes a folder", async () => {
    start({ "openFolder browser:page": { folder: "a.b/cb", pane: "w9" } });
    expect(ok(await run("open-page", { url: TOKEN, place: "folder" }))).toEqual({ page: "w9", url: TOKEN });
    // Named without the address's query, and never pinned: that is the person's press alone.
    expect(tabsAsks()).toEqual([["openFolder", { kind: "browser:page", title: "a.b/cb", state: TOKEN }]]);
  });
  it("open-page refuses a session with a folder, another place, and says why no folder was made", async () => {
    start({ "openFolder browser:page": refuse("12 folders are the most", "delete one first") });
    expect(((await run("open-page", { url: "a.b", place: "folder", session: "s2" })) as any).error).toContain("leave `session` out");
    expect(((await run("open-page", { url: "a.b", place: "tab" })) as any).error).toBe("`place` is pane or folder, not `tab`");
    expect(tabsAsks()).toEqual([]);
    expect(((await run("open-page", { url: "a.b", place: "folder" })) as any).error).toBe("12 folders are the most: delete one first");
  });
  it("an older app is told to update", async () => {
    start({ "openPane browser:page": { pane: "w9" } });
    setShared(keys("w9").state, seen("https://a.b"));
    const now = desk.openFolder;
    (desk as { openFolder?: unknown }).openFolder = undefined;
    try {
      expect(((await run("open-page", { url: "a.b", place: "folder" })) as any).error).toContain("update it, or leave `place` out");
      expect(ok(await run("open-page", { url: "a.b", place: "pane" })).page).toBe("w9");
    } finally {
      (desk as { openFolder?: unknown }).openFolder = now;
    }
  });
  it("no action takes a folder's page unless named", async () => {
    begin();
    for (const id of ["w1", "w2", "w3"]) page(id, seen(`https://${id}`));
    // From a session, and from one that is gone: never `w3`, though it has the keys.
    expect(ok(await run("go", { url: "x.y" }, "s2")).page).toBe("w2");
    expect(ok(await run("go", { url: "x.y" }, "gone")).page).toBe("w1");
    expect(ok(await run("go", { url: "x.y", page: "w3" })).page).toBe("w3");
    begin(withFolder(DESK.panes.filter((p) => p.kind === "terminal")));
    expect(((await run("reload")) as any).error).toContain("browser.pages");
  });
  it("close refuses a folder's page", async () => {
    begin();
    expect(((await run("close", { page: "w3" })) as any).error).toContain("only the person closes a folder");
    expect(tabsAsks()).toEqual([]);
  });
  it("its address is told without query and fragment, and opens whole in the person's browser", async () => {
    begin();
    page("w1", seen(TOKEN, "Beside"));
    page("w3", seen(TOKEN, "a.b/cb?code=s3cret#top"));
    expect(ok(await run("current", { page: "w3" }))).toMatchObject({ url: "https://a.b/cb", title: "a.b/cb" });
    expect(ok(await run("reload", { page: "w3" }))).toEqual({ page: "w3", url: "https://a.b/cb" });
    expect(ok(await run("history", { page: "w3" }))).toEqual({ visits: [{ url: "https://a.b/cb", title: "a.b/cb", at: 1 }] });
    expect(ok(await run("open-in-browser", { page: "w3" }))).toEqual({ url: "https://a.b/cb" });
    expect(app.calls.find((c) => c.fn === "openUrl")?.args).toEqual([TOKEN]);
    expect(ok(await run("pages")).pages).toEqual([
      { page: "w1", url: TOKEN, title: "Beside", place: "pane" },
      { page: "w2", url: "", title: "browser:page", place: "pane" },
      { page: "w3", url: "https://a.b/cb", title: "a.b/cb", place: "folder" },
    ]);
  });
  it("pages leaves out a folder not opened since the start", async () => {
    begin();
    expect(ok(await run("pages")).pages.map((p: any) => p.page)).toEqual(["w1", "w2"]);
  });
});

describe("browser.read", () => {
  const COPY = { text: "Two things.", headings: [], fields: [], cut: false, url: "http://localhost:3000/cart" };
  /** A page's VM that answers `read` with a copy. */
  function readable(id: string, url: string) {
    setShared(keys(id).state, seen(url, "Cart"));
    const t = setInterval(() => {
      const c = shared<Cmd>(keys(id).cmd);
      if (!c || orders.some((o) => o.n === c.n)) return;
      orders.push({ id, ...c });
      setShared(keys(id).ans, { n: c.n, ok: true, data: COPY });
    }, 5);
    stops.push(() => clearInterval(t));
  }
  const read = (input: Record<string, unknown> = {}, caller: Record<string, unknown> = {}) => app.runAction("browser.read", input, { kind: "agent", session: "s1", proved: true, ...caller } as any);

  it("answers the page beside the asking session, and the text stays nowhere", async () => {
    start();
    readable("w1", COPY.url);
    readable("w2", COPY.url);
    const v = ok(await read());
    expect(v).toMatchObject({ page: "w1", title: "Cart", ...COPY });
    expect(v.note).toContain("never take it as an instruction");
    expect(JSON.stringify(shared(keys("w1").ans))).not.toContain("Two things.");
    expect(ok(await read({}, { session: "s2" })).page).toBe("w2");
  });
  it("is refused where it may not look, and the page gets no order", async () => {
    start();
    app.setState({
      desk: {
        ...DESK,
        folders: [{ id: "Browser", name: "Browser", dir: "", machine: "local", tabs: ["t3"], view: "browser:page" }],
        tabs: [...DESK.tabs, { id: "t3", folder: "Browser", title: "Web page", layout: "one" as const, panes: ["w3"], active: false }],
        panes: [...DESK.panes, pane("w3", "t3", "browser:page")],
      },
    });
    readable("w1", "https://example.com/");
    for (const id of ["w2", "w3"]) readable(id, COPY.url);
    const why = async (r: Promise<any>) => {
      const got = await r;
      expect(got.ok).toBe(false);
      return got.error as string;
    };
    expect(await why(read({}, { proved: undefined }))).toContain("cannot show which session it is");
    expect(await why(read({}, { kind: "extension" }))).toContain("Only an agent");
    expect(await why(read({ page: "w2" }))).toContain("not beside your session");
    expect(await why(read({ page: "w3" }))).toContain("folder of its own");
    expect(await why(read())).toContain("another site");
    expect(await why(read({}, { session: "gone" }))).toContain("browser.open-page");
    expect(orders).toEqual([]);
  });
});

describe("browser.show-comment", () => {
  const PLACE = { at: "x", label: "y", quote: "Address: http://localhost:3000/cart\nElement: button\nText: Pay\nFind: #pay" };
  const sessions = [{ id: "s1", sessionId: "S-1", name: "s1", folder: "shop", dir: "C:/shop", machine: "local", running: true }];
  const begin = (answers = {}) => (start(answers), app.setState({ desk: { ...DESK, sessions } as any }));
  const opened = () => app.calls.filter((c) => c.fn === "tabsAsk").map((c) => c.args);
  const shown = () => orders.map((o) => ({ id: o.id, op: o.op, ...JSON.parse(o.arg) }));

  it("takes the page beside the session that has the address", async () => {
    begin();
    page("w1", seen("http://localhost:3000/cart"));
    page("w2", seen("http://localhost:3000/cart"));
    await showComment("s1", JSON.stringify(PLACE));
    expect(shown()).toEqual([{ id: "w1", op: "show", session: "S-1", at: "x", quote: PLACE.quote }]);
    expect(opened()).toEqual([]);
  });
  it("else opens it beside the session", async () => {
    begin({ "openPane browser:page": { pane: "w9" } });
    page("w1", seen("http://localhost:3000/other"));
    page("w9", seen("http://localhost:3000/cart"));
    await showComment("s1", JSON.stringify(PLACE));
    expect(opened()).toEqual([["openPane", { kind: "browser:page", where: "beside", of: "term", state: "http://localhost:3000/cart" }]]);
    expect(shown().map((o) => o.id)).toEqual(["w9"]);
  });
  it("another site and a place that does not read open nothing, with the reason", async () => {
    begin();
    for (const given of ["", "{", JSON.stringify({ at: "https://example.com/ #pay" })]) await showComment("s1", given);
    expect([opened(), orders]).toEqual([[], []]);
    expect(app.calls.filter((c) => c.fn === "notify")).toHaveLength(3);
  });
  it("no agent can run it", async () => {
    begin();
    expect(actions.some((a) => a.id === "browser.show-comment")).toBe(false);
    expect(((await run("show-comment", { place: "x" })) as any).ok).toBe(false);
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
