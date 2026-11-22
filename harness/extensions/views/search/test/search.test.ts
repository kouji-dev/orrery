import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { gitGrepArgs, MAX, parseMatches, rgArgs, search } from "../views/search";

describe("parseMatches", () => {
  it("reads path, line and text, without rg's ./ and Windows' \\r", () => {
    expect(parseMatches("./src/a.ts:12:  const login = 1;\r\n.\\b c.md:3:Login here\n").matches).toEqual([
      { path: "src/a.ts", line: 12, text: "const login = 1;" },
      { path: "b c.md", line: 3, text: "Login here" },
    ]);
  });

  it("keeps the first matches and says the rest was cut", () => {
    const out = Array.from({ length: MAX + 3 }, (_, i) => `a.ts:${i + 1}:x`).join("\n");
    const r = parseMatches(out);
    expect([r.matches.length, r.capped]).toEqual([MAX, true]);
    expect(parseMatches("").matches).toEqual([]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const RG = `exec rg ${rgArgs("login").join(" ")}`;
  const GG = `exec git ${gitGrepArgs("login").join(" ")}`;

  it("searches with rg in the agent's folder", async () => {
    app = createDouble({ answers: { [RG]: execOk("./a.ts:1:login\n") } }).install();
    expect(await search("/p", "login")).toEqual({ ok: true, tool: "rg", matches: [{ path: "a.ts", line: 1, text: "login" }], capped: false });
    expect(app.calls[0].args[2]).toEqual({ cwd: "/p" });
  });

  it("reads rg's exit 1 as no match", async () => {
    app = createDouble({ answers: { [RG]: execOk("", 1) } }).install();
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "rg", matches: [] });
  });

  it("falls back to git grep when rg is missing or refused", async () => {
    app = createDouble({ answers: { [RG]: fail("`rg` was not found on this machine's PATH"), [GG]: execOk("a.ts:2:login\n") } }).install();
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "git grep", matches: [{ path: "a.ts", line: 2 }] });
    app.answers[RG] = refuse("`search` may not run `rg`", 'add "rg" to [requires] spawn');
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "git grep" });
  });

  it("says what to install when rg is missing outside a git repository", async () => {
    app = createDouble({
      answers: { [RG]: fail("`rg` was not found"), [GG]: execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") },
    }).install();
    expect(await search("/tmp", "login")).toMatchObject({ ok: false, fix: expect.stringContaining("ripgrep") });
  });

  it("shows rg's own error, such as a bad pattern, without trying git grep", async () => {
    app = createDouble({ answers: { [RG]: execOk("", 2, "rg: error parsing flag -e") } }).install();
    expect(await search("/p", "login")).toEqual({ ok: false, why: "rg: error parsing flag -e", fix: "Fix what it says, then press r." });
    expect(app.calls).toHaveLength(1);
  });
});
