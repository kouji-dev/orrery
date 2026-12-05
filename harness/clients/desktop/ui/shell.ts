// The desktop shell's own state and its layout, in points (decision 0163). Everything else it knows (tabs,
// views, machines, the node) is the app's (`app/state.js`, `app/wiring.js`): nothing is copied here.
import { computed, signal, windowSize } from "nsh";
import { current, hiddenViews, popup, screen, sizes, tabs, views, type ViewInfo } from "app/state.js";
import { type Lists, type Region } from "./arrange.js";
import { paneView, paneViews } from "app/geometry.js";

/** Agent mode: one session, large. IDE mode: tabs, with the side and bottom panes docked. */
export const mode = signal<"agent" | "ide">("agent");
/** The left rail is shown (under `NARROW` it is collapsed whatever this says). */
export const railOpen = signal(true);
/** The view placed `pane.left` the IDE rail shows under its agents (`agents`: the first one). */
export const railTab = signal<string>("agents");
/** The side and bottom panes are open (the action bar's buttons, a pane's ✕). */
export const sideOpen = signal(false);
export const belowOpen = signal(false);
/** The Needs-you queue is open (the top bar's bell). */
export const queueOpen = signal(false);
/** The IDE rail's agents take this share of its height; the left view the rest. Not saved: it lasts the run. */
export const railSplit = signal(0.55);

/** Switches the mode: IDE docks the side and bottom panes, Agent mode puts them away until asked (the board). */
export function setMode(m: "agent" | "ide") {
  mode.set(m);
  sideOpen.set(m === "ide");
  belowOpen.set(m === "ide");
}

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

/** The board's fixed sizes, in points. */
export const TOP = 44;
/** Agent mode: the session's line, then its action bar. */
export const HEAD = 26;
export const BAR = 34;
export const PANE_HEAD = 34;
/** IDE mode: the centre is a card, 6 points in from the body and 1 of border (the board's editor pane). */
export const INSET = 7;
export const RAIL_HEAD = 34;
export const STATUS = 24;
export const FOOTER = 24;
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
}

export const W = computed(() => Math.max(640, Math.floor(windowSize().width)));
export const H = computed(() => Math.max(400, Math.floor(windowSize().height)));
export const narrow = computed(() => W() < NARROW);

const placed = (place: ViewInfo["place"]) => views().filter((v) => v.place === place && v.kind !== "json");
/** The views placed `pane.left`: the IDE rail's tabs under its agents. */
// `hiddenViews`, not the host's flag: a Hide shows at once, before the host has read the file again.
export const leftViews = computed(() => placed("pane.left").filter((v) => !hiddenViews().includes(v.key)));
export const footerViews = computed(() => placed("footer").filter((v) => !v.hidden));
/** The left view the IDE rail shows, when it has one. */
export const leftView = computed(() => (mode() === "ide" ? (leftViews().find((v) => v.key === railTab()) ?? leftViews()[0]) : undefined));

const sideWanted = () => sideOpen() && current()?.kind !== "view";
const belowWanted = () => belowOpen() && current()?.kind !== "view";
/** The bottom dock shows its Terminal tab (the plain terminals) rather than a `below` view. */
export const dockTerminals = signal(false);
/** The plain terminal the dock's Terminal tab shows (its left one when split). */
export const shellShown = signal<string | null>(null);
/** The plain terminal that has the keys; `null`: the agent has them. */
export const shellFocus = signal<string | null>(null);
/** The split's share of the dock's width for its left terminal. Not saved: it lasts the run. */
export const shellSplit = signal(0.5);
/** The view each pane shows now, when it is open. */
export const rightView = computed(() => (sideWanted() ? paneView("right") : undefined));
export const belowView = computed(() => (belowWanted() && !dockTerminals() ? paneView("below") : undefined));
/** The dock shows the plain terminals: its Terminal tab is picked, or there is no `below` view to show. */
export const terminalsShown = computed(() => belowWanted() && !belowView());
export const rightViews = computed(() => paneViews("right"));
export const belowViews = computed(() => paneViews("below"));

/** `[layout.size]` is in columns and rows (decision 0146 §2): a column is 8 points here, a row 16. */
export const railW = computed(() => (railOpen() && !narrow() ? Math.min(Math.max(220, sizes().left * 8), Math.floor(W() * 0.4)) : 0));
export const rightW = computed(() => (rightView() ? Math.min(Math.max(280, sizes().right * 8 + 120), Math.floor(W() * 0.5)) : 0));
export const belowH = computed(() => (belowView() || terminalsShown() ? Math.min(Math.max(140, sizes().below * 16 + 60), Math.floor(H() * 0.5)) : 0));
/** Points back to `[layout.size]`'s columns and rows, inside the terminal layout mode's bounds. */
export const toSize = {
  left: (w: number) => Math.max(3, Math.min(120, Math.round(w / 8))),
  right: (w: number) => Math.max(3, Math.min(120, Math.round((w - 120) / 8))),
  below: (h: number) => Math.max(3, Math.min(40, Math.round((h - 60) / 16))),
};
export const footerH = computed(() => footerViews().length * FOOTER);

/** The body: everything between the top bar and the footers. */
export const body = computed<Rect>(() => ({ x: 0, y: TOP, w: W(), h: H() - TOP - STATUS - footerH() }));
/** The centre column: the session's header (or the IDE's session bar), then the agent's terminal or a view's tab. */
export const centre = computed<Rect>(() => {
  const b = body();
  return { x: railW(), y: b.y, w: b.w - railW() - rightW(), h: b.h - belowH() };
});
/** What is above the terminal in the centre: the session bar in IDE mode; the session's line and action bar in Agent mode. */
export const headH = computed(() => (!tabs().length ? 0 : mode() === "ide" ? INSET + PANE_HEAD : HEAD + BAR));
/** The IDE rail's agents section: the rest of the rail when no left view is shown. */
export const agentsH = computed(() => {
  const h = body().h;
  if (!leftView()) return h;
  return Math.max(120, Math.min(h - RAIL_HEAD - GRIP - 80, Math.round(h * railSplit())));
});
/** Where the agent's terminal is drawn. */
export const terminalBox = computed<Rect>(() => {
  const c = centre();
  if (mode() === "ide") return { x: c.x + INSET + 10, y: c.y + headH() + 8, w: Math.max(80, c.w - 2 * INSET - 20), h: Math.max(48, c.h - headH() - INSET - 16) };
  return { x: c.x + 12, y: c.y + headH() + 8, w: Math.max(80, c.w - 24), h: Math.max(48, c.h - headH() - 16) };
});
/** The columns and rows a new agent's terminal gets (13-point mono: 7.8 by 18 points a cell). */
export const terminalSize = () => ({ cols: Math.max(20, Math.floor(terminalBox().w / 7.8)), rows: Math.max(6, Math.floor(terminalBox().h / 18)) });

/** The popup's whole frame (decision 0160 §7), centred over the body. */
export const popupFrame = computed<(Rect & { view: ViewInfo }) | null>(() => {
  const view = views().find((v) => v.key === popup());
  if (!view) return null;
  const b = body();
  const w = Math.min(b.w - 80, 880);
  const h = Math.min(b.h - 60, 560);
  return { view, x: Math.floor((b.w - w) / 2), y: b.y + Math.floor((b.h - h) / 2), w, h };
});

/**
 * Where the host draws each view (a child window), inside the frame the shell draws for it: a pane's view starts
 * under its tab row and past its splitter's band. Nothing while a screen or one of the shell's layers is open.
 */
export const viewBlocks = computed<Block[]>(() => {
  if (screen() || overlays() > 0) return [];
  const out: Block[] = [];
  const b = body();
  const c = centre();
  const tab = current();
  const left = leftView();
  if (left && railW()) {
    const y = b.y + agentsH() + GRIP + RAIL_HEAD;
    out.push({ key: left.key, x: 0, y, w: railW() - GRIP, h: b.y + b.h - y });
  }
  const inset = mode() === "ide" ? INSET : 0;
  if (tab?.kind === "view" && tab.viewKey) out.push({ key: tab.viewKey, x: c.x + inset, y: c.y + headH(), w: c.w - 2 * inset, h: c.h - headH() - inset });
  const right = rightView();
  if (right) out.push({ key: right.key, x: b.w - rightW() + GRIP, y: b.y + PANE_HEAD, w: rightW() - GRIP, h: b.h - PANE_HEAD });
  const below = belowView();
  if (below) out.push({ key: below.key, x: c.x, y: c.y + c.h + GRIP + PANE_HEAD, w: c.w, h: belowH() - GRIP - PANE_HEAD });
  return out;
});
/** The dock's row of plain terminals, under its tabs. */
export const SHELL_ROW = 30;
/** Where the dock's plain terminals are drawn: under its tabs and its row of terminals. */
export const shellArea = computed<Rect>(() => {
  const c = centre();
  const y = c.y + c.h + GRIP + PANE_HEAD + SHELL_ROW;
  return { x: c.x + 10, y: y + 6, w: Math.max(80, c.w - 20), h: Math.max(36, belowH() - GRIP - PANE_HEAD - SHELL_ROW - 10) };
});
/** The left and right halves of a split, a splitter's band between. */
export function shellHalf(side: "left" | "right"): Rect {
  const a = shellArea();
  const lw = Math.round((a.w - GRIP * 3) * shellSplit());
  return side === "left" ? { ...a, w: lw } : { ...a, x: a.x + lw + GRIP * 3, w: a.w - lw - GRIP * 3 };
}
/** The columns and rows a new plain terminal gets (as `terminalSize`). */
export const shellSize = (box: Rect = shellArea()) => ({ cols: Math.max(20, Math.floor(box.w / 7.8)), rows: Math.max(3, Math.floor(box.h / 18)) });

export const footerBlocks = computed<Block[]>(() => footerViews().map((v, i) => ({ key: v.key, x: 0, y: H() - STATUS - footerH() + i * FOOTER, w: W(), h: FOOTER })));

/** A pane's tab being dragged (its key), and the tab row under the pointer. */
export const dragging = signal<string | null>(null);
export const dropOn = signal<Region | null>(null);
/** The three tab rows a dragged tab may land on, where they are drawn now. */
export const tabRows = computed(() => {
  const b = body();
  const c = centre();
  const out: (Rect & { region: Region })[] = [];
  if (rightW()) out.push({ region: "right", x: b.w - rightW() + GRIP, y: b.y, w: rightW() - GRIP, h: PANE_HEAD });
  if (belowH()) out.push({ region: "below", x: c.x, y: c.y + c.h + GRIP, w: c.w, h: PANE_HEAD });
  if (leftView() && railW()) out.push({ region: "left", x: 0, y: b.y + agentsH() + GRIP, w: railW() - GRIP, h: RAIL_HEAD });
  return out;
});
/** `[layout]` as config-ade.toml has it, views not installed included (`orrery.about`'s `layout`, when it says). */
export const fileLayout = signal<Lists>({});
