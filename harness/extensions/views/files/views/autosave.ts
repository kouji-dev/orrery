// Autosave, apart from drawing: `[extensions.files] autosave` in config.toml (off, focus, delay), and when it saves.

/** off: only ctrl+s; focus: when the text or the tab loses the focus; delay: a second after the last edit. */
export type Autosave = "off" | "focus" | "delay";

export const AUTOSAVE_DELAY = 1000;

/** The setting as written; anything else is off. */
export const autosaveOf = (v: unknown): Autosave => (v === "focus" || v === "delay" ? v : "off");

/**
 * When to save: `edited(path)` after each edit (delay: once, `ms` after the last one), `left(path)` when the text or
 * the tab loses the focus (focus). `save(path)` checks the tab and the disk, as ctrl+s does.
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
