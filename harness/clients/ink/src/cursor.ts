/**
 * No flashing cursor (decision 0033 §3).
 *
 * This client paints its caret (decision 0018), so the terminal's own cursor
 * has nowhere to be: it stays hidden. Ink hides it once, through `stderr`,
 * and only when `stderr` is a terminal; a frame is then written as erase +
 * redraw (or a whole clear when the screen is full), which a terminal may show
 * half done. Every write to the terminal is therefore one synchronized update
 * (mode 2026, ignored where unsupported) that hides the cursor before its
 * first cell, on the stream the cells go to.
 */

/** Begin a synchronized update. */
export const BEGIN = "\u001B[?2026h";
/** End it: the terminal shows the frame whole. */
export const END = "\u001B[?2026l";
/** Hide the terminal's cursor. */
export const HIDE = "\u001B[?25l";
/** Show it. */
export const SHOW = "\u001B[?25h";

/** What `framed` needs of a stream: its `write`. */
export interface Writable {
  write: (chunk: never, ...rest: never[]) => boolean;
}

/**
 * Wrap every string written to `stream` in a synchronized update that hides
 * the cursor first. Returns what gives the stream back: its own `write`, and
 * the cursor shown.
 */
export function framed(stream: Writable): () => void {
  const own = stream.write;
  const write = own.bind(stream) as (chunk: unknown, ...rest: unknown[]) => boolean;
  stream.write = ((chunk: unknown, ...rest: unknown[]): boolean =>
    typeof chunk === "string" && chunk !== ""
      ? write(`${BEGIN}${HIDE}${chunk}${END}`, ...rest)
      : write(chunk, ...rest)) as Writable["write"];
  return () => {
    stream.write = own;
    write(SHOW);
  };
}
