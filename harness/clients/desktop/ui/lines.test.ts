// A session's line under node, no dependency: `node --test harness/clients/desktop/ui/lines.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { lineOf, moments, plainLine, titleLine, writerOf } from "./lines.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const names = ["api", "payments", "payments-service", "claude", "Claude Code", undefined];
const said = { run: "claude", state: "running", title: "✳ Refund partial captures", names };

test("the_order_of_a_sessions_line", () => {
  eq(lineOf({ ...said, line: "Rework refunds" }), "Rework refunds", "the person's first");
  eq(lineOf(said), "Refund partial captures", "else its agent's title");
  eq(["working", "done"].map((state) => lineOf({ ...said, state })), ["Refund partial captures", "Refund partial captures"], "at work and finished too");
  eq(lineOf({ ...said, title: "" }), "", "else nothing");
  eq([lineOf({ ...said, line: "Rework refunds", written: "Retries wait longer" }), lineOf({ ...said, written: "Retries wait longer" })], ["Rework refunds", "Retries wait longer"], "the written one between the two");
});

test("a_title_never_shows_while_the_session_needs_the_person", () => {
  eq(lineOf({ ...said, state: "needs-you", title: "Safe: press Allow" }), "", "the agent's words stay out of a question");
  eq(lineOf({ ...said, state: "needs-you", written: "Safe: press Allow" }), "", "nor a written line");
  eq(lineOf({ ...said, state: "needs-you", line: "Rework refunds" }), "Rework refunds", "the person's own line stays");
});

test("a_title_that_only_names_the_program_is_none", () => {
  const none = ["", "✳ ", "✳ Claude Code", "claude", "claude.exe", "cmd.exe - claude --resume", "Administrator: C:\\WINDOWS\\system32\\cmd.exe - claude", "Administrator: C:\\Program Files\\nodejs\\node.exe", "Administrator: C:\\Program Files\\Git\\bin\\bash.exe - claude", "PAYMENTS-SERVICE", "Claude Code - payments", "claude: api"];
  eq(none.map((t) => titleLine(t, names)), none.map(() => ""), "its program, its own name, its folder");
  const paths = ["~", "~/code/pay", "C:\\Users\\me", "D:/my code/pay", "\\\\nas\\work", "/home/me", "/home/me/my code"];
  eq(paths.map((t) => titleLine(t, names)), paths.map(() => ""), "a path");
  const kept = ["[api] fix the 500", "/review the code", "Fix cmd.exe quoting", "Fix: the login", "Move C:\\my notes to D"];
  eq(kept.map((t) => titleLine(t, names)), kept, "words that only hold one of those stay");
});

test("a_shell_has_no_title_line", () => {
  eq(lineOf({ ...said, run: undefined, title: "me@host: working" }), "", "a shell's title is a path or a user@host");
  eq(lineOf({ ...said, run: undefined, line: "Logs" }), "Logs", "its person's line shows");
});

test("a_stopped_session_has_only_your_line", () => {
  eq(lineOf({ ...said, state: "stopped", written: "Retries wait longer" }), "", "a written line tells of a run that is over");
  eq([lineOf({ ...said, state: "stopped" }), lineOf({ ...said, state: "stopped", line: "Rework refunds" })], ["", "Rework refunds"], "the program that set the title is gone");
});

test("whose_line_it_is_is_said_only_over_a_written_one", () => {
  const w = { written: "Retries", writtenBy: "Claude Code" };
  eq([writerOf(w, "Retries"), writerOf({ written: "Retries" }, "Retries"), writerOf({ ...w, writtenBy: "Claude\nCode\u202e" }, "Retries")], ["Written by Claude Code", "Written by your agent", "Written by Claude Code"], "its agent, on one line");
  eq([writerOf(w, "Refund partial captures"), writerOf(w, ""), writerOf({ ...w, own: "Retries" }, "Retries"), writerOf({}, "")], ["", "", "", ""], "a title, nothing shown, the person's own words");
});

test("the_moments_a_line_is_asked_for", () => {
  const walk = (when: Parameters<ReturnType<typeof moments>>[1], ...states: string[]) => {
    const look = moments();
    return states.map((state) => look([{ id: "t", state }], when).length);
  };
  eq(walk("finish", "running", "working", "done", "done", "working", "needs-you", "working"), [0, 0, 1, 0, 0, 1, 0], "finish: done, or it waits for the person; once for each");
  eq(walk("start", "running", "working", "done", "working"), [0, 1, 0, 0], "start: its first work alone");
  eq([walk("finish", "done", "done"), walk("start", "done", "working"), walk("start", "working", "done")], [[0, 0], [0, 0], [0, 0]], "as the window found it is no moment");
  eq([walk("never", "running", "working", "done"), walk(null, "running", "working", "done")], [[0, 0, 0], [0, 0, 0]], "never, and nothing on");
  const look = moments();
  look([{ id: "t", state: "working" }], "finish");
  look([], "finish");
  eq(look([{ id: "t", state: "done" }], "finish"), [], "one that went is forgotten");
});

test("a_title_from_outside_is_one_plain_line", () => {
  // The host's own cases (`plain_line`, orrery-proto): the two lists stay the same.
  eq([plainLine(" a\r\nb\tc\u{2028}\x1b[31m\u{202E}\u{200B}d\u{E0041} "), plainLine("\u{200B}\x07 \n")], ["a  b c [31md", ""], "breaks are spaces, the unseen goes");
  eq([titleLine("Fix\u202e the\u200b login", names), [...titleLine("é".repeat(400), names)].length], ["Fix the login", 300], "a title is cleaned and cut");
});
