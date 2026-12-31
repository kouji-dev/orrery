// The rules of Comments under node, no dependency: `node --test harness/clients/desktop/ui/threads.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { Drafts, badge, changed, counts, entryOf, inOrder, nextOpen, rowsOf, sendTitle, toneOf, type By, type Entry, type Thread } from "./threads.ts";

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
  eq(badge(all), { n: 1, send: true }, "what waits to be sent; one not in the list cannot be");
  eq(badge([web, old]), { n: 2, send: false }, "none waits: what is open");
  eq(badge([]), { n: 0, send: false }, "nothing");
  eq(counts(all), { open: 4, send: 2, resolved: 1 }, "the filters");
  eq(entryOf("s-1", "api", true, [thread("c-x", 1, { by: agent })]).toSend, 0, "an agent's words need no sending");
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
