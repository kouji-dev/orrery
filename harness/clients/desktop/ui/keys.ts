// The desktop's direct chords (`[keys] preset` and `[keys.bind]` of config-ade.toml), beside the leader: the presets
// as data and how a chord is chosen, with no import, so `keys.test.ts` runs it under node. `keybind.ts` binds them.
// The terminal ADE has the leader alone; the host checks a bind before it writes it.

export type Preset = "orrery" | "vscode" | "intellij";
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
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n): [string, string] => [`tab-${n}`, `Tab ${n}`]),
  ["pane-left", "Focus the pane on the left"],
  ["pane-right", "Focus the pane on the right"],
  ["pane-up", "Focus the pane above"],
  ["pane-down", "Focus the pane below"],
  ["sidebar", "Sidebar: full or icons only"],
  ["mode", "Switch Agent mode and IDE mode"],
  ["commit", "Commit the staged changes (Changes)"],
  ["push", "Push the branch (Changes)"],
  ["graph", "Git graph"],
  ["performance", "Performance: the processes"],
  ["split", "Split the pane, or unsplit it"],
  ["find", "Find in terminal"],
  ["next-waiting", "Next session that needs you"],
  ["back", "Back to what was shown before"],
  ["forward", "Forward again"],
  ["quit", "Quit"],
];

// A group's panes, in every preset: ctrl+alt and an arrow.
const PANES: Record<string, string> = { "pane-left": "ctrl+alt+left", "pane-right": "ctrl+alt+right", "pane-up": "ctrl+alt+up", "pane-down": "ctrl+alt+down" };
// The top bar's open folders (decision 0179), in every preset: ctrl+alt and the page keys (the arrows are the panes').
const FOLDERS: Record<string, string> = { "next-folder": "ctrl+alt+pagedown", "previous-folder": "ctrl+alt+pageup" };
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
/** `[keys] terminal` unset: close's chord (ctrl+w) goes to the program, so a shell or an agent CLI keeps delete-word.
 *  A list written in the file, `[]` included, replaces it. */
export const TERMINAL_DEFAULT = ["close"];
/** The byte a terminal sends for `ctrl+<letter>`. */
export const ctrlByte = (chord: string) => String.fromCharCode(chord.charCodeAt(chord.length - 1) - 96);
export const PRESETS: Record<Preset, Record<string, string>> = { orrery: ORRERY, vscode: VSCODE, intellij: INTELLIJ };
export const PRESET_LABEL: Record<Preset, string> = { orrery: "Orrery (the leader, Ctrl+B)", vscode: "VS Code", intellij: "IntelliJ" };

/**
 * Each command's chord: your bind, else the preset's. A bind takes its chord from the command the preset gave it
 * to, and `""` takes the preset's away; a chord that is the leader is left to the leader.
 */
export function resolve(preset: Preset, bind: Record<string, string>, leader: string): Record<string, string> {
  // The host's one spelling: ctrl, alt, shift, meta, then the key.
  const ALIAS: Record<string, string> = { control: "ctrl", option: "alt", cmd: "meta", super: "meta", win: "meta" };
  const ORDER = ["ctrl", "alt", "shift", "meta"];
  const norm = (c: string) => {
    const parts = c.toLowerCase().split("+").map((p) => p.trim()).filter(Boolean).map((p) => ALIAS[p] ?? p);
    return [...ORDER.filter((m) => parts.includes(m)), ...parts.filter((p) => !ORDER.includes(p))].join("+");
  };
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


/** Throws when the presets or the choice of a chord go wrong (`keys.test.ts`). */
export function selfCheck() {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`);
  };
  for (const p of Object.keys(PRESETS) as Preset[]) {
    const used = Object.values(PRESETS[p]);
    eq(used.length, new Set(used).size, `${p}: one chord per command`);
    for (const c of Object.keys(PRESETS[p])) if (!COMMANDS.some(([id]) => id === c)) throw new Error(`${p}: ${c} is not a command`);
  }
  const HISTORY = { back: "alt+shift+left", forward: "alt+shift+right" };
  eq(resolve("orrery", {}, "ctrl+space"), { sidebar: "ctrl+b", close: "ctrl+w", ...PANES, ...FOLDERS, ...HISTORY }, "orrery is the leader, ctrl+b, ctrl+w, the panes' arrows, back and forward");
  eq(resolve("orrery", { sidebar: "" }, "ctrl+space"), { close: "ctrl+w", ...PANES, ...FOLDERS, ...HISTORY }, "ctrl+b unbound");
  for (const p of Object.keys(PRESETS) as Preset[]) {
    const c = resolve(p, {}, "ctrl+space");
    eq(c.close, "ctrl+w", `${p}: ctrl+w closes`);
    eq([catchNow(c, TERMINAL_DEFAULT, true).close, catchNow(c, TERMINAL_DEFAULT, false).close, catchNow(c, [], true).close], [undefined, "ctrl+w", "ctrl+w"], `${p}: ctrl+w the terminal's by default, caught elsewhere or with terminal = []`);
  }
  for (const p of Object.keys(PRESETS) as Preset[]) eq([resolve(p, {}, "ctrl+space").back, resolve(p, {}, "ctrl+space").forward], ["alt+shift+left", "alt+shift+right"], `${p}: back and forward`);
  eq(["vscode", "intellij", "orrery"].map((p) => resolve(p as Preset, {}, "ctrl+space")["next-waiting"] ?? ""), ["alt+n", "alt+n", ""], "next-waiting: alt+n, the leader's b in orrery");
  eq(resolve("intellij", {}, "ctrl+space")["pane-left"], "ctrl+alt+left", "every preset moves between panes");
  eq(resolve("vscode", {}, "ctrl+space").goto, "ctrl+p", "vscode's goto");
  eq(resolve("intellij", {}, "ctrl+space").commands, "ctrl+shift+a", "intellij's commands");
  eq(resolve("intellij", {}, "ctrl+space")["tab-1"], undefined, "intellij has no tab-1 (alt+1 is the sidebar)");
  const mine = resolve("vscode", { commands: "Ctrl+P", sidebar: "" }, "ctrl+space");
  eq([mine.commands, mine.goto, mine.sidebar], ["ctrl+p", undefined, undefined], "a bind takes its chord; empty takes the preset's away");
  eq(resolve("vscode", {}, "ctrl+b").sidebar, undefined, "the leader keeps its chord");
  const ev = (key: string, code: string, m: Partial<Record<"control" | "alt" | "shift" | "platform", boolean>>) =>
    chordFromEvent({ key, code, modifiers: { control: false, alt: false, shift: false, platform: false, ...m } });
  eq(ev("P", "KeyP", { control: true, shift: true }), "ctrl+shift+p", "a letter");
  eq(ev("F2", "F2", {}), "f2", "an F-key");
  eq(ev("!", "Digit1", { alt: true, shift: true }), "alt+shift+1", "a digit by its place");
  eq(ev("PageDown", "PageDown", { control: true }), "ctrl+pagedown", "a named key");
  eq(ev("Control", "ControlLeft", { control: true }), null, "a modifier alone waits");
  const git = (p: Preset) => ["commit", "push", "graph", "performance", "split"].map((c) => resolve(p, {}, "ctrl+space")[c] ?? "");
  eq(git("vscode"), ["ctrl+enter", "ctrl+shift+k", "ctrl+shift+g", "ctrl+shift+u", "ctrl+\\"], "vscode: the old ADE's git, Performance and split chords");
  eq(git("intellij"), ["ctrl+k", "ctrl+shift+k", "alt+9", "ctrl+shift+u", "ctrl+\\"], "intellij: its commit and graph");
  eq(git("orrery"), ["", "", "", "", ""], "orrery: leader keys only");
  eq(["vscode", "intellij", "orrery"].map((p) => resolve(p as Preset, {}, "ctrl+space").find ?? ""), ["ctrl+f", "ctrl+f", ""], "find: ctrl+f in a terminal, the leader's / in orrery");
  eq([IN_TERMINAL("find", "ctrl+f"), IN_TERMINAL("find", "ctrl+shift+f"), IN_TERMINAL("goto", "ctrl+p")], [true, false, false], "only find's ctrl+letter is the terminal's");
  eq(ctrlByte("ctrl+f"), "\x06", "ctrl+f is ACK");
  const vs = resolve("vscode", {}, "ctrl+space");
  const inTerm = catchNow(vs, ["back"], true);
  eq([inTerm.back, inTerm.forward, inTerm.goto, inTerm.find], [undefined, "alt+shift+right", "ctrl+p", undefined], "in a terminal: back left to it, the rest caught");
  eq([catchNow(vs, ["back"], false).back, catchNow(vs, [], true).back], ["alt+shift+left", "alt+shift+left"], "elsewhere, or none listed: back caught");
  for (const [k, what] of LEADER) if (!COMMANDS.some(([id]) => id === what)) throw new Error(`leader ${k}: ${what} is not a command`);
  eq(new Set(LEADER.map(([k]) => k)).size, LEADER.length, "one command per leader key");
  // The app's own leader keys (app/panels KEYS, wiring leaderKey) are never taken.
  for (const [k] of LEADER) if (["t", "n", "p", "w", "e", "m", "l", "g", "]", "[", ":", "?", "q"].includes(k) || /\d/.test(k)) throw new Error(`leader ${k} is the app's`);
}
