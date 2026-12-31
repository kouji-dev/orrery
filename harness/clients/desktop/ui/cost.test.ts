// Settings › Cost under node, no dependency: `node --test harness/clients/desktop/ui/cost.test.ts` (node 22.18+ strips
// the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { atMostEvery, barRows, barTip, chartSentence, foot, lastOnly, legend, noBars, pageText, price, rowOf, short, spanText, ticks, tiles, tipSentence, under, whole, type Usage } from "./cost.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const later = () => new Promise<void>((ok) => (globalThis as any).setTimeout(ok, 0));

/** The board's week, its last day's callers in thousands. */
const week = (over: Partial<Usage> = {}): Usage => ({
  from: "2026-12-24",
  to: "2026-12-30",
  total: { n: 212, failed: 4, silent: 0, about: 0, unpriced: 0, in: 300_000, cached: 168_000, written: 81_000, out: 57_000, cost: 1.42, pay: "plan" },
  series: [
    { id: "app", title: "Orrery", tokens: 318_000, cost: 0.31 },
    { id: "ext:backlog", title: "Backlog", tokens: 130_000, cost: 0.9 },
    { id: "ext:notes", title: "notes", removed: true, tokens: 0 },
    { id: "", title: "3 others", tokens: 1_900 },
  ],
  buckets: ["24", "25", "26", "27", "28", "29", "30"].map((d) => ({ at: `2026-12-${d}`, v: d === "29" ? [62_000, 11_000, 0, 0] : d === "30" ? [40_000, 0, 0, 300] : [0, 0, 0, 0], n: d === "29" ? 73 : d === "30" ? 9 : 0, ...(d === "29" ? { cost: 0.25 } : {}) })),
  asked: [],
  unpriced: [],
  rows: [],
  rowsTotal: 212,
  skipped: 0,
  file: "~/.orrery/usage/ask.jsonl",
  ...over,
});
const empty = (n = 0) => week({ total: { n, failed: n, silent: n, about: 0, unpriced: 0 }, buckets: [{ at: "2026-12-30", v: [0], n }] });

test("tokens_and_prices_in_words", () => {
  eq([0, 940, 1_900, 9_960, 606_000, 999_600, 1_400_000].map(short), ["0", "940", "1.9k", "10k", "606k", "1.0M", "1.4M"], "short");
  eq([940, 78_300, 1_234_567].map(whole), ["940", "78,300", "1,234,567"], "whole");
  eq([0, 0.0004, 0.002, 0.0099, 1.42].map(price), ["$0.00", "<$0.001", "$0.002", "$0.010", "$1.42"], "price");
  eq(tiles(week()).map((t) => [t.value, t.sub]), [["606k", "212 questions, 4 failed"], ["381k", "63 %"], ["168k", "costs less"], ["57k", "9 %"], ["$1.42", "your plan is not billed"]], "the tiles");
  eq(tiles(week({ total: { ...week().total, n: 3_379, failed: 64 } }))[0].sub, "3.4k questions, 64 failed", "a long count is short in the tile");
  eq(tiles(week())[0].spoken, "Tokens, 606 thousand, 212 questions, 4 failed", "one label for a tile");
  const total = week().total;
  eq(tiles(week({ total: { ...total, pay: undefined, keyCost: 0.4, about: 2 } })).map((t) => t.value + t.sub).filter((t) => /≈|key/.test(t)).length, 4, "a counted sum is marked, and what the key paid is said");
  eq(tiles(week({ total: { ...total, pay: undefined } }))[4].sub, "an estimate", "no word on the plan when nobody knows who paid");
  eq(tiles(empty()).map((t) => t.value), ["0", "0", "0", "0", "$0.00"], "nothing in this range");
  eq(tiles(empty(4)).map((t) => t.value), ["–", "–", "–", "–", "–"], "every question failed without a number");
});

test("the_range_and_the_list_in_words", () => {
  eq([spanText("day", week()), spanText("week", week()), spanText("week", { from: "2026-12-28", to: "2027-01-03" }), spanText("year", { from: "2026-01-01", to: "2026-12-30" }), spanText("year", { from: "2026-02-01", to: "2027-01-03" })], ["30 December", "24 to 30 December", "28 December to 3 January", "January to December 2026", "February 2026 to January 2027"], "the span");
  const q = { at: "2026-12-30T14:31:02+01:00", who: "app", title: "Orrery", what: "session-line", tier: "simple", model: "claude-haiku-5-5", in: 1_200, written: 700, cached: 800, out: 60, exact: true, cost: 0.002, result: "ok" };
  eq(rowOf(q, "2026-12-30"), { when: "14:31", who: "Orrery", bad: null, kind: "Session line · claude-haiku-5-5", in: "1.9k", cache: "800", out: "60", price: "$0.002" }, "today");
  const bare = { at: "2025-12-29T09:05:00+01:00", who: "ext:issues", title: "Issues", tier: "intelligent", result: "timeout" };
  eq(rowOf(bare, "2026-12-30"), { when: "29 Dec 2025 09:05", who: "Issues", bad: "Timed out", kind: "Hard work", in: "–", cache: "–", out: "–", price: "–" }, "another year, and nothing said");
  eq([rowOf({ ...q, exact: false, cached: undefined }, "2026-12-31")].map((r) => [r.when, r.in, r.cache, r.out])[0], ["30 Dec 14:31", "≈1.9k", "–", "≈60"], "counted by Orrery");
  eq([pageText(0, 50), pageText(0, 212), pageText(4, 212)], [null, "1 to 50 of 212", "201 to 212 of 212"], "pages");
});

test("each_foot_line_shows_only_when_true", () => {
  eq(foot(week()).length, 2, "the two that always hold");
  const t = week().total;
  const said = foot(week({ total: { ...t, unpriced: 29, about: 12, silent: 1 }, unpriced: ["some-model"], linesFrom: "2026-11-03", skipped: 3 })).slice(2);
  eq(said, [
    "No price is known for some-model: 29 questions are not in the price.",
    "12 questions did not say their tokens. They are counted from the length of the text and marked ≈.",
    "1 failed question did not say what it used.",
    "Before 3 November only each day’s total is kept, so those questions are not in the list.",
    "3 lines of ~/.orrery/usage/ask.jsonl do not read and are left out.",
  ], "the others");
  eq(foot(week({ skipped: 1, total: { ...t, unpriced: 1 } })).slice(2), ["No price is known for some questions: 1 question is not in the price.", "1 line of ~/.orrery/usage/ask.jsonl does not read and is left out."], "one of each");
});

test("the_chart_in_one_sentence", () => {
  eq(chartSentence("week", "who", week()), "Tokens each day, 24 to 30 December, by who asked. Most on 29 December: 73 thousand.", "the week");
  eq(chartSentence("day", "model", empty()), "Tokens each hour, 30 December, by model. Nothing asked today.", "no bar");
  eq([noBars("week", empty()), noBars("week", empty(4)), noBars("week", week())], ["Nothing asked in this week", "No question said what it used", null], "what stands over it");
  const tip = barTip("week", week(), 5)!;
  eq(tip, { title: "Tuesday 29 December", parts: [{ at: 0, name: "Orrery", tokens: "62,000" }, { at: 1, name: "Backlog", tokens: "11,000" }], foot: "73 questions · $0.25" }, "one bar");
  eq(tipSentence(tip), "Tuesday 29 December. Orrery 62,000. Backlog 11,000. 73 questions, $0.25", "and heard");
  eq([barTip("week", week(), 0)!.foot, barTip("week", week(), 9)], ["Nothing asked", null], "an empty day, and one that is gone");
  eq(barTip("day", week({ buckets: [{ at: "2026-12-30T23", v: [1, 0, 0, 0], n: 1 }] }), 0)!.title, "30 December, 23:00 to 00:00", "the last hour");
  eq(legend(week()).map((l) => [l.at, l.name, l.tokens, l.cost]), [[0, "Orrery", "318k", "$0.31"], [1, "Backlog", "130k", "$0.90"], [3, "3 others", "1.9k", "–"]], "who has nothing here is left out, the others keep their colour");
});

test("a_bar_keeps_every_part_in_sight", () => {
  eq(ticks(week()), [0, 50_000, 100_000], "round ticks over the tallest bar");
  eq([ticks(empty()), ticks(week({ buckets: [{ at: "2026-12", v: [1_300_000], n: 1 }] }))], [[0, 1, 2], [0, 1_000_000, 2_000_000]], "small and large");
  const rows = barRows(week(), 100);
  eq([rows[0], rows[5], rows[6]], [{}, { s0: 60_000, g0: 2_000, t1: 11_000 }, { s0: 38_000, g0: 2_000, t3: 1_000 }], "two points of ground under the top part, which is one point high at least");
  const days = week({ buckets: Array.from({ length: 30 }, (_, i) => ({ at: `2026-12-${String(i + 1).padStart(2, "0")}`, v: [0], n: 0 })) });
  eq(under("month", days, false).map((l) => l.text), ["1 Dec", "8 Dec", "15 Dec", "22 Dec", "29 Dec"], "every seventh day");
  const year = week({ buckets: Array.from({ length: 12 }, (_, i) => ({ at: `2026-${String(i + 1).padStart(2, "0")}`, v: [0], n: 0 })) });
  eq([under("year", year, false).length, under("year", year, true).map((l) => l.text)], [12, ["Jan", "Mar", "May", "Jul", "Sep", "Nov"]], "every second month when narrow");
});

test("an_older_answer_never_replaces_a_newer_one", async () => {
  const seen: string[] = [];
  const page = lastOnly<string>((v) => seen.push(v), (e) => seen.push(`✗ ${e}`));
  let slow = (_: string) => {};
  let broken = (_: string) => {};
  page.ask(new Promise((ok) => (slow = ok)));
  page.ask(new Promise((_, no) => (broken = no)));
  page.ask(Promise.resolve("month"));
  slow("week");
  broken("gone");
  await later();
  eq(seen, ["month"], "only the last asked");
  page.ask(Promise.resolve("year"));
  page.drop();
  await later();
  eq(seen, ["month"], "none once the page is closed");
});

test("events_read_once_in_two_seconds_and_the_last_is_not_lost", () => {
  let reads = 0;
  let due: (() => void) | undefined;
  const e = atMostEvery(2000, () => reads++, { set: (fn, ms) => (eq(ms, 2000, "two seconds"), (due = fn), 1), clear: () => (due = undefined) });
  const tick = () => {
    const fn = due;
    due = undefined;
    fn?.();
  };
  e.call();
  eq(reads, 1, "the first at once");
  e.call(), e.call(), e.call();
  eq(reads, 1, "none while the two seconds run");
  tick();
  eq(reads, 2, "one for all that came");
  tick();
  eq([reads, due === undefined], [2, true], "then no timer runs");
  e.call(), e.call(), e.stop();
  tick();
  eq(reads, 3, "nothing after the page is closed");
});
