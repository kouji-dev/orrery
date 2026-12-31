// Settings › Cost (decision 0214): what the page says about the record's answer (`orrery.ask.usage`,
// `app/src/ask_usage.rs`), and when it reads again. No nsh here, so node tests it as it is.

export type Range = "day" | "week" | "month" | "year";
export type Split = "who" | "model";
export const RANGES: { value: Range; label: string }[] = [
  { value: "day", label: "Day" },
  { value: "week", label: "Week" },
  { value: "month", label: "Month" },
  { value: "year", label: "Year" },
];
export const SPLITS: { value: Split; label: string }[] = [
  { value: "who", label: "Who asked" },
  { value: "model", label: "Model" },
];

/** A name in the split: `id` is `""` for the callers past the colours. */
export interface Series {
  id: string;
  title: string;
  removed?: boolean;
  tokens: number;
  cost?: number;
}
/** An hour (`2026-12-30T14`), a day or a month (`2026-12`); `v` has one count per series. */
export interface Bucket {
  at: string;
  v: number[];
  n: number;
  cost?: number;
}
/** The tokens of a question or of many; a count nobody reported is left out. */
interface Counts {
  in?: number;
  cached?: number;
  written?: number;
  out?: number;
  cost?: number;
}
export interface Question extends Counts {
  at: string;
  who: string;
  title: string;
  what?: string;
  tier?: string;
  model?: string;
  /** False: Orrery counted the tokens from the length of the text. */
  exact?: boolean;
  result: string;
}
export interface Usage {
  from: string;
  to: string;
  total: Counts & { n: number; failed: number; silent: number; about: number; unpriced: number; keyCost?: number; pay?: string };
  /** Empty: nothing was ever asked. */
  series: Series[];
  buckets: Bucket[];
  asked: { id: string; title: string; n: number; removed?: boolean }[];
  unpriced: string[];
  rows: Question[];
  rowsTotal: number;
  linesFrom?: string;
  skipped: number;
  file: string;
}
export const PAGE = 50;

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/** `212 questions`, `1 question`. */
const count = (n: number, one: string, many = `${one}s`) => `${whole(n)} ${n === 1 ? one : many}`;
/** `78300` as `78,300`. */
export const whole = (n: number) => String(n).replace(/\B(?=(\d{3})+$)/g, ",");
/** `940`, `1.9k`, `606k`, `1.4M`. */
export function short(n: number): string {
  if (n < 1000) return String(n);
  if (n < 9950) return `${(n / 1000).toFixed(1)}k`;
  return n < 999_500 ? `${Math.round(n / 1000)}k` : `${(n / 1e6).toFixed(1)}M`;
}
/** The same for a screen reader: `606 thousand`. */
const spoken = (n: number) => short(n).replace(/k$/, " thousand").replace(/M$/, " million");
/** `$1.42`; under one cent three decimals; under a tenth of a cent `<$0.001`. */
export function price(dollars: number): string {
  if (dollars === 0) return "$0.00";
  if (dollars < 0.001) return "<$0.001";
  return `$${dollars.toFixed(dollars < 0.01 ? 3 : 2)}`;
}
const known = (n: number | undefined, words: (n: number) => string) => (n === undefined ? "–" : words(n));
/** The sum of what was reported; undefined when nothing was. */
const sum = (...parts: (number | undefined)[]) => {
  const said = parts.filter((p): p is number => p !== undefined);
  return said.length ? said.reduce((a, b) => a + b, 0) : undefined;
};

const date = (at: string) => ({ y: Number(at.slice(0, 4)), m: Number(at.slice(5, 7)) - 1, d: Number(at.slice(8, 10)) });
/** `30 December`. */
const dayMonth = (at: string) => `${date(at).d} ${MONTHS[date(at).m]}`;
const weekday = (at: string) => DAYS[new Date(Date.UTC(date(at).y, date(at).m, date(at).d)).getUTCDay()];

/** What the range covers, beside its switch: `30 December`, `24 to 30 December`, `January to December 2026`. */
export function spanText(range: Range, u: Pick<Usage, "from" | "to">): string {
  const [a, b] = [date(u.from), date(u.to)];
  if (range === "day") return dayMonth(u.to);
  if (range === "year") return `${MONTHS[a.m]}${a.y === b.y ? "" : ` ${a.y}`} to ${MONTHS[b.m]} ${b.y}`;
  return `${a.m === b.m && a.y === b.y ? a.d : dayMonth(u.from)} to ${dayMonth(u.to)}`;
}

export interface Tile {
  label: string;
  value: string;
  sub: string;
  /** The whole number, for its tooltip. */
  full: string;
  spoken: string;
}
/** The five tiles. `≈` marks a sum with a count Orrery made itself. */
export function tiles(u: Usage): Tile[] {
  const t = u.total;
  const none = t.n === 0;
  const fresh = sum(t.in, t.written);
  const all = sum(fresh, t.cached, t.out);
  const about = t.about > 0;
  const share = (part?: number) => (part === undefined || !all ? "" : `${Math.round((part / all) * 100)} %`);
  const tile = (label: string, n: number | undefined, sub: string, marked: boolean): Tile => ({
    label,
    value: none ? "0" : known(n, (x) => (marked ? "≈" : "") + short(x)),
    sub,
    full: n === undefined ? "" : whole(n),
    spoken: [label, none ? "0" : n === undefined ? "not reported" : `${marked ? "about " : ""}${spoken(n)}`, sub].filter(Boolean).join(", "),
  });
  // Short here: the whole count does not fit the tile, and stands beside Questions.
  const asked = `${short(t.n)} ${t.n === 1 ? "question" : "questions"}${t.failed ? `, ${short(t.failed)} failed` : ""}`;
  const cost = none ? "$0.00" : known(t.cost, price);
  const pays = none ? "" : t.cost === undefined ? "no price known" : t.pay === "plan" ? "your plan is not billed" : t.keyCost ? `${price(t.keyCost)} of it on your key` : "an estimate";
  return [
    tile("Tokens", all, asked, about),
    tile("Input", fresh, share(fresh), about),
    tile("From the cache", t.cached, t.cached ? "costs less" : "", false),
    tile("Output", t.out, share(t.out), about),
    { label: "Estimated price", value: cost, sub: pays, full: t.cost === undefined ? "" : cost, spoken: ["Estimated price", cost === "–" ? "" : cost, pays].filter(Boolean).join(", ") },
  ];
}

/** A caller whose extension is gone keeps its id: `backlog, removed`. */
export const nameOf = (s: { title: string; removed?: boolean }) => (s.removed ? `${s.title}, removed` : s.title);
const UNIT: Record<Range, string> = { day: "hour", week: "day", month: "day", year: "month" };
export const chartTitle = (range: Range) => `Tokens each ${UNIT[range]}`;

/** What stands over a chart with no bar: nothing was asked, or no question said what it used. Null: there are bars. */
export function noBars(range: Range, u: Usage): string | null {
  if (u.buckets.some((b) => b.v.some((n) => n > 0))) return null;
  if (u.total.n) return "No question said what it used";
  return range === "day" ? "Nothing asked today" : `Nothing asked in this ${range}`;
}

/** The left axis's three ticks, the last over the tallest bar: 1, 2, 3, 5 or 6 times a power of ten apart. */
export function ticks(u: Usage): [number, number, number] {
  const max = Math.max(1, ...u.buckets.map((b) => b.v.reduce((x, y) => x + y, 0)));
  for (let p = 1; ; p *= 10) {
    const c = [1, 2, 3, 5, 6].find((k) => k * p * 2 >= max);
    if (c) return [0, c * p, 2 * c * p];
  }
}

/** Under the axis: which bars have words, and what they say. */
export function under(range: Range, u: Usage, narrow: boolean): { at: number; text: string }[] {
  const every = { day: 6, week: 1, month: 7, year: narrow ? 2 : 1 }[range];
  const text = (at: string) => (range === "day" ? String(Number(at.slice(11, 13))) : range === "year" ? MONTHS[date(at).m].slice(0, 3) : `${date(at).d} ${MONTHS[date(at).m].slice(0, 3)}`);
  return u.buckets.map((b, i) => ({ at: i, text: text(b.at) })).filter((l) => l.at % every === 0);
}

/** A bar's part as the plot stacks it: `s<i>` a part with another over it, `g<i>` the ground over that part, `t<i>` the top one. */
export type BarRow = Record<string, number>;
/** `px`: the plot's height. Two points of ground stand between two parts, and a part is never under one point high. */
export function barRows(u: Usage, px: number): BarRow[] {
  const point = ticks(u)[2] / px;
  return u.buckets.map((b) => {
    const row: BarRow = {};
    const last = b.v.reduce((at, n, i) => (n > 0 ? i : at), -1);
    b.v.forEach((n, i) => {
      if (n <= 0) return;
      if (i === last) return void (row[`t${i}`] = Math.max(point, n));
      row[`s${i}`] = Math.max(point, n - 2 * point);
      row[`g${i}`] = 2 * point;
    });
    return row;
  });
}

/** The bar in full: `Tuesday 29 December`, `30 December, 08:00 to 09:00`, `June 2026`. */
export function barTitle(range: Range, at: string): string {
  if (range === "year") return `${MONTHS[date(at).m]} ${date(at).y}`;
  if (range !== "day") return `${weekday(at)} ${dayMonth(at)}`;
  const h = Number(at.slice(11, 13));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${dayMonth(at)}, ${two(h)}:00 to ${two((h + 1) % 24)}:00`;
}
export interface BarTip {
  title: string;
  /** `at`: the series' place, for its colour. */
  parts: { at: number; name: string; tokens: string }[];
  foot: string;
}
export function barTip(range: Range, u: Usage, i: number): BarTip | null {
  const b = u.buckets[i];
  if (!b) return null;
  return {
    title: barTitle(range, b.at),
    parts: b.v.flatMap((n, at) => (n > 0 && u.series[at] ? [{ at, name: nameOf(u.series[at]), tokens: whole(n) }] : [])),
    foot: b.n ? `${count(b.n, "question")}${b.cost === undefined ? "" : ` · ${price(b.cost)}`}` : "Nothing asked",
  };
}
/** The same words for a screen reader, on each step of the arrow keys. */
export const tipSentence = (t: BarTip) => [t.title, ...t.parts.map((p) => `${p.name} ${p.tokens}`), t.foot.replace(" · ", ", ")].join(". ");

/** The chart in one sentence: `Tokens each day, 24 to 30 December, by who asked. Most on 29 December: 73 thousand.` */
export function chartSentence(range: Range, split: Split, u: Usage): string {
  const totals = u.buckets.map((b) => b.v.reduce((x, y) => x + y, 0));
  const most = Math.max(0, ...totals);
  const b = u.buckets[totals.indexOf(most)];
  const where = b && (range === "year" ? `in ${barTitle(range, b.at)}` : range === "day" ? `at ${b.at.slice(11, 13)}:00` : `on ${dayMonth(b.at)}`);
  return `${chartTitle(range)}, ${spanText(range, u)}, by ${split === "who" ? "who asked" : "model"}. ${most ? `Most ${where}: ${spoken(most)}.` : `${noBars(range, u)}.`}`;
}
export const legend = (u: Usage) =>
  u.series.flatMap((s, at) => (s.tokens > 0 ? [{ at, name: nameOf(s), tokens: short(s.tokens), cost: known(s.cost, price) }] : []));

const KIND: Record<string, string> = { "session-line": "Session line", "folder-line": "Folder line", simple: "Simple work", intelligent: "Hard work" };
const BAD: Record<string, string> = { timeout: "Timed out", failed: "Failed", unreadable: "Not readable", cancelled: "Cancelled" };
export interface Row {
  when: string;
  who: string;
  /** `Timed out`; null: it was answered. */
  bad: string | null;
  kind: string;
  in: string;
  cache: string;
  out: string;
  price: string;
}
/** A question of the list. `today`: the last day of the range, whose questions show the time alone. */
export function rowOf(q: Question, today: string): Row {
  const [day, now] = [date(q.at), date(today)];
  const time = q.at.slice(11, 16);
  const about = (n: number) => (q.exact === false ? "≈" : "") + short(n);
  return {
    when: q.at.slice(0, 10) === today ? time : `${day.d} ${MONTHS[day.m].slice(0, 3)}${day.y === now.y ? "" : ` ${day.y}`} ${time}`,
    who: q.title,
    bad: BAD[q.result] ?? null,
    kind: [KIND[q.what ?? ""] ?? KIND[q.tier ?? ""], q.model].filter(Boolean).join(" · "),
    in: known(sum(q.in, q.written), about),
    cache: known(q.cached, short),
    out: known(q.out, about),
    price: known(q.cost, price),
  };
}
/** The list's own line: `1 to 50 of 212`; null: one page holds them all. */
export const pageText = (page: number, total: number) => (total > PAGE ? `${whole(page * PAGE + 1)} to ${whole(Math.min(total, (page + 1) * PAGE))} of ${whole(total)}` : null);

/** The lines under the list, only those that are true. */
export function foot(u: Usage): string[] {
  const t = u.total;
  const is = (n: number) => (n === 1 ? "is" : "are");
  const models = u.unpriced.length > 3 ? `${u.unpriced.slice(0, 3).join(", ")} and ${u.unpriced.length - 3} more` : u.unpriced.join(", ");
  return [
    "The price is an estimate made by your agent’s own program on the day of each question, as if you paid with a key.",
    "Not counted here: your own sessions, and an agent that a view started by itself.",
    t.unpriced ? `No price is known for ${models || "some questions"}: ${count(t.unpriced, "question")} ${is(t.unpriced)} not in the price.` : "",
    t.about ? `${count(t.about, "question")} did not say ${t.about === 1 ? "its" : "their"} tokens. They are counted from the length of the text and marked ≈.` : "",
    t.silent ? `${count(t.silent, t.silent > t.failed ? "question" : "failed question")} did not say what ${t.silent === 1 ? "it" : "they"} used.` : "",
    u.linesFrom ? `Before ${dayMonth(u.linesFrom)} only each day’s total is kept, so those questions are not in the list.` : "",
    u.skipped ? `${count(u.skipped, "line")} of ${u.file} ${u.skipped === 1 ? "does" : "do"} not read and ${is(u.skipped)} left out.` : "",
  ].filter(Boolean);
}

/** Only the last asked answer counts: nothing is heard of an older one, whether it came or failed. */
export function lastOnly<T>(done: (v: T) => void, failed: (e: unknown) => void) {
  let last = 0;
  return {
    ask(p: Promise<T>) {
      const mine = ++last;
      p.then(
        (v) => (mine === last ? done(v) : undefined),
        (e) => (mine === last ? failed(e) : undefined),
      );
    },
    drop: () => void last++,
  };
}

/** `run` at once, then at most once in `ms`, and once more after the last call that came in between. */
export function atMostEvery(ms: number, run: () => void, timer: { set: (fn: () => void, ms: number) => number; clear: (id: number) => void }) {
  let id: number | undefined;
  let again = false;
  const go = () => {
    run();
    again = false;
    id = timer.set(() => {
      id = undefined;
      if (again) go();
    }, ms);
  };
  return {
    call: () => (id === undefined ? go() : void (again = true)),
    stop: () => {
      if (id !== undefined) timer.clear(id);
      id = undefined;
      again = false;
    },
  };
}
