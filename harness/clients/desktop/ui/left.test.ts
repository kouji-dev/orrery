// What stops leave running, in words, under node, no dependency: `node --test harness/clients/desktop/ui/left.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { endable, endedLine, leftLine, readLeft, stillOpen, word } from "./left.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const p = (name: string, why = "running", pid = 812) => ({ pid, name, why });
const stop = (session: string, ...left: ReturnType<typeof p>[]) => ({ session, left });

test("one_name_three_and_seven", () => {
  eq(leftLine([stop("payments", p("node"))]), "payments is stopped. Still running: node.", "one");
  eq(leftLine([stop("payments", p("node"), p("postgres"), p("redis"))]), "payments is stopped. Still running: node, postgres, redis.", "three");
  const seven = stop("payments", ...["a", "b", "c", "d", "e", "f", "g"].map((n, i) => p(n, "running", i + 1)));
  eq(leftLine([seven]), "payments is stopped. Still running: a, b, c and 4 more.", "seven");
  eq(leftLine([seven], true), "payments is stopped. Still running: a (pid 1), b (pid 2), c (pid 3), d (pid 4), e (pid 5), f (pid 6), g (pid 7).", "the notices have them all");
  eq([leftLine([stop("payments")]), leftLine([])], ["", ""], "nothing left, nothing said");
});

test("several_stops_are_one_line", () => {
  eq(
    leftLine([stop("payments", p("node")), stop("web", p("postgres")), stop("api"), stop("docs")]),
    "4 sessions are stopped. Still running: node (payments), postgres (web).",
    "those that left nothing count too",
  );
  eq(leftLine([stop("web"), stop("payments", p("sudo", "refused"))]), "2 sessions are stopped. Orrery may not end sudo (pid 812, payments): end it with the rights it was started with.", "with its pid");
});

test("each_reason_has_its_words", () => {
  eq(leftLine([stop("payments", p("Code", "window"))]), "payments is stopped. Code is still open: it has a window of its own.", "a window");
  eq(leftLine([stop("payments", p("Code", "window"), p("firefox", "window"))]), "payments is stopped. Code, firefox are still open: they have windows of their own.", "two windows");
  eq(leftLine([stop("payments", p("sudo", "refused"))]), "payments is stopped. Orrery may not end sudo (pid 812): end it with the rights it was started with.", "refused");
  eq(leftLine([stop("payments", p("ffmpeg", "stayed", 4120))]), "payments is stopped. ffmpeg (pid 4120) did not end.", "stayed");
  eq(leftLine([stop("payments", p("Code", "window"), p("node"))]), "payments is stopped. Still running: node. Code is still open: it has a window of its own.", "both");
  eq(leftLine([stop("payments", p("node", "later"))]), "payments is stopped. Still running: node.", "a reason this app does not know");
});

test("a_name_does_not_pass_for_the_apps_words", () => {
  eq([word("node.exe"), word("docs-site"), word("g++")], ["node.exe", "docs-site", "g++"], "one word is bare");
  eq(leftLine([stop("payments", p("node. ✓ Ended: all"))]), "payments is stopped. Still running: “node. ✓ Ended: all”.", "a sentence is between quotes");
  eq([word("a” is stopped. “b"), word("x\u202ey z"), word("node."), word("\u200b")], ["“a is stopped. b”", "“xy z”", "“node.”", "a program"], "it cannot close them, hide or be empty");
  eq(leftLine([stop("all is well. web", p("node"))]), "“all is well. web” is stopped. Still running: node.", "a session's name too");
});

test("no_button_when_all_are_refused", () => {
  eq(endable([stop("payments", p("sudo", "refused")), stop("web")]), [], "nothing End them could end");
  eq(endable([stop("payments", p("sudo", "refused"), p("node"))]), [stop("payments", p("node"))], "node alone");
});

test("end_them_says_what_it_did", () => {
  const code = stop("payments", p("Code", "window", 9312));
  eq(endedLine([code], [{ left: [] }]), "✓ Ended: Code.", "ended");
  eq(endedLine([code], [{ left: code.left }]), "✗ Still running: Code (pid 9312). It may be asking something in its window.", "it asks to save");
  eq(endedLine([stop("payments", p("node"))], [{ left: [p("sudo", "refused", 7)] }]), "✓ Ended: node.", "one refused at the stop was not asked for");
  eq(endedLine([stop("payments", p("node")), stop("web", p("postgres", "running", 9))], [{ left: [] }, { failed: "devbox is not connected" }]), "✗ Not ended: postgres (pid 9, web). devbox is not connected.", "one machine away");
  eq(endedLine([stop("payments", p("node"))], [{ failed: "this node does not know. End them yourself", gone: true }]), "✗ Not ended: node (pid 812). This node does not know. End them yourself.", "a service started again never reads as ended");
});

test("the_button_stays_for_what_another_press_can_do", () => {
  const [pay, web, api] = [stop("payments", p("node")), stop("web", p("postgres")), stop("api", p("Code", "window"), p("sudo", "refused", 7))];
  eq(stillOpen([pay, web], [{ left: [] }, { failed: "devbox is not connected" }]), [web], "a machine that is only not connected");
  eq(stillOpen([pay, web], [{ left: [] }, { failed: "unknown", gone: true }]), [], "ended, or no longer known");
  eq(stillOpen([api], [{ left: api.left }]).map((s) => s.left), [[p("Code", "window")]], "its window asks: that program alone");
});

test("the_ones_not_named_are_in_the_count", () => {
  const many = { ...stop("payments", ...["a", "b", "c", "d"].map((n) => p(n))), more: 46 };
  eq(leftLine([many]), "payments is stopped. Still running: a, b, c and 47 more.", "with those named and not shown");
  eq(leftLine([many], true), "payments is stopped. Still running: a (pid 812), b (pid 812), c (pid 812), d (pid 812) and 46 more.", "the notices too");
  eq(leftLine([{ ...stop("payments", p("Code", "window")), more: 1 }]), "payments is stopped. Still running: 1 more program. Code is still open: it has a window of its own.", "none of them is named");
  eq(endedLine([many], [{ left: [], more: 0 }]), "✓ Ended: a, b, c and 47 more.", "all ended");
  eq(endedLine([many], [{ left: [p("a")], more: 2 }]), "✗ Still running: a (pid 812) and 2 more.", "not all");
});

test("a_list_that_could_not_be_read_is_said", () => {
  const unread = (session: string) => ({ session, ...readLeft({ left: null }) });
  eq(leftLine([unread("payments")]), "payments is stopped. What it started may still run: Orrery could not read the list of programs.", "one");
  eq(leftLine([unread("payments"), stop("web", p("node"))]), "2 sessions are stopped. Still running: node (web). What payments started may still run: Orrery could not read the list of programs.", "which one");
  eq([endable([unread("payments")]), leftLine([{ session: "web", ...readLeft({}) }])], [[], ""], "no button, and an older service says nothing");
});

test("an_answer_that_is_not_one_is_dropped", () => {
  const odd = [null, 7, "node", [], {}, { pid: "812", name: "node" }, { pid: 1.5, name: "node" }, { pid: 3, name: 9 }, { pid: 4, name: "n".repeat(90), why: {} }];
  eq(readLeft({ left: odd, more: "2" }), { left: [{ pid: 4, name: "n".repeat(60), why: "running" }], more: 0, unread: false }, "a whole pid with a name, cut");
  eq([null, undefined, { left: "all" }, { left: {}, more: -1 }].map((r) => readLeft(r as any)), Array(4).fill({ left: [], more: 0, unread: false }), "nothing throws");
});
