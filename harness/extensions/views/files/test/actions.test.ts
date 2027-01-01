// The Files actions an agent runs (views/actions.ts): each one's input and its effect, a refusal each, and that the
// descriptors in code are the ones orrery.toml holds.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Agent, Caller, DeskPane } from "@getorrery/app";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { ACTIONS, PANE_SAVE, resolvePath, serveActions, sessionOf, WRITE } from "../views/actions";
import { EDITOR, openOf } from "../views/files";

const agent = (id: string, cwd: string, machine = "local"): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine, state: "running" });
const SHOP = agent("t-01", "/p/shop");
const API = agent("t-02", "/p/api");
const asApi: Caller = { kind: "agent", session: "t-02" };
const asShop: Caller = { kind: "agent", session: "t-01" };

const item = (path: string, dirty = false) => ({ id: path, title: path, props: { path, root: path.startsWith("/p/api") ? "/p/api" : "/p/shop" }, ...(dirty ? { dirty } : {}) });
const files: DeskPane = {
  id: "pane-1",
  tab: "tab-1",
  kind: EDITOR,
  title: "Files",
  focused: true,
  items: [item("/p/api/a.ts", true), item("/p/api/b.ts"), item("/p/shop/c.ts")],
  item: "/p/api/a.ts",
};
const desk = { folders: [], tabs: [], panes: [files], sessions: [] };

let d: Double | undefined;
let stop: (() => void) | undefined;
const tree = { shown: vi.fn(() => "/p/api" as string | undefined), reveal: vi.fn(), changed: vi.fn() };

/** The double with the asking sessions and `answers`, the actions served over it. */
function setup(answers: Record<string, unknown> = {}, shown: string | undefined = "/p/api") {
  tree.shown.mockReturnValue(shown);
  tree.reveal.mockClear();
  tree.changed.mockClear();
  d = createDouble({ state: { agents: [SHOP, API], focused: SHOP, desk }, answers }).install();
  stop = serveActions(tree);
  return d;
}
afterEach(() => {
  stop?.();
  d?.uninstall();
  d = stop = undefined;
});

const ran = (name: string) => d!.calls.filter((c) => c.fn === "run" && c.args[0] === name).map((c) => c.args[1]);
const asked = (what: string) => d!.calls.filter((c) => c.fn === "tabsAsk" && c.args[0] === what).map((c) => c.args[1] as Record<string, any>);
const entries = (...names: string[]) => names.map((name) => ({ name, kind: "file" as const }));
const call = (id: string, input: Record<string, unknown>, caller: Caller = asApi) => d!.runAction(`files.${id}`, input, caller);
/** The text a refused call says. */
const why = (r: Awaited<ReturnType<typeof call>>) => (r.ok ? "" : "refused" in r ? `${r.refused.why} ${r.refused.fix}` : r.error);

// ── The two descriptions agree ──────────────────────────────────────────────

type Fields = Record<string, { type: string; optional: boolean }>;
/** What orrery.toml's `[action.<id>]` tables hold: just the forms that file uses (strings, booleans, inline tables). */
function manifest() {
  const out: Record<string, { title?: string; description?: string; exposed?: boolean; input: Fields; returns: Fields }> = {};
  let at: string[] = [];
  const value = (v: string): any => {
    if (v.startsWith("{")) {
      const o: Record<string, unknown> = {};
      for (const [, k, x] of v.slice(1, -1).matchAll(/(\w+)\s*=\s*("[^"]*"|true|false)/g)) o[k] = JSON.parse(x);
      return o;
    }
    return JSON.parse(v);
  };
  for (const raw of readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const head = /^\[(.+)\]$/.exec(line);
    if (head) {
      at = head[1].split(".");
      if (at[0] === "action") out[at[1]] ??= { input: {}, returns: {} };
      continue;
    }
    if (at[0] !== "action") continue;
    const [, k, v] = /^([\w-]+)\s*=\s*(.*)$/.exec(line)!;
    const a = out[at[1]];
    if (at.length === 2) (a as any)[k] = value(v);
    else {
      const f = value(v);
      (a as any)[at[2]][k] = typeof f === "string" ? { type: f, optional: false } : { type: f.type, optional: !!f.optional };
    }
  }
  return out;
}
const fieldsOf = (f: Record<string, any> = {}): Fields =>
  Object.fromEntries(Object.entries(f).map(([k, v]) => [k, typeof v === "string" ? { type: v, optional: false } : { type: v.type, optional: !!v.optional }]));

describe("descriptors", () => {
  it("are the same in orrery.toml and in code, and every one is exposed", () => {
    const m = manifest();
    expect(Object.keys(m).sort()).toEqual(ACTIONS.map((a) => a.id.replace(/^files\./, "")).sort());
    for (const a of ACTIONS) {
      const t = m[a.id.replace(/^files\./, "")];
      expect([a.id, t.title, t.description, t.exposed, t.input, t.returns]).toEqual([a.id, a.title, a.description, true, fieldsOf(a.input), fieldsOf(a.returns)]);
      expect(a.exposed).toBe(true);
    }
  });
  it("keep the pane's half out of the manifest and not exposed", () => {
    expect(PANE_SAVE.exposed).toBeFalsy();
    expect(manifest()["pane-save"]).toBeUndefined();
  });
});

describe("the session and the path", () => {
  it("is the asking terminal's folder, else the focused one; an unknown terminal is refused", () => {
    expect(sessionOf(asApi, [SHOP, API], SHOP).root).toBe("/p/api");
    expect(sessionOf({ kind: "agent" }, [SHOP, API], SHOP).root).toBe("/p/shop");
    expect(() => sessionOf({ kind: "agent", session: "t-99" }, [SHOP, API], SHOP)).toThrow(/No session t-99/);
    expect(() => sessionOf({ kind: "agent" }, [SHOP, API], null)).toThrow(/No session is focused/);
  });
  it("is relative to the folder, absolute only inside it, never a step out", () => {
    expect(resolvePath("/p/api", "src/a.ts")).toBe("/p/api/src/a.ts");
    expect(resolvePath("/p/api", "./a.ts")).toBe("/p/api/a.ts");
    expect(resolvePath("/p/api", "/p/api/a.ts")).toBe("/p/api/a.ts");
    expect(resolvePath("C:\\p\\api", "src/a.ts")).toBe("C:\\p\\api\\src\\a.ts");
    expect(() => resolvePath("/p/api", "../shop/c.ts")).toThrow(/outside the session's folder/);
    expect(() => resolvePath("/p/api", "/etc/passwd")).toThrow(/outside/);
    expect(() => resolvePath("/p/api", ".")).toThrow(/outside/);
    expect(resolvePath("/p/api", ".", true)).toBe("/p/api");
    expect(() => resolvePath("/p/api", "  ")).toThrow(/empty/);
  });
});

// ── One test a action ───────────────────────────────────────────────────────

describe("files.open", () => {
  it("opens the file of the asking session's folder, at a line, and refuses outside it, a folder, and a missing file", async () => {
    setup({ "list /p/api/src": [...entries("a.ts"), { name: "lib", kind: "dir" }] });
    expect(await call("open", { path: "src/a.ts", line: 3 })).toEqual({ ok: true, value: { path: "/p/api/src/a.ts" } });
    const [open] = asked("openItem");
    expect(open.item.id).toBe("/p/api/src/a.ts");
    expect(openOf(open.item)).toMatchObject({ path: "/p/api/src/a.ts", root: "/p/api", line: 3 });
    expect(why(await call("open", { path: "../shop/c.ts" }))).toMatch(/outside the session's folder/);
    expect(why(await call("open", { path: "src/lib" }))).toMatch(/is a folder/);
    expect(why(await call("open", { path: "src/none.ts" }))).toMatch(/does not exist/);
    expect(why(await call("open", { path: "src/a.ts", line: 0 }))).toMatch(/counts from 1/);
    expect(asked("openItem")).toHaveLength(1);
  });
  it("acts on the focused session when the call has none", async () => {
    setup({ "list /p/shop": entries("c.ts") });
    await call("open", { path: "c.ts" }, { kind: "agent" });
    expect(asked("openItem")[0].item.props.root).toBe("/p/shop");
  });
});

describe("files.reveal-in-tree", () => {
  it("selects the row when the tree shows the session's folder, else says to focus it", async () => {
    setup({ "list /p/api/src": entries("a.ts"), "list /p/shop": entries("c.ts") });
    expect(await call("reveal-in-tree", { path: "src/a.ts" })).toEqual({ ok: true, value: { path: "/p/api/src/a.ts" } });
    expect(tree.reveal).toHaveBeenCalledWith("/p/api/src/a.ts");
    expect(why(await call("reveal-in-tree", { path: "c.ts" }, asShop))).toMatch(/Focus this session's tab/);
    expect(tree.reveal).toHaveBeenCalledTimes(1);
  });
});

describe("files.list-open", () => {
  it("lists this session's open files with their unsaved flag, not another session's", async () => {
    setup();
    expect(await call("list-open", {})).toEqual({
      ok: true,
      value: { files: [{ path: "/p/api/a.ts", unsaved: true }, { path: "/p/api/b.ts", unsaved: false }] },
    });
    expect(await call("list-open", {}, asShop)).toEqual({ ok: true, value: { files: [{ path: "/p/shop/c.ts", unsaved: false }] } });
  });
});

describe("files.close", () => {
  it("closes a saved file, refuses one with unsaved edits and one that is not open", async () => {
    setup();
    expect(await call("close", { path: "b.ts" })).toEqual({ ok: true, value: { path: "/p/api/b.ts" } });
    expect(asked("closeItem")).toEqual([{ pane: "pane-1", item: "/p/api/b.ts" }]);
    expect(why(await call("close", { path: "a.ts" }))).toMatch(/unsaved edits.*files\.save/);
    expect(why(await call("close", { path: "zzz.ts" }))).toMatch(/not open/);
    expect(asked("closeItem")).toHaveLength(1);
  });
});

describe("files.save", () => {
  it("asks the pane that holds the text, and says what it refused", async () => {
    setup({ "run files.pane-save": { path: "/p/api/a.ts", saved: true } });
    expect(await call("save", { path: "a.ts" })).toEqual({ ok: true, value: { path: "/p/api/a.ts", saved: true } });
    expect(ran("files.pane-save")).toEqual([{ path: "/p/api/a.ts" }]);
    d!.answers["run files.pane-save"] = refuse("a.ts changed on disk since it was read.", "Pick which version to keep.");
    expect(why(await call("save", { path: "a.ts" }))).toMatch(/changed on disk.*Pick which version/);
    expect(why(await call("save", { path: "nope.ts" }))).toMatch(/not open in a Files pane/);
    d!.answers["run files.pane-save"] = fail("files.pane-save is not a command");
    expect(why(await call("save", { path: "a.ts" }))).toMatch(/not a command/);
  });
});

describe("files.write", () => {
  const ext: Caller = { kind: "extension" };
  const write = (path: string, text?: string, base = "old") => call("write", { root: "/p/api", path, base, ...(text === undefined ? {} : { text }) }, ext);
  it("writes for another view while the file holds what it read; with no text it only answers", async () => {
    setup({ "read /p/api/b.ts": "old" });
    expect(await write("b.ts")).toEqual({ ok: true, value: { written: false } });
    expect(d!.writes).toEqual([]);
    expect(await write("b.ts", "new")).toEqual({ ok: true, value: { written: true } });
    expect(d!.writes).toContainEqual({ path: "/p/api/b.ts", text: "new" });
  });
  it("leaves a file with unsaved edits in a pane, or another text on disk, and says so", async () => {
    setup({ "read /p/api/a.ts": "old", "read /p/api/b.ts": "the agent's" });
    expect(await write("a.ts", "new")).toMatchObject({ ok: true, value: { written: false, why: expect.stringContaining("unsaved edits") } });
    expect(await write("b.ts", "new")).toMatchObject({ ok: true, value: { written: false, why: expect.stringContaining("changed on disk") } });
    expect(d!.writes).toEqual([]);
  });
  it("writes nothing for a view that read the file on another machine than the session in front", async () => {
    setup({ "read /p/api/b.ts": "old" });
    expect(await call("write", { root: "/p/api", path: "b.ts", base: "old", text: "new", machine: "mac" }, ext)).toMatchObject({ ok: true, value: { written: false, why: expect.stringContaining("on mac") } });
    expect(d!.writes).toEqual([]);
  });
  it("refuses a path outside its root and a call without base, and is no agent's", async () => {
    setup({ "read /p/shop/c.ts": "old" });
    expect(why(await write("../shop/c.ts", "new"))).toMatch(/outside/);
    expect(why(await write("/p/shop/c.ts", "new"))).toMatch(/outside/);
    expect((await call("write", { root: "/p/api", path: "b.ts", text: "new" }, ext)).ok).toBe(false);
    expect(d!.writes).toEqual([]);
    expect(WRITE.exposed).toBeFalsy();
    expect(manifest().write).toBeUndefined();
  });
});

describe("files.new-file", () => {
  it("writes an empty file in an existing folder, refusing a taken name, a missing folder and a path outside", async () => {
    setup({ "list /p/api": entries("a.ts") });
    expect(await call("new-file", { path: "x.ts" })).toEqual({ ok: true, value: { path: "/p/api/x.ts" } });
    expect(d!.writes).toEqual([{ path: "/p/api/x.ts", text: "" }]);
    expect(tree.changed).toHaveBeenCalledWith("/p/api");
    expect(why(await call("new-file", { path: "A.ts" }))).toMatch(/already there/);
    expect(why(await call("new-file", { path: "nope/x.ts" }))).toMatch(/files\.new-folder/);
    expect(why(await call("new-file", { path: "../shop/x.ts" }))).toMatch(/outside/);
    expect(d!.writes).toHaveLength(1);
  });
});

describe("files.new-folder", () => {
  it("makes one folder through the app's command, refusing a taken name and a path outside", async () => {
    setup({ "list /p/api": entries("a.ts") });
    expect(await call("new-folder", { path: "lib" })).toEqual({ ok: true, value: { path: "/p/api/lib" } });
    expect(ran("fs.mkdir")).toEqual([["/p/api/lib"]]);
    expect(why(await call("new-folder", { path: "a.ts" }))).toMatch(/already there/);
    expect(why(await call("new-folder", { path: "../lib" }))).toMatch(/outside/);
    expect(ran("fs.mkdir")).toHaveLength(1);
  });
});

describe("files.rename", () => {
  it("renames in place and answers the new path, refusing a taken name, a name with a slash and a missing file", async () => {
    setup({ "list /p/api": entries("a.ts", "b.ts") });
    expect(await call("rename", { path: "a.ts", name: "c.ts" })).toEqual({ ok: true, value: { path: "/p/api/c.ts" } });
    expect(ran("fs.rename")).toEqual([["/p/api/a.ts", "/p/api/c.ts"]]);
    expect(why(await call("rename", { path: "a.ts", name: "b.ts" }))).toMatch(/already there/);
    expect(why(await call("rename", { path: "a.ts", name: "x/y.ts" }))).toMatch(/no \//);
    expect(why(await call("rename", { path: "zzz.ts", name: "q.ts" }))).toMatch(/does not exist/);
    expect(ran("fs.rename")).toHaveLength(1);
  });
});

describe("files.delete", () => {
  it("deletes only when confirmed, and never outside the folder", async () => {
    setup({ "list /p/api": entries("a.ts") });
    expect(why(await call("delete", { path: "a.ts", confirm: false }))).toMatch(/cannot be undone.*confirm set to true/);
    expect(ran("fs.remove")).toEqual([]);
    expect(await call("delete", { path: "a.ts", confirm: true })).toEqual({ ok: true, value: { path: "/p/api/a.ts" } });
    expect(ran("fs.remove")).toEqual([["/p/api/a.ts"]]);
    expect(why(await call("delete", { path: "../shop/c.ts", confirm: true }))).toMatch(/outside/);
    expect(ran("fs.remove")).toHaveLength(1);
  });
});

describe("files.copy-path", () => {
  it("copies the absolute path, or the folder's when none is given, and refuses outside", async () => {
    setup();
    expect(await call("copy-path", { path: "src/a.ts" })).toEqual({ ok: true, value: { path: "/p/api/src/a.ts" } });
    expect(await call("copy-path", {})).toEqual({ ok: true, value: { path: "/p/api" } });
    expect(ran("clipboard")).toEqual([["/p/api/src/a.ts"], ["/p/api"]]);
    expect(why(await call("copy-path", { path: "/etc" }))).toMatch(/outside/);
  });
});

describe("files.reveal-in-file-manager", () => {
  it("shows it on this computer, and refuses a session on another machine", async () => {
    setup();
    expect(await call("reveal-in-file-manager", { path: "a.ts" })).toEqual({ ok: true, value: { path: "/p/api/a.ts" } });
    expect(ran("reveal")).toEqual([["/p/api/a.ts"]]);
    d!.setState({ agents: [SHOP, agent("t-02", "/p/api", "build-box")] });
    expect(why(await call("reveal-in-file-manager", {}))).toMatch(/build-box/);
    expect(ran("reveal")).toHaveLength(1);
  });
});

describe("a session on another machine than the tree reads", () => {
  it("is refused, and nothing is read or written", async () => {
    setup({ "list /p/api": entries("a.ts") });
    d!.setState({ agents: [SHOP, agent("t-02", "/p/api", "build-box")] });
    const inputs = { open: { path: "a.ts" }, "reveal-in-tree": { path: "a.ts" }, "new-file": { path: "b.ts" }, "new-folder": { path: "b" }, rename: { path: "a.ts", name: "b.ts" }, delete: { path: "a.ts", confirm: true }, "show-changes": { path: "a.ts" } };
    for (const [id, input] of Object.entries(inputs)) expect(why(await call(id, input)), id).toMatch(/Focus a session on build-box/);
    expect(d!.calls.filter((c) => ["run", "listDir", "tabsAsk"].includes(c.fn))).toEqual([]);
    // In front, it is the one the tree reads.
    d!.setState({ focused: agent("t-02", "/p/api", "build-box") });
    expect((await call("open", { path: "a.ts" })).ok).toBe(true);
  });
});

describe("files.show-changes, show-preview, show-blame, show-history", () => {
  const committed = (name: string) => ({ [`exec git --no-optional-locks show HEAD:./${name}`]: execOk("old\n") });

  it("open the file in the form asked", async () => {
    setup({ "list /p/api": entries("a.ts", "README.md"), ...committed("a.ts"), ...committed("README.md") });
    expect(await call("show-changes", { path: "a.ts" })).toEqual({ ok: true, value: { path: "/p/api/a.ts", view: "changes" } });
    expect(await call("show-blame", { path: "a.ts" })).toEqual({ ok: true, value: { path: "/p/api/a.ts", view: "blame" } });
    expect(await call("show-history", { path: "a.ts" })).toEqual({ ok: true, value: { path: "/p/api/a.ts", view: "history" } });
    expect(await call("show-preview", { path: "README.md" })).toEqual({ ok: true, value: { path: "/p/api/README.md", view: "preview" } });
    expect(asked("openItem").map((a) => openOf(a.item).form)).toEqual(["changes", "blame", "history", "preview"]);
  });
  it("refuse a file no commit holds, and a preview of what is not Markdown", async () => {
    setup({ "list /p/api": entries("a.ts", "new.ts"), ...committed("a.ts"), "exec git --no-optional-locks show HEAD:./new.ts": execOk("", 128) });
    expect(why(await call("show-changes", { path: "new.ts" }))).toMatch(/No commit holds new\.ts/);
    expect(why(await call("show-blame", { path: "new.ts" }))).toMatch(/No commit holds/);
    expect(why(await call("show-history", { path: "new.ts" }))).toMatch(/No commit holds/);
    expect(why(await call("show-preview", { path: "a.ts" }))).toMatch(/not a Markdown file/);
    expect(why(await call("show-changes", { path: "../shop/c.ts" }))).toMatch(/outside/);
    expect(asked("openItem")).toEqual([]);
  });
});
