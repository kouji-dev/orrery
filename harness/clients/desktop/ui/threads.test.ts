// The rules of Comments under node, no dependency: `node --test harness/clients/desktop/ui/threads.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { Drafts, answeredLine, badge, changed, counts, entryOf, followRuns, headOf, inOrder, nextOpen, nowOf, restsSince, rowsOf, sendTitle, toneOf, turnIn, turnOf, type By, type Entry, type Rests, type Runs, type Thread } from "./threads.ts";
// @ts-ignore node resolves the .ts file itself
import { findPlace, placeIn } from "../../app/ui/sdk/places.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const you: By = { kind: "person" };
const agent: By = { kind: "agent", session: "s-1", name: "api", agent: "claude" };
const thread = (id: string, at: number, o: { file?: string; line?: number; state?: "open" | "resolved"; sent?: boolean; by?: By } = {}): Thread => ({
  id,
  place: { file: o.file ?? "src/cart.ts", lines: [o.line ?? 40, o.line ?? 40] },
  state: o.state ?? "open",
  at,
  comments: [{ id: `${id}-1`, by: o.by ?? you, at, text: `about ${id}`, sent: o.sent ? [{ to: "s-1", at }] : [] }],
});
/** One the person sent and an agent answered `later`; `done`: it says so. */
const answered = (id: string, at: number, later: number, done?: true, state: "open" | "resolved" = "open"): Thread => {
  const t = thread(id, at, { sent: true, state });
  return { ...t, comments: [...t.comments, { id: `${id}-2`, by: agent, at: later, text: "An answer", sent: [], ...(done ? { done } : {}) }] };
};
const api = entryOf("s-1", "api", true, [thread("c-a", 10), thread("c-b", 30, { sent: true }), thread("c-r", 20, { state: "resolved" })]);
const web = entryOf("s-2", "web", true, [thread("c-w", 50, { sent: true })]);
const old = entryOf("s-9", "old-api", false, [thread("c-o", 90)]);
const all: Entry[] = [api, web, old];
const running = () => false;

test("sessions_by_newest_comment", () => {
  eq(inOrder(all).map((e) => e.name), ["web", "api", "old-api"], "the newest comment first, one not in the list last");
  eq(api.threads.map((t) => t.id), ["c-b", "c-r", "c-a"], "its threads the same way");
  eq(rowsOf(all, "open", { stopped: running }).map((r) => r.id), ["session:s-2", "c-w", "session:s-1", "c-b", "c-a", "apart", "session:s-9", "c-o"], "a part for each");
});

test("a_sessions_list_has_no_others", () => {
  eq(rowsOf(all, "open", { only: "s-1", stopped: running, problems: [{ path: "x", why: "", fix: "" }] }).map((r) => r.id), ["c-b", "c-a"], "its own threads only");
  eq(rowsOf(all, "resolved", { only: "s-1", stopped: running }).map((r) => r.id), ["c-r"], "the resolved ones under their filter");
  eq(rowsOf(all, "send", { only: "s-1", stopped: () => true }).map((r) => r.id), ["stopped:s-1", "c-a"], "stopped: Start stands above what waits");
});

test("the_buttons_number", () => {
  eq(badge(all), { n: 1, what: "send" }, "what waits to be sent; one not in the list cannot be");
  eq(badge([web, old]), { n: 2, what: "open" }, "none waits: what is open");
  eq(badge([]), { n: 0, what: "open" }, "nothing");
  eq(counts(all), { open: 4, send: 2, resolved: 1 }, "the filters");
  eq(entryOf("s-1", "api", true, [thread("c-x", 1, { by: agent })]).toSend, 0, "an agent's words need no sending");
});

test("your turn is the agent's last word in an open thread", () => {
  eq([answered("c-1", 1, 2), answered("c-2", 1, 2, true), answered("c-3", 1, 2, true, "resolved"), thread("c-4", 1, { sent: true })].map((t) => turnOf(t)), ["your turn", "says it is done", "", ""], "its word, done or not; not once resolved; not before it answered");
  const back = answered("c-1", 1, 2, true);
  back.comments.push({ id: "c-1-3", by: you, at: 3, text: "Not yet", sent: [] });
  eq(turnOf(back), "", "you wrote again");
});

test("the badge says to send, then your turn, then open", () => {
  const one = entryOf("s-1", "api", true, [answered("c-1", 1, 2), thread("c-2", 3, { sent: true })]);
  eq(badge([one, entryOf("s-2", "web", true, [thread("c-3", 1)])]), { n: 1, what: "send" }, "one waits to be sent");
  eq(badge([one]), { n: 1, what: "turn" }, "one was answered");
  eq(badge([{ ...one, listed: false }]), { n: 2, what: "open" }, "one not in the list cannot be answered");
});

test("your turn comes first in its session", () => {
  const e = entryOf("s-1", "api", true, [thread("c-new", 90, { sent: true }), answered("c-1", 1, 10), answered("c-2", 1, 20, true)]);
  eq(e.threads.map((t) => t.id), ["c-2", "c-1", "c-new"], "the answered ones, then the newest");
  eq(e.newest, 90, "the session keeps its place among the others");
});

test("a session's head", () => {
  const own = thread("c-own", 5, { by: agent });
  eq(headOf(entryOf("s-1", "api", true, [own])), "your turn on 1", "only its agent wrote");
  eq(headOf(entryOf("s-1", "api", true, [own, thread("c-1", 1)])), "your turn on 1", "beside what waits to be sent");
  eq(headOf(entryOf("s-1", "api", true, [thread("c-1", 1, { sent: true })])), "all sent", "yours, sent");
  eq(headOf(entryOf("s-1", "api", true, [thread("c-1", 1, { state: "resolved" }), thread("c-2", 1, { sent: true })])), "none to send", "one was resolved with words not sent");
  eq(headOf(entryOf("s-1", "api", true, [{ ...own, state: "resolved" }])), "", "nothing of yours, nothing to do");
});

test("a session not in the list has no turn", () => {
  const e = entryOf("s-9", "old-api", false, [thread("c-new", 90, { sent: true }), answered("c-1", 1, 10)]);
  eq(e.threads.map((t) => [t.id, turnIn(e, t)]), [["c-new", ""], ["c-1", ""]], "no tag, and not put first");
  eq(headOf(e), "all sent", "nor in its head");
});

/** The marks of `s-1`, one after the other, at 10, 20, 30… */
const ran = (...states: string[]): Runs => states.reduce<Runs>((was, state, i) => followRuns(was, [{ id: "s-1", state }], (i + 1) * 10), new Map());
const since = (runs: Runs): Rests => (session, at) => restsSince(runs.get(session), at);

test("an agent that stopped without an answer is your turn", () => {
  const sent = thread("c-1", 15, { sent: true });
  const after = (...states: string[]) => turnOf(sent, since(ran(...states)));
  eq(after("running", "working", "done"), "the agent stopped", "its turn ended");
  eq(after("running", "working", "idle"), "the agent stopped", "stopped with Esc");
  eq(after("running", "working", "needs-you", "running"), "the agent stopped", "it asked meanwhile");
  eq([after("running", "working"), after("running", "working", "needs-you"), after("running", "working", "away")], ["", "", ""], "at work, asks, out of reach");
  eq(after("running", "working", "done", "working"), "", "at work again");
  eq([after("stopped"), after("running", "exited")], ["the agent stopped", "the agent stopped"], "it runs no more");
  eq(turnOf({ ...sent, comments: [{ ...sent.comments[0], sent: [{ to: "s-1", at: 35 }] }] }, since(ran("running", "working", "done"))), "", "sent after it stopped");
  eq(turnOf({ ...sent, state: "resolved" }, since(ran("stopped"))), "", "resolved");
  eq(turnOf(answered("c-2", 15, 16), since(ran("stopped"))), "your turn", "it answered first");
  const e = entryOf("s-1", "api", true, [thread("c-new", 90), sent], since(ran("stopped")));
  eq(e.threads.map((t) => t.id), ["c-1", "c-new"], "first in its session");
  eq(headOf(e), "your turn on 1", "in its head");
  eq(badge([entryOf("s-1", "api", true, [sent], since(ran("stopped")))]), { n: 1, what: "turn" }, "and in the buttons' number");
  eq(turnIn({ ...e, listed: false }, sent), "", "not for a session that is not in the list");
});

test("a state found at the start counts, a silent agent does not", () => {
  const sent = thread("c-1", 5, { sent: true });
  const after = (...states: string[]) => turnOf(sent, since(ran(...states)));
  eq([after("done"), after("idle")], ["the agent stopped", "the agent stopped"], "found at rest");
  eq([after("running"), after("working"), after("needs-you")], ["", "", ""], "nothing known of a stop");
  eq(after("running", "needs-you", "running"), "", "a bell is no work");
  eq(["running", "working"].map((s) => ran("running", s).get("s-1")?.silent), [true, false], "silent until it shows another state");
  const was = ran("working");
  eq(followRuns(was, [{ id: "s-1", state: "working" }], 99) === was, true, "the same map when nothing changed");
  eq(followRuns(was, [], 99).size, 0, "a session that is gone is dropped");
});

test("a thread sent on waits for the other agent", () => {
  const t = answered("c-1", 1, 2, true);
  t.comments[1].sent = [{ to: "s-2", at: 15 }];
  eq(turnOf(t, since(ran("stopped"))), "", "its own agent's stop says nothing of the other");
  eq(turnOf(t, since(followRuns(new Map(), [{ id: "s-2", state: "done" }], 20))), "the agent stopped", "the other one's does");
  t.comments.push({ id: "c-1-3", by: { ...agent, session: "s-2", name: "web" } as By, at: 30, text: "I agree", sent: [] });
  eq(turnOf(t), "your turn", "it answered");
});

test("a long quote says what was compared", () => {
  const long = Array.from({ length: 60 }, (_, i) => `line ${i + 1}`);
  const of = (lines: [number, number], was: string[], is: string[]) => {
    const place = placeIn("a.ts", was.join("\n"), lines);
    return nowOf(place, findPlace(place, is.join("\n")), is.join("\n"));
  };
  eq(of([1, 40], long, long), { says: "These lines are as they were." }, "40 lines are kept whole");
  eq(of([1, 60], long, long.map((l, i) => (i === 49 ? "changed" : l))), { says: "The first 40 lines are as they were. The rest was not compared." }, "line 50 changed, and nothing hides it");
  const wide = ["short", "x".repeat(1990), "y".repeat(500)];
  eq(of([1, 3], wide, wide), { says: "The first 2 lines are as they were. The rest was not compared." }, "2,000 characters: cut within the third");
  eq(of([1, 1], ["z".repeat(3000)], ["z".repeat(3000)]), { says: "The start is as it was. The rest was not compared." }, "one long line");
});

test("a long line after them is not shown as theirs", () => {
  const was = ["a", "b", "c", "gone", "n".repeat(400), "d", "e"].join("\n");
  const place = placeIn("a.ts", was, [4, 4]);
  const is = was.replace("gone\n", "");
  eq(nowOf(place, findPlace(place, is), is), { says: "These lines are not there any more." }, "its neighbour was kept to 200 characters");
});

test("the lines as they are now", () => {
  const before = "a\nb\nc\nconst wait = 30;\nd\ne\nf";
  const place = placeIn("a.ts", before, [4, 4]);
  const now = (text: string) => nowOf(place, findPlace(place, text), text);
  eq(now(before), { says: "These lines are as they were." }, "nothing changed");
  eq(now(`new\r\n${before}`), { lines: [5, 5], text: "const wait = 30;" }, "they moved");
  eq(now(before.replace("30", "60")), { lines: [4, 4], text: "const wait = 60;" }, "they changed");
  eq(now(before.replace("const wait = 30;\n", "")), { says: "These lines are not there any more." }, "taken out: never the line after them");
  eq(now("other"), { says: "These lines cannot be found now." }, "not found");
  const long = now(before.replace("const wait = 30;", Array.from({ length: 30 }, (_, i) => `line ${i}`).join("\n"))) as { text: string };
  eq([long.text.split("\n").length, long.text.endsWith("line 11…")], [12, true], "twelve lines at most");
});

test("the line of an answer", () => {
  const who = "Session “api”";
  eq([answeredLine(who, 1, 0), answeredLine(who, 3, 0), answeredLine(who, 0, 1), answeredLine(who, 0, 2), answeredLine(who, 3, 1)].map((l) => l.slice(who.length + 1)), ["answered 1 comment", "answered 3 comments", "wrote 1 comment", "wrote 2 comments", "answered 3 comments and wrote 1"], "answers, then what it began");
});

test("a_draft_comes_back_at_its_place", () => {
  const d = new Drafts();
  const at = Drafts.at("s-1", { place: { file: "a.ts", lines: [3, 3] } });
  d.set(at, "half a thought");
  eq(d.get(Drafts.at("s-1", { place: { file: "a.ts", lines: [3, 3], quote: "x" } })), "half a thought", "the same line of the same session");
  eq([d.get(Drafts.at("s-1", { place: { file: "a.ts", lines: [4, 4] } })), d.get(Drafts.at("s-2", { place: { file: "a.ts", lines: [3, 3] } })), d.get(Drafts.at("s-1", { place: { file: "a.ts", lines: [3, 3], side: "old" } }))], ["", "", ""], "nowhere else");
  d.set(at, "");
  eq(d.get(at), "", "written or emptied, it is gone");
});

test("two spots of one picture keep their own drafts", () => {
  const spot = (x: number, y: number, n?: number) => ({ file: "shots/login.png", picture: { id: "a1", x, y, ...(n ? { n } : {}) } });
  const d = new Drafts();
  d.set(Drafts.at("s-1", { place: spot(41.2, 18.5) }), "one field");
  eq(d.get(Drafts.at("s-1", { place: spot(41.2, 18.5) })), "one field", "the same spot");
  eq([d.get(Drafts.at("s-1", { place: spot(41.2, 60) })), d.get(Drafts.at("s-1", { place: spot(7, 18.5) })), d.get(Drafts.at("s-1", { place: { ...spot(41.2, 18.5), picture: { id: "b2", x: 41.2, y: 18.5 } } }))], ["", "", ""], "no other spot, nor another picture");
  const on = (id: string, n: number): Thread => ({ ...thread(id, 20 - n), place: spot(1, 1, n) });
  const one = entryOf("s-1", "api", true, [on("c-10", 10), on("c-2", 2), on("c-1", 1)]);
  eq([nextOpen([one])?.thread, nextOpen([one], "c-1")?.thread, nextOpen([one], "c-2")?.thread], ["c-1", "c-2", "c-10"], "by number");
});

test("what_changed_is_taken_in", () => {
  const more = changed(all, "s-1", [thread("c-a", 60)], ["c-b"], { name: "api", listed: true });
  eq(more.map((e) => [e.name, e.threads.map((t) => t.id)]), [["api", ["c-a", "c-r"]], ["web", ["c-w"]], ["old-api", ["c-o"]]], "one changed, one gone, and its session first");
  eq(changed(all, "s-2", [], ["c-w"], { name: "web", listed: true }).map((e) => e.name), ["api", "old-api"], "a session with none left goes");
  eq(changed([], "s-3", [thread("c-n", 1)], [], { name: "new", listed: true })[0].open, 1, "the first thread of a session");
});

test("the_next_open_comment", () => {
  const one = entryOf("s-1", "api", true, [thread("c-3", 1, { file: "b.ts", line: 2 }), thread("c-1", 2, { file: "a.ts", line: 9 }), thread("c-0", 3, { file: "a.ts", line: 1, state: "resolved" })]);
  eq(nextOpen([one])?.thread, "c-1", "by file, then by line");
  eq([nextOpen([one], "c-1")?.thread, nextOpen([one], "c-3")?.thread], ["c-3", "c-1"], "the one after, then round");
  eq(nextOpen([]), null, "none");
});

test("the_words_of_send", () => {
  eq([sendTitle("api", 1, 0), sendTitle("api", 2, 0), sendTitle("api", 34, 16)], ["Send 1 comment to api?", "Send 2 comments to api?", "Send 34 of 50 comments to api?"], "how many of how many");
  // FNV-1a of 64 bits, as `threads.rs` has it.
  const fnv = (s: string) => Number([...s].reduce((h, c) => BigInt.asUintN(64, (h ^ BigInt(c.charCodeAt(0))) * 0x100000001b3n), 0xcbf29ce484222325n) % 4n) + 1;
  eq(["s-k3m9x2aa", "s-4f2a", "review", ""].map(toneOf), ["s-k3m9x2aa", "s-4f2a", "review", ""].map(fnv), "the host's colour for the same id");
});
