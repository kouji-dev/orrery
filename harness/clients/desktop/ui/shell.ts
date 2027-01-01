// The desktop shell's own state and its layout, in points (decision 0163). Everything else it knows (tabs,
// views, machines, the node) is the app's (`app/state.js`, `app/wiring.js`): nothing is copied here.
import * as nsh from "nsh";
import { computed, effect, signal, untracked, windowSize, type Signal } from "nsh";
import { call, explain, on, post } from "app/orrery.js";
import { copyOnSelect, findOpen } from "app/terminal.js";
import { pressedAt } from "app/wiring.js";
import { LOCAL, active, alive, current, desktopCommands, extCommands, hiddenViews, popup, refocus, say, screen, sizes, tabs, viewFocus, views, type Tab, type ViewInfo } from "app/state.js";
import { buttonsFor, isChanges, isExt, paneKind, tabViewsFor, viewKeyOf, whereIn, type Lists, type Region } from "./arrange.js";
import { closeTab as closeAppTab, renaming } from "app/panels.js";
import { question } from "./bits.js";
import { deskTabs, extOff, focusPane, focusedPane, inPlace, itemed, openSession, onSession, openViewTab, paneToNewTab, placeOf, shownFolder, shownTab, splitPane, type DeskTab, type Pane } from "./tabs.js";
import { drawKey } from "./viewing.js";
import { paneView, paneViews } from "app/geometry.js";
import { HEAD as GIT_HEAD, parseHead } from "./spawn.js";
import { home as homeDir, loaded, sessions, type Session } from "./sessions.js";

/** Agent mode: one session, large. IDE mode (the default, `[layout] mode`): tabs, with the side and bottom panes docked. */
export const mode = signal<"agent" | "ide">("ide");
/** The left rail is full; false: the icons-only rail (under `NARROW` it is hidden whatever this says). */
export const railOpen = signal(true);
/** The view placed `pane.left` the IDE rail shows under its agents (`agents`: the first one). */
export const railTab = signal<string>("agents");
/** Kept for the screens that still set it: a session's panel is its own now (`panelOf`). */
export const sideOpen = signal(true);
/** The bottom pane is open (a pane's header button, its ✕); drawn only while a view is placed `below`. */
export const belowOpen = signal(true);
/** The Needs-you queue is open (the top bar's bell). */
export const queueOpen = signal(false);
/** The IDE rail's agents take this share of its height; the left view the rest. Not saved: it lasts the run. */
export const railSplit = signal(0.55);

/** Switches the mode: IDE docks the side and bottom panes, Agent mode puts them away until asked (the board). */
export function setMode(m: "agent" | "ide", save = true) {
  const was = untracked(mode);
  mode.set(m);
  sideOpen.set(m === "ide");
  belowOpen.set(m === "ide");
  // Written as `[layout] mode`, so the next start opens in it.
  if (save && m !== was)
    call("setting", { key: ["layout", "mode"], value: m }).catch((e) => say(`✗ The mode is shown but not saved: ${explain(e)}. Set [layout] mode in config-ade.toml by hand.`));
}
/**
 * `[layout] mode`, read at start: `agent` opens in Agent mode; unset or `ide`, IDE mode. And `[layout] motion` and
 * `[terminal] copy-on-select`.
 * `sync` (the file changed while open, `config-sync.ts`): the file's word wins both ways, unset is the default again.
 */
export const loadMode = (sync = false) =>
  call<{ layout?: { mode?: string; motion?: string }; terminal?: { copyOnSelect?: boolean } }>("about").then(
    (a) => {
      copyOnSelect.set(a?.terminal?.copyOnSelect ?? true);
      const m = a?.layout?.motion;
      if (m === "on" || m === "off") motionSetting.set(m);
      else if (sync) motionSetting.set("system");
      const want = a?.layout?.mode === "agent" ? "agent" : "ide";
      if (untracked(mode) !== want && (sync || want === "agent")) setMode(want, false);
    },
    () => undefined,
  );

/**
 * How many of the shell's own layers (a menu, a dialog, a tooltip) are over the body. A view is a child
 * window, always over what the shell draws: while this is not 0 the views are taken off screen.
 */
export const overlays = signal(0);
/** Takes the views off screen while a layer of the shell is open; call what it returns when the layer closes. */
export function overlay(): () => void {
  overlays.update((n) => n + 1);
  let open = true;
  return () => {
    if (open) overlays.update((n) => n - 1);
    open = false;
  };
}

/** How many names are being typed in the shell (`NameField`): their keys are not given to the pane in front. */
export const naming = { fields: 0 };

/** The board's fixed sizes, in points (`design/desktop/desktop.dc.html#app-density`, tokens `--desk-*`). */
export const TOP = 32;
/** The strip of the folder in front's tabs, under the top bar (decision 0179). */
export const STRIP = 28;
/** A pane's header (its session's name, directory, views) and its panel's title row. */
export const PANE_HEAD = 28;
/** The panes are cards 4 points in from the body (`.ss-main`'s padding), 4 apart, each with 1 of border. */
export const INSET = 4;
export const EDGE = 1;
/** The corners inside a pane's card (`radius.md`, less its edge). */
const CARD_IN = 8 - EDGE;
export const RAIL_HEAD = 28;
/** The one bottom strip: the status items, then the footer views (`--desk-status-h`). */
export const STATUS = 22;
/** The icons-only rail's width (`--desk-rail-compact-w`). */
export const RAIL_ICONS = 48;
/** A splitter's band: the shell's own points beside a view, so the view's window never covers the grip. */
export const GRIP = 4;
/** Under this width the rail collapses. */
export const NARROW = 900;

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Block extends Rect {
  key: string;
  /** Its corners' radii, from the top left on, clockwise, where it fills a round frame (`CARD_IN`). */
  round?: [number, number, number, number];
}
/** A view over the whole foot of a pane's card. */
const FOOT: Block["round"] = [0, 0, CARD_IN, CARD_IN];

export const W = computed(() => Math.max(640, Math.floor(windowSize().width)));
export const H = computed(() => Math.max(400, Math.floor(windowSize().height)));
export const narrow = computed(() => W() < NARROW);

// ── The rail opening and closing (`railOpen` flipped): its drawn width moves, the layout does not ──────────────
/** `[layout] motion`: `system` (unset) follows the computer's reduce-motion setting; `on` or `off` whatever it says. */
export const motionSetting = signal<"system" | "on" | "off">("system");
// `reduceMotion` is served by `nsh` itself (nsh 0.6.1 moved `nsh/accessibility` there); a host without it: full motion.
const systemReduces = () => Boolean((nsh as any).reduceMotion?.());
/** False: every motion of the shell lands at once (the rail's slide, the logo's cross-fade, the working mark's turn). */
export const motion = computed(() => motionSetting() === "on" || (motionSetting() === "system" && !systemReduces()));
/** `motion()` as a plain value, for code that reads it at each step (an ES module's live binding, kept by `watchFocus`). */
export let MOTION = true;
/** The rail's opening or closing, in milliseconds (eased out). */
export const RAIL_MS = 200;
/** `from` to `to` over `ms`, eased out, each step given to `set`, then `done`; returns what stops it. */
export function tween(from: number, to: number, ms: number, set: (v: number) => void, done?: () => void): () => void {
  let timer: any;
  if (!untracked(motion) || from === to) {
    set(to);
    done?.();
    return () => undefined;
  }
  const t0 = Date.now();
  const step = () => {
    const k = Math.min(1, (Date.now() - t0) / ms);
    set(k >= 1 ? to : from + (to - from) * (1 - (1 - k) ** 3));
    if (k >= 1) done?.();
    else timer = setTimeout(step, 16);
  };
  step();
  return () => clearTimeout(timer);
}
/** The rail's drawn width while it moves; null at rest. It is drawn over the centre meanwhile, which is laid out at
 *  the icons' width: the terminals are resized once per toggle (at the start of closing, the end of opening). */
export const railDraw = signal<number | null>(null);
const moving = computed(() => railDraw() !== null);
let railWas: boolean | null = null;
let railStop = () => undefined as void;
/** Runs the motion when the form changed since the last call (the rail calls it as `railOpen` changes). */
export function followRail(open: boolean) {
  const was = railWas;
  railWas = open;
  if (was === null || was === open) return;
  untracked(() => {
    railStop();
    if (narrow()) return railDraw.set(null);
    const to = open ? railFullW() : RAIL_ICONS;
    railStop = tween(railDraw() ?? (open ? RAIL_ICONS : railFullW()), to, RAIL_MS, (v) => railDraw.set(Math.round(v)), () => railDraw.set(null));
  });
}
/** The form as it is now, with no motion (read from the file at start). */
export function settleRail() {
  railStop();
  railDraw.set(null);
  railWas = untracked(railOpen);
}
/** The rail shows its icons only: folded by the person (a narrow window hides it instead); rows while it moves. */
export const railIcons = computed(() => !railOpen() && !narrow() && !moving());
/** The full rail: the one that has a splitter. */
export const railFull = computed(() => railOpen() && !narrow() && !moving());

const placed = (place: ViewInfo["place"]) => views().filter((v) => v.place === place && v.kind !== "json");
/** The desktop has no views column left of the centre (decision 0164 §6): `[layout] left` is ignored, its views are buttons on the session. */
export const leftViews = computed<ViewInfo[]>(() => []);
export const footerViews = computed(() => placed("footer").filter((v) => !v.hidden));
export const leftView = computed<ViewInfo | undefined>(() => undefined);

// ── A session, as its views see it (decision 0164 §6) ───────────────────────────────────────────────────────

/** The session a tab is: matched by name, as the node names its terminal. */
export const sessionOf = (t: Tab | undefined): Session | undefined => (t ? sessions().find((s) => s.name === t.name) : undefined);
/** What runs in it: a launcher's id (Orrery's own tab is Orrery), or null for a shell. */
export const runOf = (t: Tab | undefined): string | null => sessionOf(t)?.run ?? (t?.kind === "orrery" ? "orrery" : null);
/** Its directory: the one it started in (the configured one when the node does not say). */
export const dirOf = (t: Tab): string => t.cwd || sessionOf(t)?.dir || homeDir();
type Repo = { top: string; branch: string } | null;
// shortcut: asked once per directory and machine for the run; a `git init` or a checkout later shows after a restart.
const repos = new Map<string, Signal<Repo | undefined>>();
/** Its directory's repository (git's `rev-parse`, through the host): undefined while asked, null when there is none. */
export function repoOf(t: Tab): Repo | undefined {
  if (t.kind === "view") return null;
  const dir = dirOf(t);
  const key = `${t.machine}\n${dir}`;
  let s = repos.get(key);
  if (!s) {
    const made = signal<Repo | undefined>(undefined);
    repos.set(key, made);
    s = made;
    untracked(() =>
      call<{ code: number; out: string }>("git", { folder: dir, machine: t.machine, args: GIT_HEAD }).then(
        (r) => made.set(r?.code === 0 ? parseHead(r.out) : null),
        () => made.set(null),
      ),
    );
  }
  return s();
}
/** The branch shown: the configured one, else git's (none when detached or not a repository). */
export const branchOf = (t: Tab): string => {
  const b = sessionOf(t)?.branch || repoOf(t)?.branch || "";
  return b === "HEAD" ? "" : b;
};
/** The views it can open as a tab (the pane menu's Open view). */
export const tabViewsOf = (t: Tab): ViewInfo[] =>
  t.kind === "view" ? [] : tabViewsFor(views().filter((v) => v.kind !== "json") as (ViewInfo & { shows?: string })[], hiddenViews(), { repo: !!repoOf(t), agent: !!runOf(t) });
/** Opens a view (the app's `openView`, set by `main.tsx`): what the pane menu's Open view calls. */
export const viewOpen: { open?: (key: string) => unknown } = {};
/** The session a view's tab reads from: the last one focused (the app tells the views the same, `trackFocus`). */
export const viewSession = signal<string | null>(null);
/** The views that apply to it (`shows`), in the header's order. */
export const buttonsOf = (t: Tab): ViewInfo[] =>
  t.kind === "view" ? [] : buttonsFor(views().filter((v) => v.kind !== "json") as (ViewInfo & { shows?: string })[], hiddenViews(), { repo: !!repoOf(t), agent: !!runOf(t) });

/** The view open in each pane's panel, by the pane's id: remembered for this run, never saved. */
export const panelOf = signal<Record<string, string>>({});
/** The panel's width, every pane's: dragged, it lasts the run. */
export const panelW = signal(320);

// ── The shown tab's panes (decision 0167): each pane a session's terminal, placed in its rectangle ───────────────

/** The tab in front. */
export const shownDesk = computed<DeskTab | undefined>(() => deskTabs().find((t) => t.id === shownTab()));
/** Its panes, in order (none for a view's tab). */
export const shownPanes = computed<Pane[]>(() => shownDesk()?.panes ?? []);
/** A session's terminal: the running one, else the last with its name (an exited one); none while stopped. */
export function termOf(session: string): Tab | undefined {
  const all = tabs().filter((t) => t.kind !== "view" && t.name === session);
  return all.find((t) => alive(t.status())) ?? all[all.length - 1];
}
const standIns = new Map<string, Tab>();
/**
 * The terminal of `session` while it has one; else a stand-in with its name and directory, so its views, its branch
 * and its panel read the same whether it runs or not.
 */
export function sessionTab(session: string): Tab {
  // The running one first: an ended terminal of the same name (kept by an older build) must not hide it.
  const mine = tabs().filter((t) => t.kind !== "view" && t.name === session);
  const live = mine.find((t) => alive(t.status())) ?? mine[0];
  if (live) return live;
  const s = sessions().find((x) => x.name === session);
  let t = standIns.get(session);
  // Another session of the same name, made after the first was deleted, has its own folder and machine.
  if (!t || (s && (t.cwd !== (s.dir ?? "") || t.machine !== (s.machine ?? LOCAL)))) {
    t = { id: `session:${session}`, terminal: "", kind: "agent", name: session, command: "", cwd: s?.dir ?? "", machine: s?.machine ?? LOCAL, status: signal("exited"), gen: signal(0) } as Tab;
    standIns.set(session, t);
  }
  return t;
}
/** The pane showing `t`'s session, in any tab (reactive). */
export const paneIdOf = (t: Tab | undefined): string | undefined => (t && t.kind !== "view" ? whereIn({ tabs: deskTabs(), shown: null, focus: null }, t.name)?.pane : undefined);

/** The view a session's panel shows: the one picked for its pane, while it still applies (Changes never: a dialog). */
export function panelView(t: Tab | undefined): ViewInfo | undefined {
  const key = t ? panelOf()[paneIdOf(t) ?? t.name] : "";
  return key ? buttonsOf(t!).find((v) => v.key === key && !isChanges(v)) : undefined;
}
/** A view's button pressed: its panel opens in that pane, or closes when it was the one open. */
export const togglePanel = (t: Tab, key: string) => {
  const id = untracked(() => paneIdOf(t)) ?? t.name;
  panelOf.update((m) => ({ ...m, [id]: m[id] === key ? "" : key }));
};
export const closePanel = (t: Tab) => {
  const id = untracked(() => paneIdOf(t)) ?? t.name;
  panelOf.update((m) => ({ ...m, [id]: "" }));
};

/** The terminals the centre shows, in its panes' order (stopped panes have none); a view's tab: the view's tab. */
export const panes = computed<Tab[]>(() => {
  const k = viewKeyOf(shownDesk());
  if (k) return tabs().filter((t) => t.kind === "view" && t.viewKey === k);
  return shownPanes().map((p) => termOf(p.session)).filter((t): t is Tab => !!t);
});
/** Split pressed with nothing said: a group's focused pane leaves for its own tab; one pane asks what goes beside it. */
export function toggleSplit() {
  const t = untracked(shownDesk);
  const f = untracked(focusedPane);
  if (!t || viewKeyOf(t) || !f) return;
  if (untracked(() => inPlace(t))) return say(`✗ ${t.folder} holds its own page alone: open a session, then split`);
  if (t.panes.length > 1) return paneToNewTab(f);
  splitPane(f, "row");
}
/** The bottom pane's view: open, beside a session, and a view placed `below` (none: the pane is closed). */
export const belowView = computed(() => (belowOpen() && current()?.kind !== "view" ? paneView("below") : undefined));
export const belowViews = computed(() => paneViews("below"));

/** `[layout.size]` is in columns and rows (decision 0146 §2): a column is 8 points here, a row 16. */
export const railFullW = computed(() => Math.min(Math.max(220, sizes().left * 8), Math.floor(W() * 0.4)));
/** The rail's width in the layout (the centre starts there): the icons' while it moves. */
export const railW = computed(() => (narrow() ? 0 : railOpen() && !moving() ? railFullW() : RAIL_ICONS));
/** The rail's width as drawn: moving, its motion's. */
export const railShownW = computed(() => (narrow() ? 0 : (railDraw() ?? railW())));
/** How far open it is drawn, 0 (icons) to 1 (full). */
export const railOpenness = computed(() => (railDraw() === null ? (railIcons() ? 0 : 1) : Math.max(0, Math.min(1, (railDraw()! - RAIL_ICONS) / Math.max(1, railFullW() - RAIL_ICONS)))));
export const belowH = computed(() => (belowView() ? Math.min(Math.max(140, sizes().below * 16 + 60), Math.floor(H() * 0.5)) : 0));
/** Points back to `[layout.size]`'s columns and rows, inside the terminal layout mode's bounds. */
export const toSize = {
  left: (w: number) => Math.max(3, Math.min(120, Math.round(w / 8))),
  below: (h: number) => Math.max(3, Math.min(40, Math.round((h - 60) / 16))),
};
/** The body: everything between the top bar and the bottom strip. */
export const body = computed<Rect>(() => ({ x: 0, y: TOP, w: W(), h: H() - TOP - STATUS }));
/** The centre column: the session's panes, then the bottom dock. */
export const centre = computed<Rect>(() => {
  const b = body();
  // IDE mode only: agent mode draws no strip.
  const strip = mode() === "ide" && shownFolder() !== null ? STRIP : 0;
  return { x: railW(), y: b.y + strip, w: b.w - railW(), h: b.h - belowH() - strip };
});
/** A folder an extension fills is in front (decision 0215): no strip, no card and no header, its page has the whole centre. */
export const placeFront = computed(() => placeOf(shownFolder() ?? "") !== null);
/** That page's box. Its own, so that a place in front never moves `centre`: the hidden terminals would all be sized again. */
const placeRect = computed<Rect>(() => {
  const b = body();
  return { x: railW(), y: b.y, w: b.w - railW(), h: b.h - belowH() };
});
/** The IDE rail's agents section: the whole rail (no view under it on the desktop). */
export const agentsH = computed(() => body().h);

/** The panes' room: the centre, 4 in from each side. */
export const paneArea = computed<Rect>(() => {
  const c = centre();
  return { x: c.x + INSET, y: c.y + INSET, w: c.w - 2 * INSET, h: c.h - 2 * INSET };
});
/** Each tab's panes' shares along its split, dragged on their splitters: they last the run. */
export const shares = signal<Record<string, number[]>>({});
const sharesOf = (t: DeskTab): number[] => {
  const s = shares()[t.id];
  return s && s.length === t.panes.length ? s : t.panes.map(() => 1 / t.panes.length);
};
/** A pane is never narrower or lower than this while its splitter is dragged. */
export const PANE_MIN = 160;
/** Each pane of `t` laid out as if shown, a splitter's band between two (every tab's, so a terminal keeps its size). */
export function paneRects(t: DeskTab): Record<string, Rect> {
  if (inPlace(t)) return Object.fromEntries(t.panes.map((p) => [p.id, placeRect()]));
  const a = paneArea();
  const row = t.split === "row";
  const room = (row ? a.w : a.h) - GRIP * Math.max(0, t.panes.length - 1);
  const out: Record<string, Rect> = {};
  let at = row ? a.x : a.y;
  sharesOf(t).forEach((f, i) => {
    const size = i === t.panes.length - 1 ? (row ? a.x + a.w : a.y + a.h) - at : Math.round(room * f);
    out[t.panes[i].id] = row ? { x: at, y: a.y, w: size, h: a.h } : { x: a.x, y: at, w: a.w, h: size };
    at += size + GRIP;
  });
  return out;
}
export const allRects = computed<Record<string, Rect>>(() => Object.assign({}, ...deskTabs().map(paneRects)));
/** A pane's whole box (its card: border, header, terminal, panel); the room's when it is in no tab. */
export const paneRect = (pane: string | null | undefined): Rect => (pane ? allRects()[pane] : undefined) ?? paneArea();
/** The shown tab's splitters: between pane `i` and the next, over their band. */
export const splitters = computed(() => {
  const t = shownDesk();
  if (!t || t.panes.length < 2) return [];
  const r = paneRects(t);
  return t.panes.slice(0, -1).map((p, i) => {
    const b = r[p.id];
    const row = t.split === "row";
    return { tab: t.id, i, axis: (row ? "x" : "y") as "x" | "y", rect: row ? { x: b.x + b.w, y: b.y, w: GRIP, h: b.h } : { x: b.x, y: b.y + b.h, w: b.w, h: GRIP } };
  });
});
/** Pane `i` of `tab` dragged to `size` points along its split; the next one gives or takes the difference. */
export function setPaneSize(tab: string, i: number, size: number) {
  const t = untracked(deskTabs).find((x) => x.id === tab);
  if (!t || i + 1 >= t.panes.length) return;
  const a = untracked(paneArea);
  const room = (t.split === "row" ? a.w : a.h) - GRIP * (t.panes.length - 1);
  const f = [...untracked(() => sharesOf(t))];
  const both = f[i] + f[i + 1];
  const min = Math.min(both / 2, PANE_MIN / Math.max(1, room));
  f[i] = Math.max(min, Math.min(both - min, size / Math.max(1, room)));
  f[i + 1] = both - f[i];
  shares.update((m) => ({ ...m, [tab]: f }));
}
/** Pane `i`'s size along its tab's split, for its splitter's start. */
export function paneSize(tab: string, i: number): number {
  const t = deskTabs().find((x) => x.id === tab);
  const r = t ? paneRects(t)[t.panes[i]?.id] : undefined;
  return r ? (t!.split === "row" ? r.w : r.h) : 0;
}


/** The box of the pane showing `t`: the whole room for a view's tab, and for a terminal in no pane. */
export function paneBox(t: Tab | undefined): Rect {
  return paneRect(paneIdOf(t));
}
/** The panel's width in a pane (its splitter's band included); 0 when none is open. */
export function panelWidth(t: Tab): number {
  return panelView(t) ? Math.max(200, Math.min(panelW(), paneBox(t).w - 240)) : 0;
}
/** Inside a pane's card border, under its header. */
export function innerOfRect(b: Rect): Rect {
  return { x: b.x + EDGE, y: b.y + EDGE + PANE_HEAD, w: b.w - 2 * EDGE, h: b.h - 2 * EDGE - PANE_HEAD };
}
/** An extension pane's strip of items (decision 0184 §3), under its header. */
export const ITEM_STRIP = 32;
/** Whether a pane is in a place (decision 0215), which draws no card. */
const cardless = (p: Pane) => deskTabs().some((t) => t.panes.some((x) => x.id === p.id) && inPlace(t));
/** Where an extension pane's copy draws (its block): inside its card, under its header and its strip of items; a place has neither card nor header. */
export function extContent(p: Pane): Rect {
  const box = paneRect(p.id);
  const r = cardless(p) ? box : innerOfRect(box);
  const s = itemed(p) ? ITEM_STRIP : 0;
  return { x: r.x, y: r.y + s, w: r.w, h: r.h - s };
}
/** Inside `t`'s pane: its panel's top, and its terminal's with the panel's width. */
export const innerOf = (t: Tab | undefined): Rect => innerOfRect(paneBox(t));
/** Under a pane's header, left of its panel: where its terminal (or Orrery's conversation) is drawn. */
export function bodyOf(t: Tab): Rect {
  const r = innerOf(t);
  return { ...r, w: r.w - panelWidth(t) };
}
/** The terminal's padding in its pane (`.ss-term`: 6 then 10) and its line (`--desk-term-lh`). */
export const TERM_PAD = { y: 6, x: 10 };
export const LINE = 17;
const padded = (r: Rect): Rect => ({ x: r.x + TERM_PAD.x, y: r.y + TERM_PAD.y, w: Math.max(80, r.w - 2 * TERM_PAD.x), h: Math.max(48, r.h - 2 * TERM_PAD.y) });
/** Where `t`'s terminal is drawn, in its pane. */
export const termBox = (t: Tab): Rect => padded(bodyOf(t));
/** Where the focused pane's terminal is drawn (a session started for a new tab is sized for it). */
export const terminalBox = computed<Rect>(() => {
  const p = shownPanes().find((x) => x.id === focusedPane());
  const t = p && termOf(p.session);
  return t ? termBox(t) : padded(innerOfRect(paneRect(p?.id)));
});
/** The columns and rows a new agent's terminal gets (13-point mono: 7.8 by 17 points a cell). */
export const terminalSize = () => ({ cols: Math.max(20, Math.floor(terminalBox().w / 7.8)), rows: Math.max(6, Math.floor(terminalBox().h / LINE)) });

/** A panel's view goes to one pane: the shown session's, when both panes of a split asked for the same view. */
export function panelShownIn(t: Tab): ViewInfo | undefined {
  const v = panelView(t);
  const c = current();
  return v && (t.id === c?.id || panelView(c)?.key !== v.key) ? v : undefined;
}

/**
 * The popup's whole frame (decision 0160 §7), centred, 24 in from each side and 32 from top and foot at most: a pane
 * view opened as a dialog (Changes, the board's `.ss-chg`) the whole width and height, or the size its right and bottom edges were dragged to; a view declared
 * `place = "popup"` (Performance) a dialog of 720 by 480.
 */
export const POPUP_DIALOG = { w: 720, h: 480 };
/**
 * The size the Changes dialog was dragged to, in points; unset, it takes the whole window less its margins.
 * shortcut: kept until the app closes, write it to the layout when it should outlive a restart.
 */
export const popupSize = signal<{ w?: number; h?: number }>({});
export const POPUP_MIN = { w: 640, h: 360 };
export const popupFrame = computed<(Rect & { view: ViewInfo }) | null>(() => {
  const view = views().find((v) => v.key === popup());
  if (!view) return null;
  const dialog = view.place === "popup";
  const own = dialog ? {} : popupSize();
  const w = Math.min(dialog ? POPUP_DIALOG.w : Math.max(POPUP_MIN.w, own.w ?? Infinity), W() - 48);
  const h = Math.min(dialog ? POPUP_DIALOG.h : Math.max(POPUP_MIN.h, own.h ?? Infinity), H() - 64);
  return { view, x: Math.floor((W() - w) / 2), y: Math.floor((H() - h) / 2), w, h };
});

/**
 * Where the host draws each view (a child window), inside the frame the shell draws for it: a panel's view starts
 * under its title row and past its splitter's band. Nothing while a screen, one of the shell's layers or the popup
 * is open (`main.tsx` adds the popup's).
 */
export const viewBlocks = computed<Block[]>(() => {
  if (screen() || overlays() > 0 || popupFrame()) return [];
  const out: Block[] = [];
  const c = centre();
  const tab = current();
  // A view's tab: the view, where a pane's terminal would be.
  const shownView = viewKeyOf(shownDesk());
  if (shownView && tab?.kind === "view" && tab.viewKey === shownView) out.push({ key: shownView, ...innerOf(tab), round: FOOT });
  // A stopped session's panel too: its stand-in has its pane's box (a view's own tab has no session panes).
  // The shown tab's extension panes: the copy that draws in its pane, unless the shell draws why it does not (`ExtPane`).
  // A hidden tab's have no block: the host hides them, and they keep running.
  if (!shownView) for (const p of shownPanes()) if (isExt(p) && !extOff(p, drawKey(p))) out.push({ key: drawKey(p), ...extContent(p), ...(cardless(p) ? {} : { round: FOOT }) });
  for (const t of shownView ? panes() : shownPanes().filter((p) => paneKind(p) === "terminal").map((p) => sessionTab(p.session))) {
    const v = panelShownIn(t);
    if (!v) continue;
    const r = innerOf(t);
    const pw = panelWidth(t);
    out.push({ key: v.key, x: r.x + r.w - pw + GRIP, y: r.y + PANE_HEAD, w: pw - GRIP, h: r.h - PANE_HEAD, round: [0, 0, CARD_IN, 0] });
  }
  const below = belowView();
  if (below) out.push({ key: below.key, x: c.x, y: c.y + c.h + GRIP + PANE_HEAD, w: c.w, h: belowH() - GRIP - PANE_HEAD });
  return out;
});
/** Where the bottom strip's status items end (the strip reports it as it lays them out); 0 until then. */
export const statusEnd = signal(0);
/** The status items' room in the strip while footer views share it: the rest stays theirs. */
export const statusRoom = computed(() => (footerViews().length ? Math.floor(W() * 0.55) : W()));
/** The footer views, in the bottom strip right of its status items, sharing the rest of it left to right. */
export const footerBlocks = computed<Block[]>(() => {
  const list = footerViews();
  if (!list.length || statusEnd() <= 0) return [];
  const x = Math.min(statusEnd(), statusRoom()) + 14;
  const w = Math.floor((W() - x) / list.length);
  // Under the strip's 1-point rule.
  return list.map((v, i) => ({ key: v.key, x: x + i * w, y: H() - STATUS + 1, w, h: STATUS - 1 }));
});

/** A pane's tab being dragged (its key), and the tab row under the pointer. */
export const dragging = signal<string | null>(null);
export const dropOn = signal<Region | null>(null);
/** The tab rows a dragged tab may land on, where they are drawn now: the bottom pane's (the panels have no tabs). */
export const tabRows = computed(() => {
  const c = centre();
  const out: (Rect & { region: Region })[] = [];
  if (belowH()) out.push({ region: "below", x: c.x, y: c.y + c.h + GRIP, w: c.w, h: PANE_HEAD });
  return out;
});
/** `[layout]` as config-ade.toml has it, views not installed included (`orrery.about`'s `layout`, when it says). */
export const fileLayout = signal<Lists>({});

// ── The focused pane and the app's shown tab (`active`): views and keys follow the focused pane's terminal ──────

/** Set once: terminals started before this window opened (the node kept them) never open a tab by themselves. */
const BOOT = Date.now();
/** Whether the node kept `t` from before this window. Another machine's clock is not this one's: its terminals count as new. */
const keptFrom = (t: Tab) => t.machine === LOCAL && (t.started ?? Date.now()) < BOOT;
/**
 * Starts, once: the focused pane's terminal (a view's tab: the view) becomes the app's shown tab, so views
 * follow it and it has the keys; a terminal shown by anything else (New session, a view) takes its pane's focus,
 * or the first time, a tab of its own. A file opens through the Files extension's `open-file` (wiring.ts), into
 * its Files pane (decision 0184).
 */
export function watchFocus() {
  effect(() => {
    MOTION = motion();
  });
  /** The session last in front: a restored view's tab reads it, as one opened from it would (UX A23). */
  let before: string | undefined;
  effect(() => {
    const d = shownDesk();
    const all = tabs();
    let i = -1;
    const k = viewKeyOf(d);
    if (k) {
      i = all.findIndex((t) => t.kind === "view" && t.viewKey === k);
      // Restored from `[[tabs]]`, its view was never opened: opened once the host has named it, and the sessions are known (it is on one).
      if (i < 0 && loaded() && views().some((v) => v.key === k && v.place === "tab")) return void untracked(() => (onSession(d!.id, before), viewOpen.open?.(k)));
    } else {
      const p = d?.panes.find((x) => x.id === focusedPane());
      // An extension's pane is on a session, and is none.
      const on = p && isExt(p) ? (p.owner?.gone ? undefined : p.owner?.session) : p?.session;
      if (on) before = on;
      const t = p && termOf(p.session);
      i = t ? all.indexOf(t) : -1;
    }
    if (i >= 0 && i !== untracked(active)) active.set(i);
  });
  // A view placed `tab` shown by the app (`openView`: the leader keys, Go to, Commands, a view's `openTab`): its desk tab.
  effect(() => {
    const c = current();
    if (c && c.kind !== "view") return viewSession.set(c.name);
    const v = c?.viewKey ? untracked(views).find((x) => x.key === c.viewKey && x.place === "tab") : undefined;
    if (v && untracked(() => viewKeyOf(shownDesk())) !== v.key) untracked(() => openViewTab(v.key, v.title));
  });
  // An extension pane focused: its copy has the keys; focus leaving it gives them back. A press in a copy (the host's
  // `view.focus`, its key `<kind>@<paneId>`) focuses its pane, and so does one in a session's panel, or on its terminal.
  const give = (key: string | null) => (viewFocus.set(key), post("viewFocus", { key }));
  const copyInFront = () => {
    const p = shownPanes().find((x) => x.id === focusedPane());
    return p && isExt(p) ? drawKey(p) : null;
  };
  /** The session's pane whose panel shows this view, if one does. */
  const panelPane = (key: string) => shownPanes().find((p) => paneKind(p) === "terminal" && panelShownIn(sessionTab(p.session))?.key === key)?.id;
  // Over the panes, with keys of its own: they come back to the copy when it closes, as they do to a terminal.
  const over = () => !!(screen() || question() || popup() || renaming());
  let copyHad: string | null = null;
  let under = false;
  let asked = untracked(refocus);
  effect(() => {
    const key = copyInFront();
    const back = (under && !over()) || refocus() !== asked;
    under = over();
    asked = refocus();
    untracked(() => {
      if (key && key !== copyHad) viewFocus() === key || give(key);
      // After this turn: what closed it may show another pane, or open a field, whose keys they are then.
      else if (key && back) setTimeout(() => copyInFront() === key && !viewFocus() && !over() && findOpen() === null && !naming.fields && give(key), 0);
      else if (!key && copyHad && viewFocus() === copyHad) give(null);
    });
    copyHad = key;
  });
  effect(() => {
    const k = viewFocus();
    if (!k) return;
    untracked(() => {
      const p = k.includes("@") ? deskTabs().flatMap((t) => t.panes).find((x) => x.id === k.slice(k.lastIndexOf("@") + 1)) : undefined;
      const id = p && isExt(p) && drawKey(p) === k ? p.id : panelPane(k);
      if (id && id !== focusedPane()) focusPane(id);
    });
  });
  pressedAt.go = (x, y) => {
    if (screen() || overlays() > 0) return;
    const t = panes().find((t) => {
      const b = termBox(t);
      return t.kind !== "view" && x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
    });
    const id = paneIdOf(t);
    if (id && id !== focusedPane()) focusPane(id);
  };
  // Another pane in front (a key, the list, a view that opens a session): a view beside the last one, a panel's or a
  // sidebar section's, gives it the keys.
  let front = untracked(focusedPane);
  effect(() => {
    const now = focusedPane();
    if (now === front) return;
    front = now;
    untracked(() => {
      const k = viewFocus();
      if (k && !k.includes("@") && k !== popup() && k !== current()?.viewKey && panelPane(k) !== now) give(null);
    });
  });
  // A view's desk tab closed (its ✕, Close others, ctrl+w): the app's tab of it goes too, so nothing is left behind.
  let viewKeys: string[] = [];
  effect(() => {
    const now = deskTabs().flatMap((t) => (t.view ? [t.view.key] : []));
    const gone = viewKeys.filter((k) => !now.includes(k));
    viewKeys = now;
    untracked(() => {
      for (const k of gone) {
        const i = tabs().findIndex((t) => t.kind === "view" && t.viewKey === k);
        if (i >= 0) void closeAppTab(i, false);
      }
    });
  });
  const seen = new Set<string>();
  let ids = "";
  let was = "";
  effect(() => {
    const c = current();
    const now = tabs().map((t) => t.id).join("\n");
    // The list changed under `active` (a tab closed): the index points elsewhere for a moment; the effect above puts it back.
    // (From an empty list nothing shifted: the first terminals' shown one is taken.)
    const shifted = now !== ids && ids !== "";
    ids = now;
    if (shifted) return void (was = c?.id ?? "");
    if (!c || c.kind === "view" || c.id === was) return;
    was = c.id;
    untracked(() => {
      const w = whereIn({ tabs: deskTabs(), shown: null, focus: null }, c.name);
      const first = !seen.has(c.id);
      seen.add(c.id);
      // A terminal the node kept, seen first at start: the tab `[[tabs]]` says is shown stays shown.
      if (w && first && keptFrom(c)) return;
      if (w) return void (w.pane !== focusedPane() && focusPane(w.pane));
      if (first && !keptFrom(c)) openSession(c.name);
    });
  });
  // A view refused because no running session's folder held its file (`detail.outside`, host.rs): tried again, once,
  // each time the running sessions' folders change (a session starts, stops or moves), as its Reload does. No timer.
  let folders = "";
  effect(() => {
    const now = tabs()
      .filter((t) => t.kind !== "view" && alive(t.status()))
      .map((t) => `${t.machine}|${t.cwd}`)
      .sort()
      .join("\n");
    if (now === folders) return;
    folders = now;
    for (const v of untracked(views)) if (v.state === "refused" && v.detail?.outside === true) post("reload", { key: v.key });
  });
  // A session picked in the tray (the host's `session.show`): its tab opened.
  on("session.show", (s) => s?.name && openSession(String(s.name)));
}
