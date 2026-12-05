// Small pieces the shell's parts share: a state's dot, a launcher's icon, a splitter, and what the rail and the
// bars read from the node (saved agents, projects, launchers). Logic stays the app's; this only draws and groups.
import { cleanup, signal, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, ICON_PATHS, Input, Modal, ds, keymap, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { say, statusColor, type SavedAgent, type Status, type Tab } from "app/state.js";
import { renaming, type Launcher } from "app/panels.js";
import { type Wired } from "app/wiring.js";
import { H, W, overlay } from "./shell.js";
import { type Entry } from "./menus.js";

/** A view's `run(name, args)` as the shell answers it (`app/wiring.js`), for the menus' copy and reveal. */
export type Asked = Wired["runAsked"];

/** The shell's own routes for parts `main.tsx` mounts with no props (the Needs-you queue): set by the rail (`ask`)
 *  and the top bar (`close`, which asks before it stops a working agent). */
export const shellActs: { ask?: Asked; close?: (index: number) => void } = {};

/** A kit icon as an image the system's menu takes: an SVG drawn as a template, in the menu's text colour. */
const menuIcon = (name: string) =>
  ICON_PATHS[name]
    ? "data:image/svg+xml," +
      encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="${ICON_PATHS[name]}"/></svg>`)
    : undefined;

/**
 * A right-click menu (`menus.ts`'s items) drawn by the system, so it shows over the views' windows; `act` gets the
 * id chosen. At the pointer, or under the row when the keyboard asked (Shift+F10, the Menu key).
 */
export function popup(entries: Entry[], act: (id: string) => void, e?: { pagePosition?: { x: number; y: number } }) {
  const items = entries.map((x) => (x === "sep" ? { type: "separator" as const } : { label: x.label, icon: menuIcon(x.icon), disabled: x.disabled, onSelect: () => act(x.id) }));
  void Menu.popup(items, e?.pagePosition);
}

/** A question the menus ask before they remove or stop something: drawn by `Confirm` (the top bar mounts it). */
export interface Question {
  title: string;
  text: string;
  yes: string;
  act: () => void;
}
export const question = signal<Question | null>(null);
export function Confirm() {
  const q = () => question();
  cleanup(overlay());
  const no = () => question.set(null);
  const yes = () => {
    const act = q()?.act;
    question.set(null);
    act?.();
  };
  cleanup(keymap.bind({ enter: yes }, { when: "notEditing" }));
  return (
    // `fixed`: over the whole window, whichever bar mounts it.
    <View style={{ position: "fixed", left: 0, top: 0, width: W(), height: H() }}>
      <Modal title={q()?.title ?? ""} width={440} onClose={no} footer={[<Button text="Cancel" size="sm" onPress={no} />, <Button text={q()?.yes ?? "Yes"} kind="danger" size="sm" onPress={yes} />]}>
        <Text style={{ color: palette.d2 }}>{q()?.text ?? ""}</Text>
        {/* An agent's terminal is a real control: the dialog takes the keys from it. */}
        <View focusable autoFocus ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))} style={{ width: 1, height: 1, opacity: 0 }} />
      </Modal>
    </View>
  );
}

/** Copy and reveal through the shell's own routes; a refusal is said with its fix. */
function asked(ask: Asked | undefined, name: string, path: string, done: string) {
  const tell = (r: Parameters<Parameters<Asked>[3]>[0]) => say(r.ok ? done : `✗ ${r.refused ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
  // The rail hands the route over when it is first shown.
  if (!ask) return say("✗ It did not run: show the sidebar once (the bar's Sidebar button), then try again");
  const now = ask("", name, [path], tell);
  if (now) tell(now);
}
export const copyPath = (ask: Asked | undefined, path: string) => asked(ask, "clipboard", path, `✓ Copied ${path}`);
export const reveal = (ask: Asked | undefined, path: string) => asked(ask, "reveal", path, `✓ Shown in the file manager: ${path}`);

/** `[[projects]]` of config-ade.toml. */
export interface Project {
  name: string;
  path: string;
}
export const projects = signal<Project[]>([]);
export const saved = signal<SavedAgent[]>([]);
export const launchers = signal<Launcher[]>([]);

/** Reads the saved projects and agents again (after a change the shell made, or a new tab). */
export function loadSaved() {
  call<{ projects?: Project[]; savedAgents?: SavedAgent[] }>("saved").then(
    (r) => {
      projects.set(r?.projects ?? []);
      saved.set(r?.savedAgents ?? []);
    },
    (e) => say(`✗ The saved agents could not be read: ${explain(e)}. Reopen the window to try again.`),
  );
}
let launchersAsked = false;
export function loadLaunchers() {
  if (launchersAsked) return;
  launchersAsked = true;
  call<Launcher[]>("launchers").then((l) => launchers.set(l ?? []), () => (launchersAsked = false));
}

const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
/** The project whose folder holds `cwd` (the deepest one), if any. */
export function projectOf(cwd: string, list = projects()): Project | undefined {
  const c = norm(cwd);
  let best: Project | undefined;
  for (const p of list) {
    const f = norm(p.path);
    if (f && (c === f || c.startsWith(f + "/")) && (!best || f.length > norm(best.path).length)) best = p;
  }
  return best;
}
/** The same folder, whatever its slashes and case (Windows). */
export const sameFolder = (a: string, b: string) => norm(a) === norm(b);

/** A tab's launcher icon: the launcher whose command started it. */
export function iconOf(t: Tab): { glyph: string; color?: string } | undefined {
  const l = launchers().find((x) => x.command === t.command || x.id === t.command);
  return l?.glyph ? { glyph: l.glyph, color: l.color ?? undefined } : undefined;
}

/** A state's dot, on its halo (`.o-dot`): 8 points in 14. */
export function Dot(p: { status: Status; size?: number }) {
  const c = () => statusColor(p.status) ?? palette.d;
  const s = p.size ?? 8;
  return (
    <View style={{ width: s + 6, height: s + 6, borderRadius: (s + 6) / 2, backgroundColor: c() + "33", alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
      <View style={{ width: s, height: s, borderRadius: s / 2, backgroundColor: c() }} />
    </View>
  );
}

/** A launcher's icon chip: its glyph in its brand's colour on a tint of it; a plain chip when it has none. */
export function LauncherIcon(p: { icon?: { glyph: string; color?: string }; size?: number }) {
  const s = p.size ?? 14;
  const c = () => p.icon?.color ?? palette.d;
  return (
    <View style={{ width: s, height: s, borderRadius: 4, borderWidth: 1, borderColor: c() + "5c", backgroundColor: c() + "29", alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
      <Text style={{ fontSize: Math.round(s * 0.62), lineHeight: s - 2, color: c() }}>{p.icon?.glyph ?? "·"}</Text>
    </View>
  );
}

/**
 * A splitter's band, absolutely placed: dragged along `axis`, it gives `move` the size it started at plus the
 * pointer's way since; `end` once let go. Its band is the shell's own points, so a view's window never covers it.
 */
export function Splitter(p: { axis: "x" | "y"; style: () => any; start: () => number; move: (size: number) => void; end?: () => void; invert?: boolean }) {
  let from = 0;
  let at = 0;
  // nsh gives a move its event only (the gesture's dx and dy go to the should-set calls): the distance is read
  // off the pointer's place, as the kit's Splitter does.
  const place = (e: any) => Number((p.axis === "x" ? (e?.pageX ?? e?.nativeEvent?.pageX) : (e?.pageY ?? e?.nativeEvent?.pageY)) ?? 0);
  const drag = signal(false);
  return (
    <View
      onStartShouldSetResponder={() => true}
      onResponderTerminationRequest={() => false}
      onResponderGrant={(e: any) => {
        from = p.start();
        at = place(e);
        drag.set(true);
      }}
      onResponderMove={(e: any) => {
        const d = place(e) - at;
        p.move(from + (p.invert ? -d : d));
      }}
      onResponderRelease={() => {
        drag.set(false);
        p.end?.();
      }}
      onResponderTerminate={() => drag.set(false)}
      hoverStyle={{ backgroundColor: palette.pri + "55" }}
      style={{ position: "absolute", cursor: p.axis === "x" ? "col-resize" : "row-resize", backgroundColor: drag() ? palette.pri + "88" : "transparent", ...p.style() }}
    />
  );
}

/** A thin rule (`--hair`). */
export const Hair = (p: { vertical?: boolean; height?: number }) =>
  p.vertical ? <View style={{ width: 1, height: p.height ?? 16, backgroundColor: ds.hair, flexShrink: 0 }} /> : <View style={{ height: 1, backgroundColor: ds.hair, flexShrink: 0 }} />;

/** Where an agent's rename is typed: its tab when Rename started there or the rail is hidden, else its rail row. */
export const renameIn = signal<"rail" | "tab">("rail");
/** An agent's rename ended (saved or esc): the field closes, and the next one starts on the rail again. */
export function renameDone() {
  renaming.set(null);
  renameIn.set("rail");
}

/**
 * A name typed in place (a rail row, a tab, a plain terminal): enter saves, esc leaves the name as it was. `save`
 * resolves null once saved (then `done` runs), or why it was refused: the field stays open to fix it.
 */
export function NameField(p: { name: string; label: string; save: (name: string) => Promise<string | null>; done: () => void; style?: any }) {
  const draft = signal(p.name);
  cleanup(keymap.bind({ escape: p.done }, { when: "always" }));
  return (
    <Input
      value={draft()}
      autoFocus
      onChange={({ value }: any) => draft.set(value)}
      onSubmit={() => void p.save(draft()).then((why) => why === null && p.done())}
      accessibilityLabel={p.label}
      style={{ height: 20, fontSize: 12, paddingHorizontal: 4, color: palette.ink, backgroundColor: palette.bar, borderWidth: 1, borderColor: ds.hair2, borderRadius: 4, ...p.style }}
    />
  );
}
