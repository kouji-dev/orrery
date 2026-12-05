// The desktop's direct chords (`[keys] preset` and `[keys.bind]` of config-ade.toml), beside the leader: the presets
// as data and how a chord is chosen, with no import, so `keys.test.ts` runs it under node. `keybind.ts` binds them.
// The terminal ADE has the leader alone; the host checks a bind before it writes it.

export type Preset = "orrery" | "vscode" | "intellij";
/** What a chord runs, in Settings' order (`[keys.bind]`'s keys; the host's `KEY_COMMANDS`). */
export const COMMANDS: [string, string][] = [
  ["new-agent", "New agent"],
  ["close", "Close the tab"],
  ["goto", "Go to a file, agent or command"],
  ["commands", "Commands"],
  ["keys", "Keys"],
  ["settings", "Settings"],
  ["extensions", "Add-ons"],
  ["machines", "Machines"],
  ["terminal", "Terminal: show or hide"],
  ["terminal-new", "New terminal"],
  ["terminal-split", "Split the terminal right"],
  ["next-tab", "Next tab"],
  ["previous-tab", "Previous tab"],
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n): [string, string] => [`tab-${n}`, `Tab ${n}`]),
  ["sidebar", "Show or hide the sidebar"],
  ["mode", "Switch Agent mode and IDE mode"],
  ["quit", "Quit"],
];

// VS Code: the old ADE's registry is its VS Code table (orrery-ade src/app/commands/command-registry.service.ts:
// goto.file, palette.open, tab.close, agent.spawn, ws.sidebar, ws.splitRight, view.face, settings.open,
// extensions.open). Terminal, tabs: VS Code's own defaults (ctrl+`, ctrl+shift+`, ctrl+pageup/down, alt+1-9).
// Quit has none: ctrl+q is the window's.
const VSCODE: Record<string, string> = {
  goto: "ctrl+p",
  commands: "ctrl+shift+p",
  close: "ctrl+w",
  "new-agent": "ctrl+shift+n",
  sidebar: "ctrl+b",
  "terminal-split": "ctrl+\\",
  mode: "alt+d",
  settings: "ctrl+,",
  extensions: "ctrl+shift+x",
  terminal: "ctrl+`",
  "terminal-new": "ctrl+shift+`",
  "next-tab": "ctrl+pagedown",
  "previous-tab": "ctrl+pageup",
  ...Object.fromEntries([1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => [`tab-${n}`, `alt+${n}`])),
};
// IntelliJ: VS Code's table with the old ADE's IntelliJ changes (orrery-ade src/app/commands/keymap-presets.ts,
// `INTELLIJ`: palette.open, tab.close, ws.sidebar); terminal is IntelliJ's own alt+f12. No tab-N: alt+1 is the sidebar.
const INTELLIJ: Record<string, string> = {
  ...Object.fromEntries(Object.entries(VSCODE).filter(([c]) => !c.startsWith("tab-"))),
  commands: "ctrl+shift+a",
  close: "ctrl+f4",
  sidebar: "alt+1",
  terminal: "alt+f12",
};
export const PRESETS: Record<Preset, Record<string, string>> = { orrery: {}, vscode: VSCODE, intellij: INTELLIJ };
export const PRESET_LABEL: Record<Preset, string> = { orrery: "Orrery (leader only)", vscode: "VS Code", intellij: "IntelliJ" };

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
  eq(resolve("orrery", {}, "ctrl+space"), {}, "orrery is the leader only");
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
}
