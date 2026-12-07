// What a press on a row of the Files tree does on the desktop (decision 0167 §7), apart from the drawing:
// one press on a changed file opens Changes on it, on any other file it only selects; a double press on a file opens
// it in a tab; a press on a folder folds or unfolds it.
//
// Limits:
// - The single press waits `DOUBLE_PRESS_MS` (Windows' default double-click time) before it opens Changes, so the
//   first press of a double press never flashes the dialog. A system set to a longer double-click time can still
//   see Changes open before its second press: nsh does not give the system's time to a view.

/** How long a single press waits for a second one, in ms. */
export const DOUBLE_PRESS_MS = 500;

export type PressDo = "toggle" | "select" | "changes" | "open";

/** What the `clicks`th press does on a row: a folder, or a file that git reports `changed` or not. */
export function pressDo(folder: boolean, changed: boolean, clicks: number): PressDo {
  if (folder) return "toggle";
  if (clicks >= 2) return "open";
  return changed ? "changes" : "select";
}

/**
 * A single press's action held back until no second press on the same row came within `ms`; a second press cancels
 * it and runs the double's at once. A second press is the platform's (`clicks` 2) or one on the row still held: a
 * row drawn again between the presses counts its clicks from 1. `cancel` drops a held one.
 */
export function pressGate(ms = DOUBLE_PRESS_MS, later = setTimeout, drop = clearTimeout) {
  let held: ReturnType<typeof setTimeout> | undefined;
  let heldId: string | undefined;
  const cancel = () => {
    if (held !== undefined) drop(held);
    held = heldId = undefined;
  };
  return {
    press(id: string, clicks: number, single: (() => void) | undefined, double: () => void) {
      const second = clicks >= 2 || heldId === id;
      cancel();
      if (second) return double();
      heldId = id;
      held = later(() => {
        held = heldId = undefined;
        single?.();
      }, ms);
    },
    cancel,
  };
}
