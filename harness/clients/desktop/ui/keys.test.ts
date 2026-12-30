// The presets and the choice of a chord under node, no dependency: `node --test harness/clients/desktop/ui/keys.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { COMMANDS, FOLDERS, IN_TERMINAL, PANES, LEADER, PRESETS, TERMINAL_DEFAULT, catchNow, chordFromEvent, ctrlByte, resolve, type Preset } from "./keys.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`);
};
const ALL = Object.keys(PRESETS) as Preset[];

test("Keys: every preset has one chord per command, each a known command", () => {
  for (const p of ALL) {
    const used = Object.values(PRESETS[p]);
    eq(used.length, new Set(used).size, `${p}: one chord per command`);
    for (const c of Object.keys(PRESETS[p])) if (!COMMANDS.some(([id]) => id === c)) throw new Error(`${p}: ${c} is not a command`);
  }
});

test("Keys: the orrery preset, and a bind taking a chord away", () => {
  const HISTORY = { back: "alt+shift+left", forward: "alt+shift+right" };
  eq(resolve("orrery", {}, "ctrl+space"), { sidebar: "ctrl+b", close: "ctrl+w", ...PANES, ...FOLDERS, ...HISTORY }, "orrery is the leader, ctrl+b, ctrl+w, the panes' arrows, back and forward");
  eq(resolve("orrery", { sidebar: "" }, "ctrl+space"), { close: "ctrl+w", ...PANES, ...FOLDERS, ...HISTORY }, "ctrl+b unbound");
});

test("Keys: ctrl+w closes in every preset; the terminal's by default", () => {
  for (const p of ALL) {
    const c = resolve(p, {}, "ctrl+space");
    eq(c.close, "ctrl+w", `${p}: ctrl+w closes`);
    eq([catchNow(c, TERMINAL_DEFAULT, true).close, catchNow(c, TERMINAL_DEFAULT, false).close, catchNow(c, [], true).close], [undefined, "ctrl+w", "ctrl+w"], `${p}: ctrl+w the terminal's by default, caught elsewhere or with terminal = []`);
  }
  // ctrl+b (orrery, vscode) is the terminal's by default too: Claude Code's background key, tmux's prefix.
  for (const p of ["orrery", "vscode"] as Preset[]) {
    const c = resolve(p, {}, "ctrl+space");
    eq([catchNow(c, TERMINAL_DEFAULT, true).sidebar, catchNow(c, TERMINAL_DEFAULT, false).sidebar], [undefined, "ctrl+b"], `${p}: ctrl+b the terminal's by default, caught elsewhere`);
  }
  for (const p of ALL) eq([resolve(p, {}, "ctrl+space").back, resolve(p, {}, "ctrl+space").forward], ["alt+shift+left", "alt+shift+right"], `${p}: back and forward`);
});

test("Keys: each preset's own chords; binds over them; the leader keeps its chord", () => {
  eq(["vscode", "intellij", "orrery"].map((p) => resolve(p as Preset, {}, "ctrl+space")["next-waiting"] ?? ""), ["alt+n", "alt+n", ""], "next-waiting: alt+n, the leader's b in orrery");
  eq(resolve("intellij", {}, "ctrl+space")["pane-left"], "ctrl+alt+left", "every preset moves between panes");
  eq(resolve("vscode", {}, "ctrl+space").goto, "ctrl+p", "vscode's goto");
  eq(resolve("intellij", {}, "ctrl+space").commands, "ctrl+shift+a", "intellij's commands");
  eq(resolve("intellij", {}, "ctrl+space")["tab-1"], undefined, "intellij has no tab-1 (alt+1 is the sidebar)");
  const mine = resolve("vscode", { commands: "Ctrl+P", sidebar: "" }, "ctrl+space");
  eq([mine.commands, mine.goto, mine.sidebar], ["ctrl+p", undefined, undefined], "a bind takes its chord; empty takes the preset's away");
  eq(resolve("vscode", {}, "ctrl+b").sidebar, undefined, "the leader keeps its chord");
});

test("Keys: the mac preset is VS Code's with ⌘, keeping ctrl+w and the window's ctrl+alt and alt chords", () => {
  const mac = resolve("mac", {}, "ctrl+space");
  eq([mac.goto, mac.commands, mac.settings, mac.sidebar, mac.find, mac.split, mac.commit], ["meta+p", "shift+meta+p", "meta+,", "meta+b", "meta+f", "meta+\\", "meta+enter"], "⌘ where VS Code has ctrl, spelled ctrl, alt, shift, meta");
  eq([mac["tab-1"], mac["tab-9"]], ["meta+1", "meta+9"], "⌘1-⌘9 for the tabs");
  eq([mac.close, mac["pane-left"], mac["next-folder"], mac.mode, mac.back], ["ctrl+w", "ctrl+alt+left", "ctrl+alt+pagedown", "alt+d", "alt+shift+left"], "kept as VS Code's: the window catches them");
  eq(resolve("mac", { goto: "cmd+k" }, "ctrl+space").goto, "meta+k", "a bind's cmd is meta");
  eq(Object.keys(mac).sort(), Object.keys(resolve("vscode", {}, "ctrl+space")).sort(), "the same commands as vscode");
});

test("Keys: chords from key events", () => {
  const ev = (key: string, code: string, m: Partial<Record<"control" | "alt" | "shift" | "platform", boolean>>) =>
    chordFromEvent({ key, code, modifiers: { control: false, alt: false, shift: false, platform: false, ...m } });
  eq(ev("P", "KeyP", { control: true, shift: true }), "ctrl+shift+p", "a letter");
  eq(ev("F2", "F2", {}), "f2", "an F-key");
  eq(ev("!", "Digit1", { alt: true, shift: true }), "alt+shift+1", "a digit by its place");
  eq(ev("PageDown", "PageDown", { control: true }), "ctrl+pagedown", "a named key");
  eq(ev("Control", "ControlLeft", { control: true }), null, "a modifier alone waits");
});

test("Keys: git, Performance, split and find chords per preset", () => {
  const git = (p: Preset) => ["commit", "push", "graph", "performance", "split"].map((c) => resolve(p, {}, "ctrl+space")[c] ?? "");
  eq(git("vscode"), ["ctrl+enter", "ctrl+shift+k", "ctrl+shift+g", "ctrl+shift+u", "ctrl+\\"], "vscode: the old ADE's git, Performance and split chords");
  eq(git("intellij"), ["ctrl+k", "ctrl+shift+k", "alt+9", "ctrl+shift+u", "ctrl+\\"], "intellij: its commit and graph");
  eq(git("orrery"), ["", "", "", "", ""], "orrery: leader keys only");
  eq(["vscode", "intellij", "orrery"].map((p) => resolve(p as Preset, {}, "ctrl+space").find ?? ""), ["ctrl+f", "ctrl+f", ""], "find: ctrl+f in a terminal, the leader's / in orrery");
  eq([IN_TERMINAL("find", "ctrl+f"), IN_TERMINAL("find", "ctrl+shift+f"), IN_TERMINAL("goto", "ctrl+p")], [true, false, false], "only find's ctrl+letter is the terminal's");
  eq(ctrlByte("ctrl+f"), "\x06", "ctrl+f is ACK");
});

test("Keys: in a terminal, what is left to it and what is caught", () => {
  const vs = resolve("vscode", {}, "ctrl+space");
  const inTerm = catchNow(vs, ["back"], true);
  eq([inTerm.back, inTerm.forward, inTerm.goto, inTerm.find], [undefined, "alt+shift+right", "ctrl+p", undefined], "in a terminal: back left to it, the rest caught");
  eq([catchNow(vs, ["back"], false).back, catchNow(vs, [], true).back], ["alt+shift+left", "alt+shift+left"], "elsewhere, or none listed: back caught");
});

test("Keys: the leader's keys are commands, one each, never the app's", () => {
  for (const [k, what] of LEADER) if (!COMMANDS.some(([id]) => id === what)) throw new Error(`leader ${k}: ${what} is not a command`);
  eq(new Set(LEADER.map(([k]) => k)).size, LEADER.length, "one command per leader key");
  // The app's own leader keys (app/panels KEYS, wiring leaderKey) are never taken.
  for (const [k] of LEADER) if (["t", "n", "p", "w", "e", "m", "l", "g", "]", "[", ":", "?", "q"].includes(k) || /\d/.test(k)) throw new Error(`leader ${k} is the app's`);
});

test("Keys: pin-folder has no chord in any preset and takes one from [keys.bind]", () => {
  eq(COMMANDS.find(([c]) => c === "pin-folder")?.[1], "Pin or unpin the folder in front", "a command, by its words");
  for (const p of ALL) {
    eq("pin-folder" in PRESETS[p], false, `${p}: no chord of its own`);
    eq(resolve(p, {}, "ctrl+space")["pin-folder"], undefined, `${p}: unbound`);
    eq(resolve(p, { "pin-folder": "Ctrl+Alt+Home" }, "ctrl+space")["pin-folder"], "ctrl+alt+home", `${p}: bound in [keys.bind]`);
  }
  // A bind that takes a preset's chord takes it from that command.
  const mine = resolve("vscode", { "pin-folder": "ctrl+b" }, "ctrl+space");
  eq([mine["pin-folder"], mine.sidebar], ["ctrl+b", undefined], "its bind takes the chord from the preset's command");
  // The window catches it wherever the keys are, a terminal too (it is not in `[keys] terminal`'s default).
  eq(catchNow(resolve("orrery", { "pin-folder": "ctrl+alt+home" }, "ctrl+space"), TERMINAL_DEFAULT, true)["pin-folder"], "ctrl+alt+home", "caught while a terminal has the keys");
});

test("Keys: commit and push say they open Changes (the view has no commit or push command to run)", () => {
  const label = (id: string) => COMMANDS.find(([c]) => c === id)?.[1] ?? "";
  eq(label("commit"), "Open Changes, to commit", "commit's label");
  eq(label("push"), "Open Changes, to push", "push's label");
});
