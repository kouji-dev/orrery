// Binds the desktop's direct chords (`keys.ts` says which) and its leader keys (`LEADER`); the Keys screen and
// Settings read them.
import { computed, effect, keymap, signal, untracked } from "nsh";
import { call, on, params } from "app/orrery.js";
import { KEYS } from "app/panels.js";
import { current, desktopCommands, screen, say, viewFocus } from "app/state.js";
import { findBytes, openFind, windowChords } from "app/terminal.js";
import { leaderKey } from "app/wiring.js";
import { catchNow, COMMANDS, ctrlByte, IN_TERMINAL, LEADER, resolve, TERMINAL_DEFAULT, type Preset } from "./keys.js";
import { changesFor, openChanges } from "./pane.js";
import { mode, overlays, railOpen, setMode, toggleSplit } from "./shell.js";
import { closeExtItem, closeExtPane, closeTab, cycleFolder, cycleTab, deskTabs, focusPane, focusToward, focusedPane, folderTabs, openSession, shownFolder, shownTab, showTab, togglePin } from "./tabs.js";
import { NO_HIST, remember, travel, type Spot } from "./nav.js";
import { showNextWaiting } from "./needs.js";

/** `[keys]` as `orrery.about` reads it, both files layered; `terminal` unset is `TERMINAL_DEFAULT`. */
export const keyConfig = signal<{ preset: Preset; bind: Record<string, string>; terminal: string[] }>({ preset: "orrery", bind: {}, terminal: TERMINAL_DEFAULT });
export const loadKeys = () =>
  call<{ keys?: { preset?: Preset; bind?: Record<string, string>; terminal?: string[] | null } }>("about").then(
    (a) => keyConfig.set({ preset: a?.keys?.preset ?? "orrery", bind: a?.keys?.bind ?? {}, terminal: a?.keys?.terminal ?? TERMINAL_DEFAULT }),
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

/** The views the graph and Performance keys open. */
const GRAPH = "git-graph:graph";
const PERFORMANCE = "performance:processes";

/** The commit and push keys open the Changes dialog on the shown session: commit and push are done there (the view
 *  declares no `commit` or `push` command a second press could run). */
function changesKey(name: "commit" | "push") {
  const t = untracked(current);
  const v = changesFor(t);
  if (!v) return say(`✗ ${name === "commit" ? "Commit" : "Push"} is the Changes add-on's: install Changes (Add-ons), then show a session in a git repository.`);
  openChanges(v.key, t);
}

/** Back / Forward: what was shown and focused, a move through it not added again (`nav.ts`). */
let hist = NO_HIST;
/** A place still open: its pane in any tab (it may have moved), or its pane-less tab. */
const alive = (s: Spot) => untracked(deskTabs).some((t) => (s.pane ? t.panes.some((p) => p.id === s.pane) : t.id === s.tab));
function goBy(by: 1 | -1) {
  const next = travel(hist, by, alive);
  if (!next) return;
  hist = next;
  const s = next.list[next.at];
  if (s.pane) focusPane(s.pane);
  else showTab(s.tab);
}

/** The desktop's commands with no leader key: Commands lists them with their chord, when one is set. */
export const NO_LEADER = ["back", "forward", "pin-folder"];
/** Runs one of the desktop's own commands (`LEADER`, `NO_LEADER`) picked in Commands or Go to; false when it is the app's. */
export let runOwn: (what: string) => boolean = () => false;

/** Runs what a chord names. */
function runChord(what: string, run: (what: string) => void, open?: (key: string) => unknown) {
  if (what === "next-tab") return leaderKey("n", run);
  if (what === "previous-tab") return leaderKey("p", run);
  if (what === "next-folder") return cycleFolder(1);
  if (what === "previous-folder") return cycleFolder(-1);
  if (what === "pin-folder") return togglePin();
  if (what.startsWith("tab-")) return leaderKey(what.slice(4), run);
  if (what === "sidebar") return railOpen.update((o) => !o);
  if (what === "mode") return setMode(mode() === "ide" ? "agent" : "ide");
  if (what.startsWith("pane-")) return focusToward(({ left: "left", right: "right", up: "top", down: "bottom" } as const)[what.slice(5) as "left"] ?? "left");
  if (what === "commit" || what === "push") return changesKey(what);
  if (what === "split") return toggleSplit();
  if (what === "next-waiting") return showNextWaiting();
  if (what === "back" || what === "forward") return goBy(what === "back" ? -1 : 1);
  if (what === "find") return openFind(untracked(current));
  if (what === "graph" || what === "performance") return open ? void open(what === "graph" ? GRAPH : PERFORMANCE) : undefined;
  run(what);
}

/**
 * Starts the chords, once: bound while no screen or shell layer is open (those keep their own keys), and the
 * leader's `f` opens Go to. Every chord has ctrl, alt or meta, or is an F-key (the host refuses any other), and
 * nsh runs the app's bindings before a focused terminal hears the key: a bound chord never reaches the agent.
 */
export function watchKeys(run: (what: string) => void, openView?: (key: string) => unknown) {
  // `close` (ctrl+w in every preset, the leader's w) closes the focused pane, a file's tab when one shows; the
  // tab keys walk the desktop's own tabs. Neither stops a session.
  desktopCommands.close = () => {
    const f = untracked(focusedPane);
    // An extension pane's unsaved items ask first (decision 0184 §5); any other pane goes at once.
    // In a pane of items (Files) the key closes the shown one; the last one takes the pane with it.
    const p = f ? untracked(deskTabs).flatMap((t) => t.panes).find((x) => x.id === f) : undefined;
    if (p?.item) return void closeExtItem(p.id, p.item);
    if (f) return void closeExtPane(f);
    const t = untracked(shownTab);
    if (t) closeTab(t);
  };
  // shortcut: a terminal names its session by name (sessions have no id yet); upgrade when `[[sessions]]` gets one.
  desktopCommands.showTerminal = (t) => openSession(t.name);
  desktopCommands.tab = (k) => {
    if (k === "n" || k === "p") return cycleTab(k === "n" ? 1 : -1);
    // Its place in the strip in front: another folder's tabs, and a page of an extension, have no number there.
    const t = untracked(() => folderTabs(shownFolder()))[Number(k) - 1];
    if (t) showTab(t.id);
  };
  // The Keys and Commands screens list them with the app's; `runOwn` runs them (the app's runner does not know them).
  runOwn = (what) => what !== "goto" && (LEADER.some(([, w]) => w === what) || NO_LEADER.includes(what)) && (runChord(what, run, openView), true);
  // What is shown and focused, as it changes: the history Back and Forward walk (a step there is the place at `at`: not added).
  effect(() => {
    const tab = shownTab();
    if (!tab) return;
    const f = focusedPane();
    const pane = untracked(deskTabs).find((t) => t.id === tab)?.panes.some((p) => p.id === f) ? f : null;
    hist = remember(hist, { tab, pane });
  });
  const title = (what: string) => COMMANDS.find(([c]) => c === what)?.[1] ?? what;
  for (const [k, what] of LEADER)
    if (!KEYS.some(([key]) => key === k)) KEYS.splice(KEYS.length - 1, 0, [k, what === "goto" ? "Go to a session, a file or a command" : title(what), what]);
  on("leader", (l) => {
    const what = LEADER.find(([k]) => k === l?.key)?.[1];
    if (what) runChord(what, run, openView);
  });
  loadKeys();
  // The window catches a chord whichever view or terminal has the keys (`orrery.chords`) and says which (`chord`);
  // the binding below is for a host that catches nothing (it hears the key only while the shell has the focus).
  on("chord", (c) => {
    const what = Object.entries(chords()).find(([, chord]) => chord === c?.chord)?.[0];
    if (what && !screen() && !overlays()) runChord(what, run, openView);
  });
  // `find`'s ctrl+letter is the terminal's to catch (`IN_TERMINAL`): it opens the row only while a terminal has the keys.
  effect(() => {
    const c = chords().find ?? "";
    findBytes.set(IN_TERMINAL("find", c) ? ctrlByte(c) : "");
  });
  let stop: (() => void) | null = null;
  effect(() => {
    stop?.();
    stop = null;
    // A session's terminal has the keys: its tab shown, no view given them (a file tab is a view).
    const c = current();
    const map = catchNow(chords(), keyConfig().terminal, !!c && c.kind !== "view" && !viewFocus());
    const open = !(screen() || overlays() > 0) && Object.keys(map).length > 0;
    // None while a screen or a layer of the shell is open: those keep their own keys.
    call("chords", { chords: open ? Object.values(map) : [] }).catch(() => undefined);
    windowChords.set(open ? Object.values(map) : []);
    if (!open) return;
    try {
      stop = keymap.bind(Object.fromEntries(Object.entries(map).map(([what, chord]) => [chord, () => runChord(what, run, openView)])));
    } catch (e) {
      say(`✗ A chord of [keys.bind] cannot be bound (${String(e)}): change it in Settings > Keys.`);
    }
  });
}
