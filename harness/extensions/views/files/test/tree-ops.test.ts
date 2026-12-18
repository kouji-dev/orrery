import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  badName,
  copyText,
  createFile,
  createFolder,
  deletePath,
  deleteQuestion,
  inside,
  loadDir,
  namesIn,
  removePath,
  renamePath,
  revealPath,
  targetDir,
  type Listing,
} from "../views/files";

describe("inside", () => {
  it("is under the folder, never the folder itself nor a step out of it", () => {
    expect(inside("/p", "/p/a.ts")).toBe(true);
    expect(inside("C:\\p", "C:\\p\\src\\a.ts")).toBe(true);
    expect(inside("/p", "/p")).toBe(false);
    expect(inside("/p", "/q/a.ts")).toBe(false);
    expect(inside("/p", "/pp/a.ts")).toBe(false);
    expect(inside("/p", "/p/../q/a.ts")).toBe(false);
  });
});

describe("badName", () => {
  it("takes a plain name, and says why not otherwise", () => {
    expect(badName("a.ts", ["b.ts"])).toBe("");
    expect(badName("  ")).toMatch(/Type a name/);
    expect(badName("..")).toMatch(/another name/);
    expect(badName("src/a.ts")).toMatch(/no \//);
    expect(badName("a?.ts")).toMatch(/cannot hold/);
    expect(badName("A.TS", ["a.ts"])).toMatch(/already there/);
  });
});

describe("targetDir and namesIn", () => {
  const listings = new Map<string, Listing>([
    ["/p", { ok: true, entries: [{ name: "src", kind: "dir" }, { name: "a.ts", kind: "file" }] }],
    ["/p/src", { ok: false, why: "x", fix: "y" }],
  ]);
  it("puts a new entry in the selected folder, beside the selected file, else in the root", () => {
    expect(targetDir("/p", "/p/src", listings)).toBe("/p/src");
    expect(targetDir("/p", "/p/a.ts", listings)).toBe("/p");
    expect(targetDir("/p", null, listings)).toBe("/p");
    expect(targetDir("/p", "/p/src\0…", listings)).toBe("/p");
  });
  it("lists the names read, none for a folder that failed", () => {
    expect(namesIn("/p", listings)).toEqual(["src", "a.ts"]);
    expect(namesIn("/p/src", listings)).toEqual([]);
  });
});

describe("changing the tree, with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("makes a new file as an empty write", async () => {
    app = createDouble().install();
    expect(await createFile("/p", "/p/src", " b.ts ")).toEqual({ ok: true });
    expect(app.writes).toEqual([{ path: "/p/src/b.ts", text: "" }]);
  });

  it("refuses a path outside the agent's folder before any call", async () => {
    app = createDouble().install();
    for (const r of [await createFile("/p", "/q", "a"), await createFolder("/p", "/q", "a"), await renamePath("/p", "/q/a", "b"), await removePath("/p", "/p")]) {
      expect(r).toMatchObject({ ok: false, why: expect.stringContaining("outside") });
    }
    expect(app.calls).toEqual([]);
  });

  it("runs the app's commands for a folder, a rename, a delete, a copy and a reveal", async () => {
    app = createDouble().install();
    await createFolder("/p", "/p", "lib");
    await renamePath("/p", "/p/a.ts", "b.ts");
    await removePath("/p", "/p/old");
    await copyText("/p/a.ts");
    await revealPath("/p/a.ts");
    expect(app.calls.map((c) => c.args)).toEqual([
      ["fs.mkdir", ["/p/lib"]],
      ["fs.rename", ["/p/a.ts", "/p/b.ts"]],
      ["fs.remove", ["/p/old"]],
      ["clipboard", ["/p/a.ts"]],
      ["reveal", ["/p/a.ts"]],
    ]);
  });

  it("says to update an Orrery without the command, and passes a refusal on", async () => {
    app = createDouble({ answers: { "run fs.remove": fail("`fs.remove` is not a command: …") } }).install();
    expect(await removePath("/p", "/p/a")).toMatchObject({ ok: false, why: "This Orrery cannot delete yet.", fix: expect.stringContaining("Update Orrery") });
    app.answers["run fs.remove"] = refuse("`files` may not write `/p/a`", 'add "workspace" to [requires] write');
    expect(await removePath("/p", "/p/a")).toEqual({ ok: false, why: "`files` may not write `/p/a`", fix: 'add "workspace" to [requires] write' });
  });

  it("says what to do when the system denies a read", async () => {
    app = createDouble({ answers: { "list /p/secret": fail("Access is denied. (os error 5)") } }).install();
    expect(await loadDir("/p/secret")).toMatchObject({ ok: false, fix: expect.stringContaining("give it access") });
  });

  it("sorts a folder of 10 000 entries without dropping any", async () => {
    const entries = Array.from({ length: 10_000 }, (_, i) => ({ name: `f${i}.txt`, kind: "file" as const }));
    app = createDouble({ answers: { "list /p": entries } }).install();
    const l = await loadDir("/p");
    expect(l.ok && l.entries.length).toBe(10_000);
  });
});

describe("Delete's question (audit B18)", () => {
  it("asks to move to the trash first", () => {
    expect(deleteQuestion("a.ts", false)).toEqual({
      title: "Move a.ts to the trash?",
      text: "The file goes to the Recycle Bin or Trash, where it can be restored.",
      go: "Move to trash",
    });
    expect(deleteQuestion("src", true).text).toMatch(/^The folder and everything in it go to the Recycle Bin/);
  });

  it("once the trash failed, says why and that the delete is permanent", () => {
    const q = deleteQuestion("src", true, { why: "No trash on box.", fix: "" });
    expect(q).toEqual({
      title: "Delete src permanently?",
      text: "No trash on box. The folder and everything in it are deleted for good instead. This cannot be undone.",
      go: "Delete permanently",
    });
  });
});

describe("Delete's act (audit B18)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("moves to the trash, and deletes for good only when asked to", async () => {
    app = createDouble().install();
    expect(await deletePath("/p", "/p/a.ts", false)).toEqual({ ok: true });
    expect(await deletePath("/p", "/p/b.ts", true)).toEqual({ ok: true });
    expect(app.calls.map((c) => c.args)).toEqual([
      ["fs.trash", ["/p/a.ts"]],
      ["fs.remove", ["/p/b.ts"]],
    ]);
  });

  it("a trash refused (another machine) or missing (an older Orrery) deletes nothing and asks again", async () => {
    app = createDouble({ answers: { "run fs.trash": refuse("the agent runs on box", "delete it permanently instead") } }).install();
    expect(await deletePath("/p", "/p/a.ts", false)).toEqual({ ok: false, retry: true, why: "the agent runs on box", fix: "delete it permanently instead" });
    app.answers["run fs.trash"] = fail("`fs.trash` is not a command: …");
    expect(await deletePath("/p", "/p/a.ts", false)).toMatchObject({ ok: false, retry: true, why: "This Orrery cannot move to the trash yet." });
    expect(app.calls.map((c) => c.args[0])).toEqual(["fs.trash", "fs.trash"]);
  });

  it("refuses a path outside the agent's folder before any call, with no second question", async () => {
    app = createDouble().install();
    const r = await deletePath("/p", "/q/a", false);
    expect(r).toMatchObject({ ok: false, why: expect.stringContaining("outside") });
    expect("retry" in r).toBe(false);
    expect(app.calls).toEqual([]);
  });
});
