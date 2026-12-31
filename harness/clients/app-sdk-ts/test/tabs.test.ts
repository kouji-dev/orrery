import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { desk, type DeskState, type DeskPane } from "../src/index";
import { createDouble, refuse, type Double } from "../src/testing";

// Two folders (shop, docs), three tabs (one outside any folder), four panes, one session.
const DESK: DeskState = {
  folders: [
    { id: "shop", name: "shop", dir: "/shop", machine: "local", tabs: ["t1"] },
    { id: "docs", name: "docs", dir: "/docs", machine: "local", tabs: ["t2"] },
  ],
  tabs: [
    { id: "t1", folder: "shop", title: "a", layout: "row", panes: ["p1", "p2"], active: true },
    { id: "t2", folder: "docs", title: "b", layout: "one", panes: ["p3"], active: false },
    { id: "t3", title: "c", layout: "one", panes: ["p4"], active: false },
  ],
  panes: [
    pane("p1", "t1", "editor"),
    pane("p2", "t1", "web"),
    pane("p3", "t2", "editor"),
    pane("p4", "t3", "terminal", "s1"),
  ],
  sessions: [{ id: "s1", name: "claude", dir: "/shop", machine: "local", folder: "shop", running: true, agent: "claude" }],
  folder: "shop",
  tab: "t1",
};

function pane(id: string, tab: string, kind: string, session?: string): DeskPane {
  return { id, tab, kind, title: id, items: [], focused: false, session };
}

let app: Double;
beforeEach(() => {
  app = createDouble({ state: { desk: DESK } }).install();
});
afterEach(() => app.uninstall());

describe("desk finders", () => {
  it("lists folders, tabs, panes and sessions, filtered by their parent", () => {
    expect(desk.folders().map((f) => f.id)).toEqual(["shop", "docs"]);
    expect(desk.tabs().length).toBe(3);
    expect(desk.tabs("shop").map((t) => t.id)).toEqual(["t1"]);
    expect(desk.panes("t1").map((p) => p.id)).toEqual(["p1", "p2"]);
    expect(desk.sessions("shop").map((s) => s.id)).toEqual(["s1"]);
  });

  it("reads the ids in front when no id is given, and finds by id", () => {
    expect(desk.folder()?.id).toBe("shop");
    expect(desk.tab()?.id).toBe("t1");
    expect(desk.folder("docs")?.id).toBe("docs");
    expect(desk.tab("nope")).toBeUndefined();
    expect(desk.pane("p2")?.kind).toBe("web");
  });

  it("findPanes matches every field given", () => {
    expect(desk.findPanes({ kind: "editor" }).map((p) => p.id)).toEqual(["p1", "p3"]);
    expect(desk.findPanes({ folder: "shop" }).map((p) => p.id)).toEqual(["p1", "p2"]);
    expect(desk.findPanes({ kind: "editor", folder: "docs" }).map((p) => p.id)).toEqual(["p3"]);
    expect(desk.findPanes({ session: "s1" }).map((p) => p.id)).toEqual(["p4"]);
  });

  it("goes up from a pane, a tab or a session to its tab, folder and session", () => {
    expect(desk.tabOf("p3")?.id).toBe("t2");
    expect(desk.folderOf("p3")?.id).toBe("docs");
    expect(desk.folderOf("t1")?.id).toBe("shop");
    expect(desk.folderOf("s1")?.id).toBe("shop");
    expect(desk.folderOf("t3")).toBeUndefined();
    expect(desk.sessionOf("p4")?.id).toBe("s1");
    expect(desk.sessionOf("p1")).toBeUndefined();
  });

  it("is empty outside the desktop app (no desk in state)", () => {
    app.uninstall();
    app = createDouble().install();
    expect(desk.folders()).toEqual([]);
    expect(desk.folder()).toBeUndefined();
    expect(desk.pane()).toBeUndefined();
  });
});

describe("desk.pane() own pane", () => {
  it("reads its own pane from props().__pane, with saved state and shown", () => {
    app.setSelf({ ...pane("p1", "t1", "editor"), shown: true, state: "saved-x" });
    expect(desk.pane()?.id).toBe("p1");
    expect(desk.self.saved()).toBe("saved-x");
    expect(desk.self.shown()).toBe(true);
    app.setSelf({ ...pane("p1", "t1", "editor"), shown: false });
    expect(desk.self.shown()).toBe(false);
  });

  it("tells every view, a pane's or not, whether it is shown, as the host says (audit P2)", () => {
    // A host that says nothing (an older app) leaves the view shown: one that waits to be shown would never load.
    expect(desk.self.shown()).toBe(true);
    app.setShown(true);
    expect(desk.self.shown()).toBe(true);
    app.setShown(false);
    expect(desk.self.shown()).toBe(false);
    // A pane is shown only while the host and the shell both say so: a minimized window hides a pane in front.
    app.setSelf({ ...pane("p1", "t1", "editor"), shown: true });
    expect(desk.self.shown()).toBe(false);
    app.setShown(true);
    expect(desk.self.shown()).toBe(true);
    app.setSelf({ ...pane("p1", "t1", "editor"), shown: false });
    expect(desk.self.shown()).toBe(false);
  });

  it("refuses every self call outside a pane, with the fix, and makes no ask", async () => {
    const r = await desk.self.setTitle("x");
    expect(r).toEqual({
      ok: false,
      refused: { why: "this view is not a pane", fix: "declare it under [pane.<id>] in its orrery.toml" },
    });
    expect(app.calls.some((c) => c.fn === "tabsAsk")).toBe(false);
  });
});

describe("desk calls", () => {
  it("openPane asks the tabs op with the kind and the options, and answers the pane", async () => {
    const r = await desk.openPane("editor", { where: "beside", once: "tab", props: { path: "a.ts" } });
    expect(r).toEqual({ ok: true, value: { pane: "pane-editor" } });
    expect(app.calls).toContainEqual({
      fn: "tabsAsk",
      args: ["openPane", { kind: "editor", where: "beside", once: "tab", props: { path: "a.ts" } }],
    });
  });

  it("openItem sends the item, and takes the answer from the table", async () => {
    app.answers["openItem editor"] = { pane: "p9" };
    const r = await desk.openItem("editor", { id: "a.ts", title: "a.ts" }, { once: "folder" });
    expect(r).toEqual({ ok: true, value: { pane: "p9" } });
    expect(app.calls).toContainEqual({
      fn: "tabsAsk",
      args: ["openItem", { kind: "editor", item: { id: "a.ts", title: "a.ts" }, once: "folder" }],
    });
  });

  it("openFolder sends the kind, the name and the state, and answers the folder and its pane", async () => {
    const r = await desk.openFolder("board:issues", { title: "Issues", state: "open" });
    expect(r).toEqual({ ok: true, value: { folder: "folder-board:issues", pane: "pane-board:issues" } });
    expect(app.calls).toContainEqual({
      fn: "tabsAsk",
      args: ["openFolder", { kind: "board:issues", title: "Issues", state: "open" }],
    });
    app.answers["openFolder board:issues"] = refuse("12 folders are the most", "delete one first");
    expect(await desk.openFolder("board:issues")).toEqual({ ok: false, refused: { why: "12 folders are the most", fix: "delete one first" } });
  });

  it("a folder an extension fills names its pane kind; a folder of sessions has none", () => {
    app.setState({ desk: { ...DESK, folders: [DESK.folders[0], { ...DESK.folders[1], view: "board:issues" }] } });
    expect(desk.folders().map((f) => f.view)).toEqual([undefined, "board:issues"]);
    expect(desk.folderOf("p3")?.view).toBe("board:issues");
  });

  it("pane and item calls send the ids the app keys them by", async () => {
    await desk.closePane("p1");
    await desk.movePane("p1");
    await desk.closeItem("p1", "a.ts");
    expect(app.calls.filter((c) => c.fn === "tabsAsk").map((c) => c.args)).toEqual([
      ["closePane", { pane: "p1" }],
      ["movePane", { pane: "p1", tab: undefined }],
      ["closeItem", { pane: "p1", item: "a.ts" }],
    ]);
  });

  it("a refusal from the app comes back as a value", async () => {
    app.answers["closeItem p1 a.ts"] = refuse("unsaved changes", "save the item first");
    const r = await desk.closeItem("p1", "a.ts");
    expect(r).toEqual({ ok: false, refused: { why: "unsaved changes", fix: "save the item first" } });
  });

  it("the pane's own calls carry its id", async () => {
    app.setSelf({ ...pane("p1", "t1", "editor"), shown: true });
    await desk.self.setTitle("New");
    await desk.self.setBadge(undefined);
    await desk.self.save("line 4");
    await desk.self.updateItem("a.ts", { dirty: true });
    expect(app.calls.filter((c) => c.fn === "tabsAsk").map((c) => c.args)).toEqual([
      ["setPane", { pane: "p1", title: "New" }],
      ["setPane", { pane: "p1", badge: null }],
      ["setPane", { pane: "p1", state: "line 4" }],
      ["updateItem", { pane: "p1", item: "a.ts", dirty: true }],
    ]);
  });
});
