// The desktop's direct chords (`[keys] preset` and `[keys.bind]` of config-ade.toml), beside the leader: the presets
// as data and how a chord is chosen, with no import, so `keys.test.ts` runs it under node. `keybind.ts` binds them.
// The host checks a bind before it writes it.

export type Preset = "orrery" | "vscode" | "intellij" | "mac";
/** What a chord runs, in Settings' order (`[keys.bind]`'s keys; the host's `KEY_COMMANDS`). */
export const COMMANDS: [string, string][] = [
  ["new-agent", "New session"],
  ["close", "Close the focused pane, or the shown tab"],
  ["goto", "Go to a session, a file or a command"],
  ["commands", "Commands"],
  ["keys", "Keys"],
  ["settings", "Settings"],
  ["extensions", "Add-ons"],
  ["machines", "Machines"],
  ["next-tab", "Next tab"],
  ["previous-tab", "Previous tab"],
  ["next-folder", "Next folder"],
  ["previous-folder", "Previous folder"],
  // No chord in any preset: a ctrl+alt one would be taken from every terminal. Run from Commands, or bound in `[keys.bind]`.
  ["pin-folder", "Pin or unpin the folder in front"],
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n): [string, string] => [`tab-${n}`, `Tab ${n}`]),
  ["pane-left", "Focus the pane on the left"],
  ["pane-right", "Focus the pane on the right"],
  ["pane-up", "Focus the pane above"],
  ["pane-down", "Focus the pane below"],
  ["sidebar", "Sidebar: full or icons only"],
  ["mode", "Switch Agent mode and IDE mode"],
  // Both open the Changes dialog, where the commit and the push are done: the label says what a press does.
  ["commit", "Open Changes, to commit"],
  ["push", "Open Changes, to push"],
  ["graph", "Git graph"],
  ["performance", "Performance: the processes"],
  ["split", "Split the pane, or unsplit it"],
  ["find", "Find in terminal"],
  ["next-waiting", "Next session that needs you"],
  ["back", "Back to what was shown before"],
  ["forward", "Forward again"],
  ["quit", "Quit"],
];

// The host's one spelling of a chord: ctrl, alt, shift, meta, then the key.
const ALIAS: Record<string, string> = { control: "ctrl", option: "alt", cmd: "meta", super: "meta", win: "meta" };
const ORDER = ["ctrl", "alt", "shift", "meta"];
const norm = (c: string) => {
  const parts = c.toLowerCase().split("+").map((p) => p.trim()).filter(Boolean).map((p) => ALIAS[p] ?? p);
  return [...ORDER.filter((m) => parts.includes(m)), ...parts.filter((p) => !ORDER.includes(p))].join("+");
};

// A group's panes, in every preset: ctrl+alt and an arrow.
export const PANES: Record<string, string> = { "pane-left": "ctrl+alt+left", "pane-right": "ctrl+alt+right", "pane-up": "ctrl+alt+up", "pane-down": "ctrl+alt+down" };
// The top bar's open folders (decision 0179), in every preset: ctrl+alt and the page keys (the arrows are the panes').
export const FOLDERS: Record<string, string> = { "next-folder": "ctrl+alt+pagedown", "previous-folder": "ctrl+alt+pageup" };
// VS Code: the old ADE's registry is its VS Code table (orrery-ade src/app/commands/command-registry.service.ts:
// goto.file, palette.open, tab.close, agent.spawn, ws.sidebar, ws.splitRight, view.face, settings.open,
// extensions.open). Tabs: VS Code's own defaults (ctrl+pageup/down, alt+1-9).
// Quit has none: ctrl+q is the window's. Close is ctrl+w in every preset; a terminal keeps it (`TERMINAL_DEFAULT`).
const VSCODE: Record<string, string> = {
  goto: "ctrl+p",
  commands: "ctrl+shift+p",
  close: "ctrl+w",
  "new-agent": "ctrl+shift+n",
  sidebar: "ctrl+b",
  mode: "alt+d",
  settings: "ctrl+,",
  extensions: "ctrl+shift+x",
  "next-tab": "ctrl+pagedown",
  "previous-tab": "ctrl+pageup",
  ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [`tab-${n}`, `alt+${n}`])),
  ...PANES,
  ...FOLDERS,
  // The old ADE's: git.commit, git.push, git.graph's second chord (ctrl+g is an agent CLI's), tools.perf, ws.splitRight.
  commit: "ctrl+enter",
  push: "ctrl+shift+k",
  graph: "ctrl+shift+g",
  performance: "ctrl+shift+u",
  split: "ctrl+\\",
  // Only while a terminal has the keys (`IN_TERMINAL`): a file's ctrl+f is its own find.
  find: "ctrl+f",
  // The old ADE's queue.peek (alt+n is free in every preset) and nav back / forward (every preset, `ORRERY` too).
  // Not VS Code's alt+left / alt+right: the window takes a bound chord from every terminal, and those move by a word there.
  "next-waiting": "alt+n",
  back: "alt+shift+left",
  forward: "alt+shift+right",
};
// IntelliJ: VS Code's table with the old ADE's IntelliJ changes (orrery-ade src/app/commands/keymap-presets.ts,
// `INTELLIJ`: palette.open, ws.sidebar). No tab-N: alt+1 is the sidebar. Close is ctrl+w, not IntelliJ's ctrl+f4:
// one chord per command, and ctrl+w in every preset.
const INTELLIJ: Record<string, string> = {
  ...Object.fromEntries(Object.entries(VSCODE).filter(([c]) => !c.startsWith("tab-"))),
  commands: "ctrl+shift+a",
  sidebar: "alt+1",
  commit: "ctrl+k",
  graph: "alt+9",
};
// Mac: VS Code's table as on macOS, ⌘ where it has ctrl, ⌘1-⌘9 for the tabs. Kept: close's ctrl+w (⌘W may be the
// window menu's), the panes' and folders' ⌃⌥ and the alt chords: the window catches those whatever has the keys.
// A ⌘ chord only reaches the shell's keymap: the window's key monitor leaves Command to the menu (app/src/window.rs).
const MAC: Record<string, string> = Object.fromEntries(
  Object.entries(VSCODE).map(([c, k]) => [c, c === "close" || c in PANES || c in FOLDERS ? k : c.startsWith("tab-") ? `meta+${c.slice(4)}` : norm(k.replace(/^ctrl\+/, "meta+"))]),
);
// Orrery: the leader, and the board's ctrl+b for the rail (VS Code's too). Commit, push, the graph, Performance and
// split are leader keys there (`LEADER`): a direct chord would be taken from the agent's CLI. Close's ctrl+w is not:
// a terminal keeps it unless `[keys] terminal` says otherwise.
const ORRERY: Record<string, string> = { sidebar: "ctrl+b", close: VSCODE.close, ...PANES, ...FOLDERS, back: VSCODE.back, forward: VSCODE.forward };
/** The leader's keys the desktop adds to the app's (`KEYS` in app/panels): the leader, then the key. */
export const LEADER: [string, string][] = [
  ["f", "goto"],
  ["c", "commit"],
  ["u", "push"],
  ["h", "graph"],
  ["r", "performance"],
  ["s", "split"],
  ["/", "find"],
  // The old ADE's N is taken (the leader's n is the next tab): b, for "next blocked".
  ["b", "next-waiting"],
];
/** A chord a terminal sends as one control byte (`ctrl+f`): the terminal catches it for `find`, so it opens the find row
 *  only while a terminal has the keys; the window catches every other chord wherever the keys are. */
export const IN_TERMINAL = (what: string, chord: string) => what === "find" && /^ctrl\+[a-z]$/.test(chord);
/**
 * The chords the window catches now (`what` -> chord): `find`'s ctrl+letter never (the terminal's), and while a
 * terminal has the keys, none of `[keys] terminal`'s commands: the program gets those.
 */
export function catchNow(chords: Record<string, string>, terminal: string[], inTerminal: boolean): Record<string, string> {
  return Object.fromEntries(Object.entries(chords).filter(([what, chord]) => !IN_TERMINAL(what, chord) && !(inTerminal && terminal.includes(what))));
}
/** `[keys] terminal` unset: close's chord (ctrl+w) and the sidebar's (ctrl+b) go to the program, so a shell keeps
 *  delete-word and Claude Code its background key, tmux its prefix. A list written in the file, `[]` included, replaces it. */
export const TERMINAL_DEFAULT = ["close", "sidebar"];
/** The byte a terminal sends for `ctrl+<letter>`. */
export const ctrlByte = (chord: string) => String.fromCharCode(chord.charCodeAt(chord.length - 1) - 96);
export const PRESETS: Record<Preset, Record<string, string>> = { orrery: ORRERY, vscode: VSCODE, intellij: INTELLIJ, mac: MAC };
export const PRESET_LABEL: Record<Preset, string> = { orrery: "Orrery (the leader, Ctrl+B)", vscode: "VS Code", intellij: "IntelliJ", mac: "Mac (VS Code with ⌘)" };

/**
 * Each command's chord: your bind, else the preset's. A bind takes its chord from the command the preset gave it
 * to, and `""` takes the preset's away; a chord that is the leader is left to the leader.
 */
export function resolve(preset: Preset, bind: Record<string, string>, leader: string): Record<string, string> {
  const mine = Object.fromEntries(Object.entries(bind).map(([c, k]) => [c, norm(k)]));
  const taken = new Set(Object.values(mine).filter(Boolean));
  const out: Record<string, string> = {};
  for (const [c, k] of Object.entries(PRESETS[preset] ?? {})) if (!(c in mine) && !taken.has(k)) out[c] = k;
  for (const [c, k] of Object.entries(mine)) if (k) out[c] = k;
  for (const c of Object.keys(out)) if (out[c] === norm(leader)) delete out[c];
  return out;
}
/** `ctrl+shift+p` from a key going down (Settings' Change), or null while only modifiers are held. */
export function chordFromEvent(e: { key: string; code: string; modifiers: { control: boolean; alt: boolean; shift: boolean; platform: boolean } }): string | null {
  const named: Record<string, string> = {
    ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", PageUp: "pageup", PageDown: "pagedown",
    Enter: "enter", Escape: "escape", Tab: "tab", Backspace: "backspace", Delete: "delete", Insert: "insert",
    Home: "home", End: "end", Space: "space", Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[",
    BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
  };
  if (["Control", "Shift", "Alt", "Meta", "OS"].includes(e.key)) return null;
  const k = named[e.code] ?? named[e.key] ?? e.code.match(/^(?:Key|Digit)(.)$/)?.[1]?.toLowerCase() ?? (/^F\d+$/.test(e.key) ? e.key.toLowerCase() : e.key === " " ? "space" : e.key.toLowerCase());
  const m = e.modifiers;
  return [m.control && "ctrl", m.alt && "alt", m.shift && "shift", m.platform && "meta", k].filter(Boolean).join("+");
}
