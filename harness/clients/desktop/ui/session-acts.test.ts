// The session actions' rules under node, no dependency: `node --test harness/clients/desktop/ui/session-acts.test.ts`
// (node 22.18+ strips the types).
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { FAILED, LATE, LATE_MS, LOOK, NOT_RENAMED, NOT_SAVED, TYPING_MS, forCaller, halfRenamed, late, listOf, markProblem, nameRefusal, notStarted, ours, renamedLine, resolve, showLine, showsOver, typing, undoRefusal, undoneLine, whoOf, workspaceRefusal } from "./session-acts.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const rows = [
  { id: "s-k3m9x2aa", name: "api", folder: "shop", dir: "C:/code/shop", branch: "main", machine: "box", run: "claude", shell: "pwsh", session: "conv-1", worktree: true },
  { id: "s-b7c2d4ee", name: "tests", folder: "gone" },
  { id: "n-0a1b2c3d", name: "scratch" },
];

test("list_gives_id_name_state_and_folder_and_the_callers_own_id", () => {
  const live = new Map([["api", "working"]]);
  const a = listOf(rows, live, ["shop", "home"], "tests");
  eq(a, { sessions: [{ id: "s-k3m9x2aa", name: "api", state: "working", folder: "shop" }, { id: "s-b7c2d4ee", name: "tests", state: "stopped", folder: "shop" }, { id: "n-0a1b2c3d", name: "scratch", state: "stopped", folder: "shop" }], current: "s-b7c2d4ee" }, "four fields a row; a folder that is gone, or none, reads as the first one");
  const json = JSON.stringify(a);
  eq(["conv-1", "C:/code", "main", "box", "claude", "pwsh"].filter((v) => json.includes(v)), [], "none of a row's directory, branch, machine, launcher, shell or conversation id");
  eq("current" in listOf(rows, live, ["shop"], undefined), false, "a view has no current");
  eq("current" in listOf(rows, live, ["shop"], "a plain terminal"), false, "a terminal that is no saved session has none");
});

test("list_of_200_sessions_and_200_tabs_is_under_2_ms", () => {
  const many = Array.from({ length: 200 }, (_, i) => ({ id: `s-${i}`, name: `session ${i}`, folder: `f${i % 9}` }));
  const live = new Map(many.map((s) => [s.name, "running"]));
  const folders = Array.from({ length: 9 }, (_, i) => `f${i}`);
  listOf(many, live, folders, "session 7");
  // @ts-ignore node's global
  const t = performance.now();
  for (let i = 0; i < 50; i++) listOf(many, live, folders, "session 7");
  // @ts-ignore node's global
  const each = (performance.now() - t) / 50;
  if (each >= 2) throw new Error(`listOf took ${each.toFixed(3)} ms`);
});

test("typing_is_a_key_within_5_s_or_keys_held_where_the_shell_cannot_see", () => {
  const at = 100_000;
  eq(typing({ now: at, lastKey: at - (TYPING_MS - 1), held: false, active: true }), true, "a key 4,999 ms ago");
  eq(typing({ now: at, lastKey: at - TYPING_MS, held: false, active: true }), false, "a key 5,000 ms ago");
  eq(typing({ now: at, lastKey: 0, held: false, active: true }), false, "no key yet");
  eq(typing({ now: at, lastKey: 0, held: true, active: true }), true, "a dialog, a name field, a view, a web pane or Orrery's own agent has the keys");
  eq(typing({ now: at, lastKey: at, held: true, active: false }), false, "nobody types in a window that is not the active one");
});

test("a_callers_line_never_replaces_the_persons_offer_and_only_a_rename_replaces_a_renames_undo", () => {
  eq([showsOver("person", "caller"), showsOver("person", "rename")], [false, false], "the person's Undo stays: the caller's line goes to the notices only");
  eq([showsOver(null, "caller"), showsOver("caller", "caller"), showsOver(null, "rename"), showsOver("caller", "rename")], [true, true, true, true], "over nothing, or over a Show or a view's notice");
  eq(showsOver("rename", "caller"), false, "a Show line or a view's notice does not take a rename's Undo away");
  eq(showsOver("rename", "rename"), true, "a newer rename's line does");
  eq([showsOver(null, "person"), showsOver("person", "person"), showsOver("caller", "person"), showsOver("rename", "person")], [true, true, true, true], "the person's own always shows");
});

test("a_name_with_a_quotation_mark_or_a_hidden_character_is_refused_for_a_caller_a_joiner_too", () => {
  for (const mark of ["\u200e", "\u200f", "\u202a", "\u202e", "\u2066", "\u2069", "\u200b", "\u200d", "\ufeff", "\u00ad", "\u2028", "\u2029", "\u00a0", "\u{e0041}"]) eq(markProblem(`ok${mark}now`) !== null, true, `U+${mark.codePointAt(0)!.toString(16)}`);
  eq(markProblem("evil\u202eyrots"), "it holds the hidden character U+202E", "named, so it can be found");
  eq(markProblem("a\u00a0b"), "it holds the hidden character U+00A0", "four digits");
  eq([markProblem('say "hi"'), markProblem("say \u201chi"), markProblem("hi\u201d")], ["it holds a quotation mark", "it holds a quotation mark", "it holds a quotation mark"], "the marks the line puts around a name");
  eq([markProblem("stripe-retry"), markProblem("café ☕ 日本"), markProblem("it's «ok»")], [null, null, null], "other names pass");
  eq(nameRefusal("Type a name: it cannot be empty."), { why: "the name does not fit: Type a name: it cannot be empty", fix: "pass another name" }, "the sentence, in a refusal");
});

test("undo_does_nothing_once_the_name_changed_again", () => {
  eq(undoRefusal({ name: "stripe-retry" }, "stripe-retry"), null, "nothing changed: it goes back");
  eq(undoRefusal({ name: "billing" }, "stripe-retry"), "✗ “stripe-retry” is called “billing”: not undone", "renamed again, by anyone");
  eq(undoRefusal(undefined, "stripe-retry"), "✗ “stripe-retry” is gone: not undone", "the session is gone");
  eq(undoneLine("stripe-retry", "scratch"), "✓ “stripe-retry” is “scratch” again", "undone");
});

test("an_id_that_is_a_name_is_refused_with_its_id", () => {
  eq(resolve(rows, "s-b7c2d4ee"), { session: rows[1] }, "by id");
  eq(resolve(rows, "tests"), { refused: { why: "tests is a session's name, not an id", fix: "pass its id, s-b7c2d4ee" } }, "a name is refused with its id");
  eq(resolve(rows, "s-nope"), { refused: { why: "no session s-nope", fix: "run orrery.session.list for the ids" } }, "unknown");
  // An id equal to another session's name: the id is tried first.
  const clash = [{ id: "a", name: "b" }, { id: "b", name: "c" }];
  eq(resolve(clash, "b"), { session: clash[1] }, "the id wins over a name");
});

test("the_lines_say_who_by_kind_with_the_names_between_curly_quotes", () => {
  eq(whoOf({ kind: "agent" }, "claude-api"), "Session “claude-api”", "a session");
  eq(whoOf({ kind: "agent" }, undefined), "A session", "a terminal with no tab");
  eq([whoOf({ kind: "extension", ext: "backlog", title: "Backlog" }, undefined), whoOf({ kind: "extension", ext: "backlog" }, undefined), whoOf({ kind: "extension" }, undefined)], ["Extension “Backlog”", "Extension “backlog”", "An extension"], "an extension: its title when the host sends one, else its id");
  eq(whoOf({ kind: "extension", ext: "x", title: "Session “tests”" }, undefined), "Extension “Session “tests””", "a title cannot pass for a session");
  eq(renamedLine("Session “claude-api”", false, "scratch", "stripe-retry"), "Session “claude-api” renamed “scratch” to “stripe-retry”", "another one renamed");
  eq(renamedLine("Session “scratch”", true, "scratch", "stripe-retry"), "Session “scratch” renamed itself to “stripe-retry”", "itself");
  eq(renamedLine("Extension “Backlog”", false, "scratch", "stripe-retry"), "Extension “Backlog” renamed “scratch” to “stripe-retry”", "an extension");
  eq(showLine("Session “claude-api”", "tests"), "Session “claude-api” asks to show “tests”", "the Show line");
});

test("a_refusal_of_open_or_rename_holds_nothing_of_the_underlying_error", () => {
  const paths = ["C:\\Users\\me\\code\\shop\\.orrery\\config-ade.toml", "/home/me/.orrery/config-ade.toml", "pwsh", "claude", "box"];
  const errors: unknown[] = [
    new Error(`claude is not installed on this computer: install its extension (Add-ons) or its CLI, then start api again`),
    new Error(`api runs the shell pwsh, which Settings › Terminals does not list`),
    new Error(`${paths[0]} could not be written: Access is denied. (os error 5)`),
    { refused: { why: `${paths[1]} is read-only`, fix: `the machine box: chmod u+w ${paths[1]}` } },
    { refused: { why: "x", fix: paths[0] }, node: true },
    "D:\\repo is gone",
    null,
  ];
  for (const why of [notStarted("api"), NOT_SAVED, NOT_RENAMED, halfRenamed("api", "api2"), FAILED])
    for (const e of errors) {
      const r = forCaller(e, why);
      eq(r, { why, fix: LOOK }, "the fixed sentence and the fix that sends to the person");
      const text = `${r.why} ${r.fix}`;
      eq([text.includes("\\"), text.includes("/"), /[A-Za-z]:(?! )/.test(text), paths.filter((p) => text.includes(p))], [false, false, false, []], `no path, drive, launcher, shell or machine in: ${text}`);
    }
  eq([notStarted("api"), NOT_SAVED, LOOK], ["api did not start", "config-ade.toml could not be saved", "the Orrery window says why: ask the person to look"], "the sentences");
  const mine = { why: "no session s-nope", fix: "run orrery.session.list for the ids" };
  eq(forCaller(ours(mine), FAILED), mine, "a refusal the rules wrote goes as it is");
  eq(forCaller({ refused: mine }, FAILED), { why: FAILED, fix: LOOK }, "the same shape from anywhere else does not");
});

test("open_never_starts_a_session_set_in_a_repositorys_file", () => {
  eq(workspaceRefusal("api"), { why: "api is set in this repository's config-ade.toml, so only the person starts it", fix: "ask the person to press Start" }, "refused, with who can");
  eq(forCaller(ours(workspaceRefusal("api")), FAILED).fix, "ask the person to press Start", "it reaches the caller as written");
});

test("a_rename_whose_turn_comes_more_than_20_s_after_it_arrived_is_refused", () => {
  eq([late(1000, 1000 + LATE_MS), late(1000, 1001 + LATE_MS), late(1000, 1000)], [false, true, false], "20 s is in time, a millisecond more is not");
  eq(LATE, { why: "the window was busy", fix: "run it again" }, "the refusal");
});
