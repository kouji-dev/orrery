import { afterEach, describe, expect, it } from "vitest";
import { command, publishMenu, type MenuItem } from "../src/index";
import { createDouble, type Double } from "../src/testing";

// `publishMenu` (decision 0190 §5): a view's menu others add to, through the test double.
const item = (o: Partial<MenuItem> = {}): MenuItem => ({
  ext: "pr",
  extTitle: "Pull requests",
  title: "Open its pull requests",
  icon: "git",
  action: "pr.open",
  input: ["path"],
  stopped: false,
  ...o,
});

describe("publishMenu", () => {
  let app: Double;
  afterEach(() => app?.uninstall());

  it("lists the items added to it, whose when holds for the subject", () => {
    app = createDouble({ answers: { "menu file": [item(), item({ action: "pr.rs", when: "rs", input: [] })] } }).install();
    const m = publishMenu("file", { path: "string" });
    expect(app.calls[0]).toEqual({ fn: "publishMenu", args: ["file", { path: "string" }] });
    expect(m.items({ path: "src/a.ts" }).map((i) => i.action)).toEqual(["pr.open"]);
    expect(m.items({ path: "src/a.rs" }).map((i) => i.action)).toEqual(["pr.open", "pr.rs"]);
  });

  it("runs an item with only the subject's fields its action takes", async () => {
    app = createDouble({ answers: { "menu file": [item()] } }).install();
    let got: unknown;
    command({ id: "pr.open", title: "Open", description: "Opens it.", input: { path: "string" } }, (input, caller) => {
      got = [input, caller.kind];
      return { ok: 1 };
    });
    const m = publishMenu("file", { path: "string", line: "number" });
    const r = await m.run(m.items()[0], { path: "a.rs", line: 3 });
    expect(r).toEqual({ ok: true, value: { ok: 1 } });
    expect(got).toEqual([{ path: "a.rs" }, "menu"]);
  });

  it("refuses a stopped extension's item, saying how to start it", async () => {
    app = createDouble({ answers: { "menu file": [item({ stopped: true })] } }).install();
    const m = publishMenu("file", { path: "string" });
    const r = await m.run(m.items()[0], { path: "a.rs" });
    expect(r).toEqual({ ok: false, refused: { why: "Pull requests is turned off", fix: "turn it on in Extensions, then try again" } });
  });

  it("lists nothing when no extension adds to it", () => {
    app = createDouble().install();
    expect(publishMenu("file", { path: "string" }).items()).toEqual([]);
  });
});
