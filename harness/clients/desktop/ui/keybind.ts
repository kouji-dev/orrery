// Binds the desktop's direct chords (`keys.ts` says which) and the leader's `f`; the Keys screen and Settings read them.
import { computed, effect, keymap, signal } from "nsh";
import { call, on, params } from "app/orrery.js";
import { KEYS } from "app/panels.js";
import { screen, say } from "app/state.js";
import { leaderKey } from "app/wiring.js";
import { resolve, type Preset } from "./keys.js";
import { mode, overlays, railOpen, setMode } from "./shell.js";

/** `[keys]` as `orrery.about` reads it, both files layered. */
export const keyConfig = signal<{ preset: Preset; bind: Record<string, string> }>({ preset: "orrery", bind: {} });
export const loadKeys = () =>
  call<{ keys?: { preset?: Preset; bind?: Record<string, string> } }>("about").then(
    (a) => keyConfig.set({ preset: a?.keys?.preset ?? "orrery", bind: a?.keys?.bind ?? {} }),
    () => undefined,
  );

export const chords = computed(() => resolve(keyConfig().preset, keyConfig().bind, params.leader ?? "ctrl+space"));

/** A row of the Keys screen: its direct chord, if one is set. */
export function chordOf(what: string, key: string): string | null {
  const c = chords();
  if (key === "1-9") return c["tab-1"] && c["tab-9"] ? `${c["tab-1"]} … ${c["tab-9"]}` : null;
  if (key === "n / p") return c["next-tab"] || c["previous-tab"] ? [c["next-tab"], c["previous-tab"]].filter(Boolean).join(" / ") : null;
  return what ? (c[what] ?? null) : null;
}

/** Runs what a chord names. */
function runChord(what: string, run: (what: string) => void) {
  if (what === "next-tab") return leaderKey("n", run);
  if (what === "previous-tab") return leaderKey("p", run);
  if (what.startsWith("tab-")) return leaderKey(what.slice(4), run);
  if (what === "sidebar") return railOpen.update((o) => !o);
  if (what === "mode") return setMode(mode() === "ide" ? "agent" : "ide");
  run(what);
}

/**
 * Starts the chords, once: bound while no screen or shell layer is open (those keep their own keys), and the
 * leader's `f` opens Go to. Every chord has ctrl, alt or meta, or is an F-key (the host refuses any other), and
 * nsh runs the app's bindings before a focused terminal hears the key: a bound chord never reaches the agent.
 */
export function watchKeys(run: (what: string) => void) {
  if (!KEYS.some(([, , what]) => what === "goto")) KEYS.splice(KEYS.length - 1, 0, ["f", "Go to a file, agent or command", "goto"]);
  on("leader", (l) => {
    if (l?.key === "f") run("goto");
  });
  loadKeys();
  // The window catches a chord whichever view or terminal has the keys (`orrery.chords`) and says which (`chord`);
  // the binding below is for a host that catches nothing (it hears the key only while the shell has the focus).
  on("chord", (c) => {
    const what = Object.entries(chords()).find(([, chord]) => chord === c?.chord)?.[0];
    if (what && !screen() && !overlays()) runChord(what, run);
  });
  let stop: (() => void) | null = null;
  effect(() => {
    stop?.();
    stop = null;
    const map = chords();
    const open = !(screen() || overlays() > 0) && Object.keys(map).length > 0;
    // None while a screen or a layer of the shell is open: those keep their own keys.
    call("chords", { chords: open ? Object.values(map) : [] }).catch(() => undefined);
    if (!open) return;
    try {
      stop = keymap.bind(Object.fromEntries(Object.entries(map).map(([what, chord]) => [chord, () => runChord(what, run)])));
    } catch (e) {
      say(`✗ A chord of [keys.bind] cannot be bound (${String(e)}): change it in Settings > Keys.`);
    }
  });
}
