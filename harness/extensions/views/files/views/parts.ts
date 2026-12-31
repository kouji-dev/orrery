// A text file over the 4 MB one call reads, always read only: its parts read one after the other and joined up to
// `WHOLE`, one part at a time over it.

// By namespace: an app before `readTextPart` has none, and naming it would stop Files from loading there.
import * as app from "@getorrery/app";
import type { Result, TextPart } from "@getorrery/app";
import { docOf, isMissing, LONG_LINE, problem, type Big, type Doc } from "./files";
import { utf8 } from "./history";

/** The most one part holds, in bytes (the node's `VIEW_CAP_BYTES`). */
export const PART = 4 * 1024 * 1024;
/** The largest file shown whole. nsh's Editor takes 20 MB in 0.7 s, and a view has 256 MB in all: 100 MB ended it. */
export const WHOLE = 20 * 1024 * 1024;
/** Past the end of any file: the answer holds its size and its time, and no text. */
const PAST_END = 2 ** 52;

const readPart = (app as { readTextPart?: typeof app.readTextPart }).readTextPart;

const read = async (path: string, from: number): Promise<Result<TextPart>> =>
  readPart ? readPart(path, from) : { ok: false, error: "over 4 MB, more than a view reads in this version of the app.", code: "app" };

/** Why a part was not read. `more than a view reads` is what `cannotShow` knows a file too large by. */
function notRead(r: Result<TextPart>): Doc {
  const code = !r.ok && "error" in r ? r.code : undefined;
  if (code === "app") return { ok: false, ...problem(r, "Update Orrery Desktop, then open the file again.") };
  if (code !== "unsupported") return { ok: false, ...(isMissing(r) ? problem(r) : problem(r, "Check that the machine is connected, then try again (ctrl+r).")) };
  const on = app.focused()?.machine ?? app.LOCAL_MACHINE;
  return on === app.LOCAL_MACHINE
    ? { ok: false, why: "over 4 MB, more than a view reads from Orrery's service, which is from before this update.", fix: "Restart it (Commands › Restart service), then press ctrl+r." }
    : { ok: false, why: `over 4 MB, more than a view reads from the Orrery on ${on}.`, fix: "Update Orrery there, then press ctrl+r." };
}

/** Count `text`'s lines into `b`: part by part, as one call that walks 20 MB is near the 2 s nsh gives it.
 * shortcut: a `\r` alone is no line end here, as it is in the Editor: count it too if such a file turns up. */
function count(text: string, b: { lines: number; long: boolean }) {
  for (let from = 0; ; b.lines++) {
    const end = text.indexOf("\n", from);
    if ((end < 0 ? text.length : end) - from > LONG_LINE) b.long = true;
    if (end < 0) return;
    from = end + 1;
  }
}

/**
 * The file: whole up to `WHOLE`, else the part at byte `from`. `told` hears how much is read after each part, and
 * `live` is asked then: false drops what was read (`undefined`). A file that changes between two parts is read again
 * once; if it still changes, its parts are joined all the same, and `movedOn` says so.
 */
export async function loadLarge(path: string, from: number, live: () => boolean, told: (read: number, size: number) => void, again = false): Promise<Doc | undefined> {
  const texts: string[] = [];
  const b: Big = { size: 0, modified: 0, lines: 1, long: false };
  let lossy = false;
  for (let at = from; ; ) {
    const r = await read(path, at);
    if (!live()) return undefined;
    if (!r.ok) return notRead(r);
    const p = r.value;
    if (!texts.length) {
      // The part it was left on is gone, or the file is small enough to be shown whole now.
      if (at && (at >= p.size || p.size <= WHOLE)) return loadLarge(path, 0, live, told, again);
      if (!at) {
        const d = docOf({ ok: true, value: p.text, lossy: p.lossy });
        if (!d.ok || p.to >= p.size) return d;
      }
      b.size = p.size;
      b.modified = p.modified;
    } else if (!again && (p.size !== b.size || p.modified !== b.modified)) return loadLarge(path, from, live, told, true);
    count(p.text, b);
    lossy ||= !!p.lossy;
    texts.push(p.text);
    if (b.size > WHOLE) b.part = { from: p.from, to: p.to };
    // `to` not past `at`: it was cut short meanwhile.
    if (b.part || p.to >= b.size || p.to <= at) return { ok: true, text: texts.join(""), ...(lossy && { lossy }), big: b };
    at = p.to;
    told(at, b.size);
  }
}

export type Turn = "first" | "previous" | "next" | "last";

/** There is a part that way. */
export const canTurn = (b: Big, turn: Turn) => (turn === "first" || turn === "previous" ? b.part!.from > 0 : b.part!.to < b.size);

/** The start of `text` that holds `bytes` bytes, or a little more: a UTF-16 unit is at least a byte, also where it is not UTF-8. */
const holding = (text: string, bytes: number) => text.slice(0, (text.codePointAt(bytes - 1) ?? 0) > 0xffff ? bytes + 1 : bytes);

/** The part to turn to from `b`'s. One read backwards ends where `b`'s starts, or past it, so that no byte is skipped. */
export async function loadPart(path: string, b: Big, turn: Turn): Promise<Doc> {
  const { from, to } = b.part!;
  /** Where the part wanted ends, for one read backwards. */
  const end = turn === "previous" ? from : turn === "last" ? b.size : 0;
  const at = turn === "next" ? to : Math.max(0, end - PART);
  const r = await read(path, at);
  if (!r.ok) return notRead(r);
  const p = r.value;
  if (!p.text) return { ok: false, why: "The file is shorter than when it was read.", fix: "Press ctrl+r to read it again." };
  let { text, to: until } = p;
  let lossy = !!p.lossy;
  // The node ended it after a line: `b`'s starts inside the next one (not UTF-8, or a line over `PART`), read here too.
  while (until < end) {
    const more = await read(path, until);
    if (!more.ok) return notRead(more);
    if (more.value.to <= until) break; // cut short meanwhile
    text += holding(more.value.text, end - until);
    lossy ||= !!more.value.lossy;
    until = Math.min(more.value.to, end);
  }
  // Read backwards it starts inside a line, which belongs to the part before. Not when lossy: its bytes are not known.
  const cut = end && at && !p.lossy ? p.text.indexOf("\n") + 1 : 0;
  const inside = cut > 0 && cut < text.length;
  if (inside) text = text.slice(cut);
  const big: Big = { size: p.size, modified: p.modified, lines: 1, long: false, part: { from: p.from + (inside ? utf8(p.text.slice(0, cut)) : 0), to: until } };
  count(text, big);
  return { ok: true, text, ...(lossy && { lossy: true }), big };
}

/** The file on disk is not the one `b` was read from (or is gone). Its size and time only; a read that fails says nothing. */
export async function movedOn(path: string, b: Big): Promise<boolean> {
  const r = await read(path, PAST_END);
  return r.ok ? r.value.size !== b.size || r.value.modified !== b.modified : isMissing(r);
}

export const mb = (bytes: number) => Math.round(bytes / 1024 / 1024);

/** `Part 3 of 54 · 8 to 12 MB of 213 MB`. Parts end after a line, so their number is told from where one starts. */
export function partText(b: Big): string {
  const { from, to } = b.part!;
  const all = Math.ceil(b.size / PART);
  const n = to >= b.size ? all : Math.min(Math.ceil(from / PART) + 1, all - 1);
  return `Part ${n} of ${all} · ${mb(from)} to ${mb(to)} MB of ${mb(b.size)} MB`;
}
