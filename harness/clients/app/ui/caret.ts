// The window terminals' caret blink: one signal and one timer for every terminal, on BLINK_MS, off BLINK_MS. Only a
// focused terminal's blinking caret reads `caretLit` (`caretStyle`), and the timer stops itself two beats after the
// last read: no terminal with the keys, a hidden one, or the window in the background costs nothing.
import * as nsh from "nsh";
import { signal } from "nsh";
import { BLINK_MS } from "./sgr.js";

declare function clearInterval(id: number | undefined): void;

const lit = signal(true);
let timer: number | undefined;
let readAt = 0;

function tick() {
  if (Date.now() - readAt > 2 * BLINK_MS) {
    clearInterval(timer);
    timer = undefined;
    lit.set(true);
    return;
  }
  lit.set(!lit());
}

/** Whether the blinking caret is on now (reactive), its timer started on the first read. */
export function caretLit(): boolean {
  readAt = Date.now();
  timer ??= setInterval(tick, BLINK_MS);
  return lit();
}

/** The caret back on for a full beat: the program wrote (an echo of what was typed, a move), as terminals do on input. */
export function caretWake() {
  if (timer === undefined) return;
  clearInterval(timer);
  timer = setInterval(tick, BLINK_MS);
  lit.set(true);
}

/** Whether the window has the focus (nsh's `lifecycle()`): a window in the background shows a hollow, steady caret. */
export const windowActive = (): boolean => String((nsh as any).lifecycle?.() ?? "active") === "active";
