// Autosave, apart from drawing: `[extensions.files] autosave` in config.toml (off, focus, delay), when it saves, and
// which tabs it never saves.

/** off: only ctrl+s; focus: when the text or the tab loses the focus; delay: a second after the last edit. */
export type Autosave = "off" | "focus" | "delay";

export const AUTOSAVE_DELAY = 1000;

/** The setting as written; anything else is off. */
export const autosaveOf = (v: unknown): Autosave => (v === "focus" || v === "delay" ? v : "off");

/** What a tab holds, as far as autosave cares. */
export interface Saveable {
  ok: boolean;
  /** Not UTF-8: a save would re-encode it. */
  lossy?: boolean;
  /** Over the size shown read only. */
  large?: boolean;
  image?: boolean;
  /** Changed on disk while edited: which to keep is the person's call. */
  stale?: boolean;
  modified: boolean;
}

/** Whether autosave may write the tab: an edited text, read losslessly, not changed on disk since. */
export const mayAutosave = (t: Saveable) => t.ok && t.modified && !t.lossy && !t.large && !t.image && !t.stale;

/**
 * When to save: `edited(path)` after each edit (delay: once, `ms` after the last one), `left(path)` when the text or
 * the tab loses the focus (focus). `save(path)` checks the tab itself (`mayAutosave`) and the disk.
 */
export function autosaver(mode: () => Autosave, save: (path: string) => void, ms = AUTOSAVE_DELAY) {
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  const clear = (path: string) => {
    const t = timers.get(path);
    if (t) clearTimeout(t);
    timers.delete(path);
  };
  return {
    edited(path: string) {
      if (mode() !== "delay") return;
      clear(path);
      timers.set(
        path,
        setTimeout(() => {
          timers.delete(path);
          save(path);
        }, ms),
      );
    },
    left(path: string) {
      if (mode() === "focus") save(path);
    },
    /** A save by hand or a reload: nothing is pending for it. */
    cancel: clear,
    stop() {
      for (const p of [...timers.keys()]) clear(p);
    },
  };
}
