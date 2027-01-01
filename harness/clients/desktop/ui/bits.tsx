// Small pieces the shell's parts share: a state's dot, a launcher's icon, a splitter, and what the rail and the
// bars read from the host (the sessions, launchers). Logic stays the app's and the store's; this draws and groups.
import { cleanup, effect, signal, Text, View } from "nsh";
import { Button, Check, IconButton, Input, Modal, closeInnermost, closeMenu, ds, keymap, menuKey, menuOpen, menuRects, openMenu, palette, type MenuAt, fs, radius } from "@getorrery/app/ui";
import { call, explain, on, post } from "app/orrery.js";
import { LOCAL, active, alive, machines, refocus, say, screen, tabs, views, type MachineInfo, type Status, type Tab } from "app/state.js";
import { StateMark } from "app/catalog/state-mark.js";
import { act, load } from "./sessions.js";
import { renaming, tooSoon, type Launcher } from "app/panels.js";
import { type Wired } from "app/wiring.js";
import { H, TOP, W, naming, overlay } from "./shell.js";
import { setAdded, type Added, type Entry, type Run } from "./menus.js";

/** A view's `run(name, args)` as the shell answers it (`app/wiring.js`), for the menus' copy and reveal. */
export type Asked = Wired["runAsked"];

/** The shell's own routes for parts `main.tsx` mounts with no props (the Needs-you queue): set by the rail (`ask`)
 *  and the top bar (`close`, which asks before it stops a working agent). */
export const shellActs: { ask?: Asked; close?: (index: number) => void } = {};

type Pressed = { pagePosition?: { x: number; y: number }; position?: { x: number; y: number } };
/** Where a menu opens: under the pressed control (`under`: its size), else at the pointer, else under the top bar. */
export function menuAt(e?: Pressed, under?: { w: number; h: number }): MenuAt {
  const pp = e?.pagePosition;
  const pos = e?.position;
  if (pp && pos && under) return { x: pp.x - pos.x, y: pp.y - pos.y, w: under.w, h: under.h };
  if (pp) return { x: pp.x, y: pp.y };
  return { x: Math.max(0, W() / 2 - 90), y: TOP };
}

/**
 * A menu (`menus.ts`'s items) drawn by the app in the board's look (the kit's `openMenu`), over the views' windows
 * (`watchMenus`); `act` gets the id chosen. At the pointer, or under the pressed control when `under` gives its size.
 */
export function popup(entries: Entry[], act: (id: string) => void, e?: Pressed, under?: { w: number; h: number }) {
  // An item an extension added runs its action here; the owner's go to `act`.
  const runs = new Map(entries.flatMap((x) => (x !== "sep" && x.run ? [[x.id, x.run] as const] : [])));
  const pick = (id: string) => {
    const r = runs.get(id);
    return r ? runAdded(r) : act(id);
  };
  // The keys go back to the shown terminal as it closes; a pick that opens a field takes them after it.
  openMenu(entries, pick, menuAt(e, under), () => refocus.update((n) => n + 1));
}

/**
 * Runs an added item (decision 0190): its action with the subject's fields, for a `menu` caller; a failure is said
 * with its fix. Its extension stopped: it says so and opens Extensions, nothing runs.
 */
export function runAdded(r: Run) {
  if (r.stopped) {
    say(`✗ ${r.extTitle} is stopped: start ${r.extTitle} in Extensions, then try again`);
    return screen.set("extensions");
  }
  call("runAction", { id: r.action, input: r.input, caller: { kind: "menu", menu: r.menu } }).then(
    () => undefined,
    (e) => say(`✗ ${explain(e)}`),
  );
}

/**
 * Keeps the items extensions add to the app's menus (`orrery.menuItems`, read from their manifests): read again
 * when the views change, and an extension whose views all stopped marked stopped. Called once, by `watchMenus`.
 */
function watchAdded() {
  let keys: string | null = null;
  const read = () => call<{ items: Added[] }>("menuItems").then((r) => setAdded(r?.items ?? []), () => undefined);
  // An install, a removal or the Loaded switch of a menu-only extension changes no view key: the host says so.
  on("extensions.changed", () => void read());
  effect(() => {
    const vs = views();
    const exts = [...new Set(vs.map((v) => v.ext))];
    setAdded(null, exts.filter((x) => vs.every((v) => v.ext !== x || v.state === "stopped")));
    const k = vs.map((v) => v.key).sort().join(" ");
    if (k === keys) return;
    keys = k;
    void read();
  });
}

/** A card's place and the radius of its corners: the views under it are cut to that shape. */
type Card = { x: number; y: number; w: number; h: number; r: number };
/** The shell's other menu-like layers that must show over the views (the comments' card), by name. */
export const flyouts = signal<Record<string, Card>>({});
/** A flyout's place (null: gone), for `watchMenus`. */
export const flyoutAt = (name: string, r: Card | null) =>
  flyouts.update((f) => {
    const { [name]: _, ...rest } = f;
    return r ? { ...rest, [name]: r } : rest;
  });

/**
 * Keeps the host told where the open menu is (`orrery.menus`): it cuts that part out of the views' windows over
 * it, so the menu shows over them and they stay on screen. A press on a view or the window losing the focus closes
 * it (`menu.close`). Called once, by the part that mounts `MenuHost`.
 */
export function watchMenus() {
  let sent = "";
  effect(() => {
    const cards: Card[] = [...menuRects().map((m) => ({ ...m, r: radius.md })), ...Object.values(flyouts())];
    const rects = cards.map((c) => ({ key: "menu", x: Math.max(0, c.x), y: Math.max(0, c.y), w: c.w, h: c.h, round: [c.r, c.r, c.r, c.r] }));
    const json = JSON.stringify(rects);
    if (json === sent) return;
    sent = json;
    post("menus", { rects });
  });
  cleanup(on("menu.close", closeMenu));
  watchAdded();
}

/** A question the menus ask before they remove or stop something: drawn by `Confirm` (the top bar mounts it). */
export interface Question {
  title: string;
  text: string;
  yes: string;
  /** `ticked`: the question's `tick`, when it has one (always off at first). */
  act: (ticked: boolean) => void;
  /** Cancel, Esc or a press outside: whoever asked hears no. */
  no?: () => void;
  /** More under the text, and a tick under it, off by default: a further step the yes also takes (Delete session's
   *  worktree). Functions: what they say can come while the question is open. */
  more?: () => string | undefined;
  tick?: () => string | undefined;
  /** An agent or an extension asks; and when it showed (both: `asking.ts`). */
  caller?: boolean;
  since?: number;
}
export const question = signal<Question | null>(null);
const ticked = signal(false);
export function Confirm() {
  const q = () => question();
  cleanup(overlay());
  const no = () => {
    const was = q()?.no;
    question.set(null);
    ticked.set(false);
    was?.();
  };
  const yes = () => {
    // A press already under way was meant for what was there before (another question, a menu's item): as the Send question.
    if (tooSoon(q()?.since)) return;
    const act = q()?.act;
    const on = !!q()?.tick?.() && ticked();
    question.set(null);
    ticked.set(false);
    act?.(on);
  };
  // The yes button is always the destructive one: Enter never presses it. It says no, also over a terminal that kept the
  // keys (`takeKeys`); one meant for that terminal, as a caller's question shows, says nothing.
  const enter = () => (tooSoon(q()?.since) ? undefined : no());
  cleanup(keymap.bind({ enter }, { when: "notEditing" }));
  cleanup(takeKeys((k) => (k === "enter" ? enter() : undefined)));
  return (
    // `fixed`: over the whole window, whichever bar mounts it.
    <View style={{ position: "fixed", left: 0, top: 0, width: W(), height: H() }}>
      <Modal title={q()?.title ?? ""} size="sm" onClose={no} footer={[<Button text="Cancel" size="sm" onPress={no} />, <Button text={q()?.yes ?? "Yes"} kind="danger" size="sm" onPress={yes} />]}>
        <Text style={{ color: palette.d2 }}>{q()?.text ?? ""}</Text>
        {q()?.more?.() ? <Text style={{ marginTop: 10, color: palette.d2 }}>{q()?.more?.() ?? ""}</Text> : null}
        {q()?.tick?.() ? <View style={{ marginTop: 10 }}><Check checked={ticked()} label={q()?.tick?.() ?? ""} onChange={(v) => ticked.set(v)} /></View> : null}
        {/* An agent's terminal is a real control: the dialog takes the keys from it. */}
        <View focusable autoFocus ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))} style={{ width: 1, height: 1, opacity: 0 }} />
      </Modal>
    </View>
  );
}

/** A terminal's bytes for the keys a menu takes (normal and application cursor modes). */
const TYPED: Record<string, string> = {
  "\x1b[A": "up", "\x1bOA": "up", "\x1b[B": "down", "\x1bOB": "down", "\x1b[C": "right", "\x1bOC": "right", "\x1b[D": "left", "\x1bOD": "left",
  "\x1b[H": "home", "\x1bOH": "home", "\x1b[1~": "home", "\x1b[F": "end", "\x1bOF": "end", "\x1b[4~": "end",
  "\r": "enter", "\n": "enter", " ": "space", "\x1b": "escape",
};

const taken: ((key: string) => void)[] = [];
/**
 * A screen, or a dialog over it, takes the keys a terminal kept (named as the keymap names them) while it is shown;
 * returns what gives them back. Bind the same keys with `keymap` too: where no terminal kept them, it hears them.
 */
export function takeKeys(f: (key: string) => void): () => void {
  taken.push(f);
  return () => {
    const i = taken.lastIndexOf(f);
    if (i >= 0) taken.splice(i, 1);
  };
}

const escs: { close: () => void; modal: boolean }[] = [];
/**
 * A layer of the shell that is not a screen (Needs you, a view's dialog, the pane's switcher, Feedback, a drag) says
 * how Esc closes it: a terminal that kept the keys hands Esc to the newest (`keptBehind`). `modal`: it takes the other
 * keys from it too. Returns what takes it back.
 */
export function escCloses(close: () => void, modal = false): () => void {
  const layer = { close, modal };
  escs.push(layer);
  return () => {
    const i = escs.lastIndexOf(layer);
    if (i >= 0) escs.splice(i, 1);
  };
}

/**
 * A dialog open over a terminal that kept the keys (nsh drops the catcher's focus outside a dialog's own scope):
 * nothing typed reaches the program behind it, and Esc closes the innermost dialog (a question inside a screen
 * first). Answers true when it took the keys.
 */
export function keptBehind(data: string): boolean {
  // A menu open: what was typed walks it (the terminal kept the keys), and none of it reaches the program.
  if (menuOpen()) return menuKey(TYPED[data] ?? (data.length === 1 && data >= " " ? data : "")), true;
  if (!screen() && !question()) {
    const top = escs[escs.length - 1];
    return data === "\x1b" && top ? (top.close(), true) : !!top?.modal;
  }
  // The keys the keymap never hears while the terminal keeps them (the arrows, Enter, Tab) go to the screen or
  // dialog that took them (`takeKeys`), the newest first.
  const key = TYPED[data] ?? (data === "\t" ? "tab" : data === "\x1b[Z" ? "shift+tab" : "");
  if (key && key !== "escape" && taken.length) return taken[taken.length - 1](key), true;
  if (data === "" && !closeInnermost()) screen.set(null);
  return true;
}

/** Copy through the shell's own route; a refusal is said with its fix. */
function asked(ask: Asked | undefined, name: string, path: string, done: string) {
  const tell = (r: Parameters<Parameters<Asked>[3]>[0]) => say(r.ok ? done : `✗ ${explain(r)}`);
  // The rail hands the route over when it is first shown.
  if (!ask) return say("✗ It did not run: show the sidebar once (the bar's Sidebar button), then try again");
  const now = ask("", name, [path], tell);
  if (now) tell(now);
}
export const copyPath = (ask: Asked | undefined, path: string) => asked(ask, "clipboard", path, `✓ Copied ${path}`);

export const launchers = signal<Launcher[]>([]);
let launchersAsked = false;
export function loadLaunchers() {
  if (launchersAsked) return;
  launchersAsked = true;
  call<Launcher[]>("launchers").then((l) => launchers.set(l ?? []), () => (launchersAsked = false));
}

/** Why the folders and sessions could not be read; null once read. */
export const sessionsFailed = signal<string | null>(null);
let sessionsAsked = false;
/** Reads the folders and sessions once (the rail, the status bar and Go to share them); a failure is said with its fix. */
export function loadSessions() {
  if (sessionsAsked) return;
  sessionsAsked = true;
  load().then(
    () => sessionsFailed.set(null),
    (e) => {
      sessionsAsked = false;
      const why = `The sessions could not be read: ${explain(e)}. Reopen the window to try again.`;
      sessionsFailed.set(why);
      say(`✗ ${why}`);
    },
  );
}
/** A session's terminal: the tab whose name is the session's. */
export const tabOf = (name: string) => tabs().find((t) => t.kind !== "view" && t.name === name);
/** Shows a session, starting its terminal when it is not running (`act.open`, set by the part that starts them). */
export function openSession(name: string) {
  if (act.open) return act.open(name);
  const i = tabs().findIndex((t) => t.kind !== "view" && t.name === name);
  if (i >= 0) active.set(i);
  else say(`✗ ${name} is not running, and this window cannot start it: reopen the window, then open it again.`);
}

/** The sessions being deleted, by name, each with what is going on: from the yes until it is over. `lifecycle.ts` sets it. */
export const deleting = signal<Record<string, string>>({});

/** A state's mark: the window's one (`StateMark`), one size; `size` is no longer read (UX C7) and goes with its last caller. */
export const Dot = (p: { status: Status; size?: number }) => <StateMark state={() => p.status} />;

/** `machine` as the host knows it while the window has no connection to it; undefined: it has one, or it is this computer. Reactive. */
export const machineAway = (machine: string | undefined): MachineInfo | undefined =>
  // An SSH row the relay took over shares its machine's name.
  machine && machine !== LOCAL ? machines().find((m) => m.name === machine && !m.unused && m.state !== "connected") : undefined;

/**
 * What a session's mark shows (UX A7), reactive: its live terminal's own state, `done` included; `exited` while its
 * ended terminal is still listed (it crashed or was quit); else `stopped`. `stateOf` (lifecycle.ts) keeps done as
 * running and exited as stopped, for Start, Stop and a folder's strongest state: marks read this instead.
 * `away`: it ran when its machine was last reached. What it asked or finished by then stands.
 */
export function markOf(session: string): Status | "stopped" | "away" {
  const own = tabs().filter((t) => t.kind !== "view" && t.name === session);
  const live = own.find((t) => alive(t.status()));
  if (live) {
    const s = live.status();
    return s !== "needs-you" && s !== "done" && machineAway(live.machine) ? "away" : s;
  }
  return own.some((t) => t.status() === "exited") ? "exited" : "stopped";
}

/** A launcher's icon chip: its glyph in its brand's colour on a tint of it; a plain chip when it has none. */
export function LauncherIcon(p: { icon?: { glyph: string; color?: string }; size?: number }) {
  const s = p.size ?? 14;
  const c = () => p.icon?.color ?? palette.d;
  return (
    <View style={{ width: s, height: s, borderRadius: radius.xs, borderWidth: 1, borderColor: c() + "5c", backgroundColor: c() + "29", alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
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
  const over = signal(false);
  // The band keeps its width; the press area takes `REACH` more on each side (UX C9: a 4-point band was hard to hit).
  // shortcut: where a view's native window lies beside the band, that side's extra is under the window and gets no press.
  const box = () => {
    const s = p.style();
    return p.axis === "x" ? { ...s, left: (s.left ?? 0) - REACH, width: (s.width ?? 0) + 2 * REACH } : { ...s, top: (s.top ?? 0) - REACH, height: (s.height ?? 0) + 2 * REACH };
  };
  return (
    <View
      onMouseEnter={() => over.set(true)}
      onMouseLeave={() => over.set(false)}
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
      style={{ position: "absolute", cursor: p.axis === "x" ? "col-resize" : "row-resize", ...box() }}
    >
      <View
        style={{
          position: "absolute",
          ...(p.axis === "x" ? { left: REACH, top: 0, bottom: 0, width: p.style().width } : { top: REACH, left: 0, right: 0, height: p.style().height }),
          backgroundColor: drag() ? palette.pri + "88" : over() ? palette.pri + "55" : "transparent",
        }}
      />
    </View>
  );
}
/** How far a splitter's press area reaches past its band, each side: a 4-point band takes presses over 12. */
const REACH = 4;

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
  naming.fields++;
  cleanup(() => void naming.fields--);
  cleanup(keymap.bind({ escape: p.done }, { when: "always" }));
  return (
    <Input
      value={draft()}
      autoFocus
      // Again once a menu that opened it has closed and given the focus back (a terminal would keep the keys).
      ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
      onChange={({ value }: any) => draft.set(value)}
      onSubmit={() => void p.save(draft()).then((why) => why === null && p.done())}
      accessibilityLabel={p.label}
      style={{ height: 20, fontSize: fs.badge, paddingHorizontal: 4, color: palette.ink, backgroundColor: palette.bar, borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.xs, ...p.style }}
    />
  );
}

/**
 * The board's small icon button (`.o-btn--icon.o-btn--sm`): 22 points with a 14-point icon, outlined, or without the
 * outline (`ghost`). `label` names it for a screen reader and a test; `tip` is its tooltip. No `onPress`: it is off.
 */
export function SmallIcon(p: { icon: string; label: string; tip: string; ghost?: boolean; onPress?: () => void }) {
  return (
    // The press on both: a click lands on the inner button (the innermost takes it), a screen reader's on this view.
    <View accessibilityLabel={p.label} onPress={p.onPress} style={{ width: 22, height: 22, flexShrink: 0, borderRadius: radius.sm, borderWidth: 1, borderColor: p.ghost ? "transparent" : ds.hair, opacity: p.onPress ? 1 : 0.4 }}>
      <IconButton icon={p.icon} size="sm" title={p.tip} tone="d2" onPress={p.onPress} />
    </View>
  );
}
