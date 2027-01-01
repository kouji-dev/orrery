// What a comment on a web page says and how it is found again (decision 0225): the questions to the page, the checks of its
// answers, the place of a part and how it reads back, where the app's box goes. Pure: no nsh, no @getorrery/app.
//
// The page can answer anything, so an answer is taken only when it fits its question and every field is of its type and
// size: a wrong one is dropped whole, and a text that is taken is one plain line.
import { bare, cleanUrl, originOf, ownPage, toUrl, webName } from "./address";
import { SCRIPT } from "./in-page";

export interface Point {
  x: number;
  y: number;
}
export interface Size {
  w: number;
  h: number;
}
export type Box = Point & Size;
/** What finds a part again. `tag` is "" when only its path is known: an agent's. */
export interface Mark {
  tag: string;
  text: string;
  find: string;
  near: string;
}
/** A part under a point. `holds`: the point is on its empty space, `spot` in percent of it. */
export interface Part extends Mark {
  box: Box;
  spot: [number, number];
  holds: boolean;
}
export type Found = "same" | "moved" | "changed" | "gone" | "hidden";
export interface Stand {
  as: Found;
  box: Box | null;
}
export interface Heading {
  level: number;
  text: string;
  find: string;
}
export interface PageField {
  label: string;
  type: string;
  value?: string;
  filled: boolean;
  find: string;
}
export interface Copy {
  text: string;
  headings: Heading[];
  fields: PageField[];
  cut: boolean;
}

/** `n` its number, `o` the origin it is for, `w` the pane's width. `marks` with no number ends the following. */
export type Ask = { n: string; o: string; w: number } & (
  | { op: "part"; x: number; y: number }
  | { op: "wheel"; x: number; y: number; dx: number; dy: number }
  | { op: "show"; mark: Mark }
  | { op: "marks"; marks: Mark[] }
  | { op: "read" }
);
/** `href`: the page's own address, of the origin that was asked. */
export type Answer = { href: string; part?: Part | null; marks?: Stand[]; mark?: Stand; read?: Copy };

/** The program a question is. Only JSON of checked values goes in it. */
export const script = (q: Ask) => `(${SCRIPT})(${JSON.stringify(q).replace(/[\u2028\u2029]/g, (c) => (c === "\u2028" ? "\\u2028" : "\\u2029"))});true`;

/** An answer's most characters; the whole of a page may be longer. */
const LONG = 40_000;
const LONG_READ = 200_000;
/** The most circles one page is asked for. */
export const MARKS_MAX = 100;
const TEXT = 200;
const NEAR = 80;
const FIND = 300;
const TAG = /^[a-z][a-z0-9-]{0,40}$/;

const cut = (s: string, max: number) => Array.from(s.slice(0, max * 2)).slice(0, max).join("").trim();
/** One plain line: no control or direction character, white space made one. As `one` of `in-page.ts`, or a part would not be found by its words. */
const plain = (s: string, max: number) => cut(s.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\s]+/gu, " ").trim(), max);

/** Drops the answer: `answer` catches it. */
const odd = (): never => {
  throw new Error("not an answer");
};
const text = (v: unknown, max: number) => (typeof v === "string" ? plain(v, max) : odd());
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : odd());
const flag = (v: unknown) => (typeof v === "boolean" ? v : odd());
const list = (v: unknown, max: number): any[] => (Array.isArray(v) && v.length <= max ? v : odd());

/** A box in the pane's points, cut to the pane; null when none of it is there. */
function boxIn(v: any, k: number, size: Size): Box | null {
  const [x, y, w, h] = [v?.x, v?.y, v?.w, v?.h].map((n) => num(n) * k);
  const [l, t, r, b] = [Math.max(0, x), Math.max(0, y), Math.min(size.w, x + w), Math.min(size.h, y + h)];
  return r - l >= 1 && b - t >= 1 ? { x: l, y: t, w: r - l, h: b - t } : null;
}
function partIn(v: any, k: number, size: Size): Part {
  if (typeof v?.tag !== "string" || !TAG.test(v.tag)) odd();
  const spot = list(v.spot, 2).map((n) => Math.max(0, Math.min(100, Math.round(num(n)))));
  return { tag: v.tag, text: text(v.text, TEXT), find: text(v.find, FIND), near: text(v.near, NEAR), box: boxIn(v.box, k, size) ?? odd(), spot: spot.length === 2 ? [spot[0], spot[1]] : odd(), holds: flag(v.holds) };
}
const FOUND: Found[] = ["same", "moved", "changed", "gone", "hidden"];
function standIn(v: any, k: number, size: Size): Stand {
  const as = FOUND.find((f) => f === v?.as) ?? odd();
  const box = v.box === null || as === "gone" ? null : boxIn(v.box, k, size);
  return { as: as !== "gone" && !box ? "hidden" : as, box };
}
/** The fields whose value never leaves the page, said again here. */
const UNSAID = /^(password|hidden|file)$/;
function copyIn(v: any): Copy {
  if (typeof v?.text !== "string") odd();
  return {
    // Its lines stay: the one text that is not one line.
    text: v.text.slice(0, 50_000).replace(/\r\n?/g, "\n").replace(/[^\P{Cc}\n\t]|[\p{Cf}\p{Zl}\p{Zp}]/gu, ""),
    headings: list(v.headings, 200).map((h) => ({ level: Math.max(1, Math.min(9, Math.round(num(h?.level)))), text: text(h.text, TEXT), find: text(h.find, FIND) })),
    fields: list(v.fields, 200).map((f) => {
      const type = text(f?.type, 20);
      return { label: text(f.label, TEXT), type, ...(f.value === undefined || UNSAID.test(type) ? {} : { value: text(f.value, TEXT) }), filled: flag(f.filled), find: text(f.find, FIND) };
    }),
    cut: flag(v.cut),
  };
}

/** What a page's message says to `q`, in the points of a pane `size`; null when it is not its answer, or not well formed. */
export function answer(data: unknown, q: Ask, size: Size): Answer | null {
  // Before it is read as JSON: a page can send what it likes, as often as it likes.
  if (typeof data !== "string" || data.length > (q.op === "read" ? LONG_READ : LONG) || !data.includes(`"${q.n}"`)) return null;
  try {
    const v = JSON.parse(data);
    if (!v || v.n !== q.n || typeof v.href !== "string" || originOf(v.href) !== q.o) return null;
    const wide = num(v.w);
    if (wide <= 0) return null;
    const k = size.w / wide;
    const href = v.href;
    if (q.op === "part" || q.op === "wheel") return { href, part: v.part === null ? null : partIn(v.part, k, size) };
    if (q.op === "show") return { href, mark: standIn(v.mark, k, size) };
    if (q.op === "read") return { href, read: copyIn(v.read) };
    const marks = list(v.marks, q.marks.length);
    return marks.length === q.marks.length ? { href, marks: marks.map((m) => standIn(m, k, size)) } : null;
  } catch {
    return null;
  }
}

/** FNV-1a, 32 bits, as 8 hex figures. */
function hash(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
  return (h >>> 0).toString(16).padStart(8, "0");
}
/** What a person calls a part whose tag says little. */
const NAMES: Record<string, string> = { a: "link", img: "image", svg: "icon", p: "text", span: "text", li: "list item", input: "field", textarea: "field", select: "list", div: "part", section: "part", h1: "heading", h2: "heading", h3: "heading" };
/** A part in words: `button "Pay 12.00"`. */
export const nameOf = (m: { tag: string; text: string }) => `${NAMES[m.tag] ?? m.tag}${m.text ? ` "${m.text.length > 80 ? `${cut(m.text, 79)}…` : m.text}"` : ""}`;
/** A page in words: its address without scheme and values. */
export const whereOf = (url: string) => {
  const name = plain(webName(bare(url)), TEXT);
  return name.length > 90 ? `${cut(name, 89)}…` : name;
};

/** The place of a part, or of the whole page, as a comment keeps it. The app's limits: `at` and `label` 200 characters, `quote` 2,000. */
export function placeOf(url: string, part: Part | null): { at: string; label: string; quote: string } {
  const page = cleanUrl(url);
  const spot = part?.holds ? `${part.spot[0]}% ${part.spot[1]}%` : "";
  const quote = part
    ? [["Address", page], ["Element", part.tag], ["Text", part.text], ["Near", part.near], ["Find", part.find], ["Spot", spot]].filter(([, v]) => v).map(([k, v]) => `${k}: ${v}`).join("\n")
    : `Address: ${page}`;
  // The words typed for one place wait under its `at`: two parts whose addresses are cut alike must not share it.
  const at = `${cut(`${page} ${part?.find ?? ""}`, 180)} #${hash([page, part?.find, part?.tag, part?.text, part?.near, spot].join("\n"))}`;
  return { at, label: `${part ? nameOf(part) : "the whole page"} · ${whereOf(page)}`, quote };
}

/**
 * The page and the part of a place, or null when it does not read: no address of this computer, or one kept without its
 * path. `mark` is null for the whole page. With no quote it is an agent's: an address, a space, a CSS path.
 */
export function readPlace(place: { at?: unknown; quote?: unknown }): { url: string; mark: Mark | null } | null {
  const WHOLE = /^\w+:\/\/[^/]*\//;
  const page = (typed: string) => {
    const url = cleanUrl(toUrl(typed));
    return typed && !/\s/.test(typed) && ownPage(url) && WHOLE.test(url) ? url : null;
  };
  if (typeof place.quote === "string" && place.quote) {
    const lines = new Map<string, string>();
    for (const line of place.quote.split("\n").slice(0, 10)) {
      const [, key, value] = /^([A-Z][a-z]+): (.*)$/.exec(line) ?? [];
      if (key && !lines.has(key)) lines.set(key, value);
    }
    const kept = lines.get("Address") ?? "";
    const url = page(kept);
    // Kept as its origin alone, for its length: the page it was on is not known any more.
    if (!url || !WHOLE.test(kept)) return null;
    const tag = lines.get("Element");
    if (tag === undefined) return lines.size === 1 ? { url, mark: null } : null;
    if (!TAG.test(tag)) return null;
    return { url, mark: { tag, text: plain(lines.get("Text") ?? "", TEXT), find: plain(lines.get("Find") ?? "", FIND), near: plain(lines.get("Near") ?? "", NEAR) } };
  }
  if (typeof place.at !== "string") return null;
  const [, typed = "", find = ""] = /^(\S+)(?: +(.*))?$/.exec(place.at.trim()) ?? [];
  const url = page(typed);
  return url ? { url, mark: find ? { tag: "", text: "", find: plain(find, FIND), near: "" } : null } : null;
}

/** The app's box: its width, and the height it has with a quote. The app puts it 8 points under the point it is given. */
const BOX_W = 400;
const BOX_H = 340;
const GAP = 8;
/** Where the app's box goes so that it does not cover `part`: under it, else at a side, else over it; at the press when the part leaves no room. */
export function boxAt(part: Box, press: Point, pane: Size): Point {
  const x = Math.max(1, Math.min(part.x, pane.w - BOX_W));
  const beside = Math.max(0, Math.min(part.y, pane.h - BOX_H)) - GAP;
  if (part.y + part.h + GAP + BOX_H <= pane.h) return { x, y: part.y + part.h };
  if (part.x + part.w + GAP + BOX_W <= pane.w) return { x: part.x + part.w + GAP, y: beside };
  if (part.x - GAP - BOX_W >= 0) return { x: Math.max(1, part.x - GAP - BOX_W), y: beside };
  if (part.y - GAP - BOX_H >= 0) return { x, y: part.y - 2 * GAP - BOX_H };
  return press;
}
