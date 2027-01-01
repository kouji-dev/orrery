// Where a comment stands in a text: the lines it was written on, found again after the file changed. Pure, no imports.
// Two copies, held equal by app-sdk-ts/test/threads.test.ts: clients/app/ui/sdk/places.ts (the app's, what a view's VM
// loads) and clients/app-sdk-ts/src/places.ts (the published package's). Change both.

/** Lines of a file. `quote`, `before` and `after` are what finds them again: `placeIn` takes them from the text. */
export interface FilePlace {
  /** From the repository's top, with `/`; an absolute path inside the session's folder is taken too. */
  file: string;
  /** From 1, both ends in. Without them the place is the whole file. */
  lines?: [number, number];
  /** `old`: a deleted line of a diff, numbered in the text before the change. */
  side?: "new" | "old";
  /** The lines' own text: 40 lines and 2,000 characters at most, a cut one ends in `…`. */
  quote?: string;
  /** Up to three lines above and below. */
  before?: string;
  after?: string;
  /** What to say of the place when no line of it is known. */
  label?: string;
}
/** A thing of an extension's own, by its id there: `label` names it for the person. The app adds `view`, the extension. */
export interface OwnPlace {
  readonly view?: string;
  at: string;
  label: string;
  quote?: string;
}
/**
 * A spot of a png or jpg, as `threads.picture` gave it. With `file`, a picture of the session's folder; with `label`, its
 * name, one the app alone keeps. Never both.
 */
export interface PicturePlace {
  file?: string;
  label?: string;
  /** `id` is the picture's own, as it was answered; `x` and `y` are percent from its top left, 0 to 100, kept to one decimal. */
  picture: { id: string; x: number; y: number; /** The number of the spot on that picture, from 1. The app gives it. */ readonly n?: number };
  lines?: never;
  side?: never;
  quote?: never;
  before?: never;
  after?: never;
}
/** What a thread is about: lines of a file, a spot of a picture, a thing of an extension's own, or `{}`, the session's whole work. */
export type Place = FilePlace | PicturePlace | OwnPlace | Record<string, never>;

/** Where a place stands in a text now: `moved` from its lines, or `changed`, the text between its neighbours. */
export interface Found {
  lines: [number, number];
  as: "same" | "moved" | "changed";
}

const QUOTE_LINES = 40;
const QUOTE_MAX = 2000;
const NEIGHBOURS = 3;
/** A neighbour's line is kept to this: a minified one is recognised by its start. */
const NEIGHBOUR_MAX = 200;
/** Neighbours further apart than this no longer mark the same place. */
const APART = 200;
/** A longer text is not indexed: its places are looked for at their own lines only. */
const INDEX_MAX = 2_000_000;

const split = (text: string) => text.split(/\r\n|\n|\r/);
const cut = (line: string, max: number) => (line.length > max ? `${line.slice(0, max - 1)}…` : line);
const isCut = (line: string) => line.endsWith("…");
const sameLine = (kept: string, line: string | undefined) => kept === line || (line !== undefined && isCut(kept) && line.startsWith(kept.slice(0, -1)));

interface Index {
  text: string;
  lines: string[];
  /** Each line's text to where it stands, from 0. */
  at: Map<string, number[]>;
}
let last: Index | undefined;
/** The text's lines, indexed once: a view looks for every place of the file it shows, one after the other. */
function indexOf(text: string): Index {
  if (last?.text === text) return last;
  const lines = split(text);
  const at = new Map<string, number[]>();
  lines.forEach((line, i) => {
    const l = at.get(line);
    if (l) l.push(i);
    else at.set(line, [i]);
  });
  return (last = { text, lines, at });
}

const standsAt = (block: string[], lines: string[], from: number) => from >= 0 && block.every((l, i) => sameLine(l, lines[from + i]));

/** Every line (from 0) `block` starts at. Looked for from its rarest line, so a block that starts with `}` is as fast. */
function all(block: string[], index: Index): number[] {
  let rare: number[] | undefined;
  let offset = 0;
  for (let i = 0; i < block.length; i++) {
    if (isCut(block[i])) continue;
    const l = index.at.get(block[i]);
    if (!l) return [];
    if (!rare || l.length < rare.length) (rare = l), (offset = i);
  }
  return (rare ?? index.lines.map((_, i) => i)).map((i) => i - offset).filter((from) => standsAt(block, index.lines, from));
}

/** A neighbour that says something: a blank line stands beside anything. */
const neighbour = (text: string | undefined) => (text?.trim() ? split(text) : undefined);

/**
 * Where `place` stands in `text`, or null when it cannot be told: its text stands nowhere, or at several places that its
 * neighbours do not tell apart. Its own line number never decides alone, or a block repeated above would take the comment.
 */
export function findPlace(place: Place, text: string): Found | null {
  if (!("file" in place) || !place.lines || !place.quote) return null;
  const { lines: own, quote: kept } = place as FilePlace & { lines: [number, number]; quote: string };
  const quote = split(kept);
  // A cut quote is shorter than its lines.
  const tall = Math.max(quote.length, own[1] - own[0] + 1);
  const found = (from: number): Found => ({ lines: [from + 1, from + tall], as: from === own[0] - 1 ? "same" : "moved" });
  if (text.length > INDEX_MAX) return standsAt(quote, split(text), own[0] - 1) ? found(own[0] - 1) : null;
  const index = indexOf(text);
  const before = neighbour(place.before as string | undefined);
  const after = neighbour(place.after as string | undefined);
  const hits = all(quote, index);
  // `}` or a blank line is no sign of its own.
  const weak = (kept.match(/[\p{L}\p{N}]/gu)?.length ?? 0) < 4;
  if (hits.length === 1 && !weak) return found(hits[0]);
  if (hits.length) {
    const beside = hits.filter((i) => (before && standsAt(before, index.lines, i - before.length)) || (after && standsAt(after, index.lines, i + tall)));
    return beside.length === 1 ? found(beside[0]) : null;
  }
  if (!before || !after) return null;
  const above = all(before, index);
  const below = all(after, index);
  if (above.length !== 1 || below.length !== 1) return null;
  const from = above[0] + before.length;
  const to = below[0];
  if (to < from || to - from > APART) return null;
  // Nothing left between them: the line that took its place.
  return { lines: [from + 1, Math.max(to, from + 1)], as: "changed" };
}

/** The place of `lines` (from 1, both ends in) of `file`, whose text is `text`, with what finds it again later. */
export function placeIn(file: string, text: string, lines: [number, number], side: "new" | "old" = "new"): FilePlace {
  const own = text.length > INDEX_MAX ? split(text) : indexOf(text).lines;
  const from = Math.max(1, Math.min(lines[0], own.length));
  const to = Math.max(from, Math.min(lines[1], own.length));
  const whole = own.slice(from - 1, to);
  const quote = whole.slice(0, QUOTE_LINES).join("\n");
  const near = (a: number, b: number) => own.slice(Math.max(0, a), b).map((l) => cut(l, NEIGHBOUR_MAX)).join("\n");
  const before = near(from - 1 - NEIGHBOURS, from - 1);
  const after = near(to, to + NEIGHBOURS);
  return {
    file,
    lines: [from, to],
    side,
    quote: whole.length > QUOTE_LINES ? cut(`${quote}…`, QUOTE_MAX) : cut(quote, QUOTE_MAX),
    ...(before ? { before } : {}),
    ...(after ? { after } : {}),
  };
}
