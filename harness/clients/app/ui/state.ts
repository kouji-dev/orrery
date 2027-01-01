// The shell's state: tabs, the screen over them, the views, the layout in
// cells. One store, read by every part of the shell.
import { computed, signal, windowSize, type Signal } from "nsh";
import { LOCAL, machineLabel } from "./machine.js";
import { params, post } from "./orrery.js";
import { CH, CW, palette } from "./sdk/ui.js";

/** One Cell is 8 × 16 points (nsh's terminal default). */
export { CH, CW };

/**
 * An agent's state (decision 0151): `running` (its process runs, nothing said
 * more), `working`, `needs-you`, `done` (its turn ended, it waits), `exited`;
 * `idle`: a view's own tab, or Orrery's own agent between turns.
 */
export type Status = "running" | "working" | "needs-you" | "done" | "exited" | "idle";

/** The node's word (`terminal.list`, `terminal.state`, the attach reply) as a tab's state. */
export function fromNode(s: unknown): Status {
  return s === "working" || s === "needs-you" || s === "done" || s === "exited" ? s : "running";
}
/** What a needs-you asks (decision 0173): the node's `ask` on `terminal.state`, `terminal.list` and the attach reply. */
export interface Ask {
  id: number;
  kind: string;
  text?: string;
  /** The tool of a permission the node checked against the launcher's list (decision 0216); none from an older node. */
  tool?: string;
}
/** The node's `ask` read, or `null` when it sent none (or not one the shell can read). */
export function askFrom(a: any): Ask | null {
  return a && typeof a.id === "number" && typeof a.kind === "string"
    ? { id: a.id, kind: a.kind, text: typeof a.text === "string" && a.text ? a.text : undefined, tool: typeof a.tool === "string" && a.tool ? a.tool : undefined }
    : null;
}
/** Its process still runs. */
export function alive(s: Status): boolean {
  return s !== "exited";
}

export interface Tab {
  /**
   * Unique among tabs: the terminal's id (`<machine>/<id>` on another
   * machine, as the host names its frames), or `view:<ext>:<surface>`.
   */
  id: string;
  /** The terminal's id on its own node. */
  terminal: string;
  /** `orrery`: Orrery's own agent, drawn natively from a session (plan 53 F2/F3), no terminal. */
  kind: "agent" | "view" | "orrery";
  name: string;
  command: string;
  cwd: string;
  machine: string;
  viewKey?: string;
  /** When its terminal started, Unix ms (`terminal.list`'s `started`); none from an older node. */
  started?: number;
  /** The model and the effort its launcher was started with, when the shell picked them (this run only: a restart forgets both). */
  model?: string;
  effort?: string;
  /** The person's account its process was started on, by its name (the node keeps it), and the variables taken away for it (this run only). Neither: the usual one. */
  account?: string;
  without?: string[];
  status: Signal<Status>;
  /** What its needs-you asks, while it holds; `null` once a state comes with none. Agents' tabs only. */
  ask?: Signal<Ask | null>;
  /** Rises when its machine connects again: the terminal attaches anew. */
  gen: Signal<number>;
  /** What the program asked for in its output: bracketed paste (`?2004`), application cursor keys (`?1`). */
  paste?: boolean;
  /** `paste` for whoever holds a renamed copy of the tab: the terminal writes `paste` on the one it opened with. */
  takesPaste?: Signal<boolean>;
  appCursor?: boolean;
  /**
   * The title its program gave its window, as it came (`titles`): never drawn uncleaned (the desktop's `lines.ts`).
   * Read when its state changes, and at once while none says anything (`titleSays`), so a title that moves all day
   * does not move the screen. Agents' tabs only.
   */
  title?: Signal<string>;
  /** It asked for mouse reports (`?1000`, `?1002` or `?1003`), in SGR (`?1006`). */
  mouse?: boolean;
  sgr?: boolean;
  /** The moves its program reads: 0 none, 1 with a button held (`?1002`), 2 all (`?1003`). */
  motion?: number;
  /** Each mouse mode as last set (`?1000`, `?1002`, `?1003`). */
  mouseModes?: Record<string, boolean | undefined>;
}

/** A plain terminal's name on the node starts with this: it runs the person's shell and is never an agent. */
export const PLAIN = "terminal:";
/** The desktop client's own commands: `runCommand` hands `pause` / `run-all` to it when set. */
export const desktopCommands: {
  pause?: (what: string) => void;
  /** `restart-service`: the desktop restarts an older service now (decision 0180). */
  restartService?: () => void;
  /** `close`: the desktop closes its focused pane, never the terminal. */
  close?: () => void;
  /** A tab key after the leader (`1`-`9`, `n`, `p`): the desktop's tabs are its own. */
  tab?: (k: string) => void;
  /** The terminals gone when `machine` is back, by name: the desktop says which of its sessions stopped. */
  away?: (machine: string, names: string[]) => void;
  /** A pressed notification's terminal (`terminal.show`): the desktop shows its session, in its folder. */
  showTerminal?: (t: Tab) => void;
  /** `open-file <path>`: the desktop's file tab (shown when open already). */
  openFile?: (path: string) => void;
  /** A view's `tabs` call (decision 0184 §5): the desktop's panes; absent in the terminal, where it is refused. */
  tabs?: (what: string, args: unknown) => Promise<unknown>;
  /** A view's notice with its one action: the desktop's footer offer (its Undo's line); absent in the terminal, which says the text. */
  offer?: (text: string, label: string, act: () => void) => void;
  /** A picture was pasted in `tab` and its path typed: the desktop offers to comment on it. */
  pasted?: (tab: Tab, path: string) => void;
} = {};

/** What `machines.rs` says of a machine. */
export interface MachineInfo {
  name: string;
  ssh: string | null;
  /** The route (decision 0161): `detail` is the SSH address or the relay's host. */
  how?: "local" | "ssh" | "relay";
  detail?: string | null;
  /** The relay's id for it. */
  id?: string | null;
  /** An SSH entry the relay also lists: kept, never dialled (rule 3). */
  unused?: boolean;
  local: boolean;
  state: "connected" | "connecting" | "lost" | "offline";
  since?: number | null;
  retryIn?: number | null;
  error?: string | null;
}

/** The local machine's id, and a machine's name on screen (`machine.ts`). */
export { LOCAL, machineLabel };

export interface ViewInfo {
  key: string;
  ext: string;
  surface: string;
  title: string;
  /** `[surface.<id>] icon`: its tab and the pane switcher draw it. */
  icon?: string;
  /** `footer`: one row over the key bar; `popup`: over the workspace when opened (decision 0160 §6, §7). */
  place: "pane.left" | "pane.right" | "below" | "tab" | "footer" | "popup" | "sidebar.top" | "sidebar.bottom";
  /** A sidebar section's height, `"25%"` or `"240px"` (decision 0191 §3); the desktop's only. */
  height?: string;
  dev: boolean;
  /** `[layout] hidden` lists it. */
  hidden?: boolean;
  state: "ready" | "stopped" | "stale" | "refused" | "consent" | "building";
  detail: any;
  /**
   * `json`: an extension's JSON surface (decision 0155), drawn by the shell
   * itself from `detail` (`{ node, refused, problems }`); it never takes the keys.
   */
  kind?: "json";
}

export type Screen = null | "migrate" | "start" | "new-agent" | "extensions" | "close" | "quit" | "commands" | "keys" | "machines" | "machine-add" | "send" | "settings" | "goto" | "welcome" | "whats-new" | "layout" | "rename";

export const tabs = signal<Tab[]>([]);
export const active = signal(0);
export const screen = signal<Screen>(null);
export const views = signal<ViewInfo[]>([]);
/** The views the host runs, and the JSON surfaces it binds: `views` is both. */
export const hostViews = signal<ViewInfo[]>([]);
export const jsonViews = signal<ViewInfo[]>([]);
/** Rises after a press in a JSON surface: the agent's terminal takes the keys back. */
export const refocus = signal(0);
/** True while the shell hears that the person pressed in it: what was pressed has the keys, so no terminal asks for them. */
export const pressing = { now: false };
export const viewsHidden = signal(false);
export const leaderPending = signal(false);
/** A line for the status row: what just happened, or what failed. */
export const notice = signal<string | null>(null);
/** The block that has the keys (a click on it), or the agent. */
export const viewFocus = signal<string | null>(null);
/** This computer and every machine (`[machines.<name>]`). */
export const machines = signal<MachineInfo[]>([{ name: LOCAL, ssh: null, local: true, state: "connected" }]);
/** New agent's Folder, preset by a view's `run("agent.new", [folder])`. */
export const newFolder = signal<string | null>(null);
/** A saved agent (`[[agents]]`, decision 0159 §7): its session id stays the host's. */
export interface SavedAgent {
  name: string;
  project?: string;
  launcher: string;
  folder: string;
  branch?: string;
  session: boolean;
  missing: boolean;
  /** Its CLI's icon, from its launcher: one character and its brand's colour; none when the launcher is not installed. */
  icon?: { glyph: string; color?: string };
}
/** New agent filled in with a saved agent, by `run("new-agent", ["saved:<name>"])`. */
export const newSaved = signal<SavedAgent | null>(null);
/** New agent's Where, preset by the Machines screen's Open. */
export const where = signal<string>(LOCAL);
/** The views hidden for now (decision 0146 §2). */
export const hiddenViews = signal<string[]>([]);
/** The view each pane shows, by region (decision 0160 §3): not configuration, it lasts while the app runs. */
export const paneShown = signal<Record<string, string>>({});
/** The open popup's view key (decision 0160 §7): one at a time, never open at start. */
export const popup = signal<string | null>(null);
/** Columns (sides) and rows (below) of the blocks: `[layout.size]`, or layout mode's draft. */
export const sizes = signal<{ right: number; left: number; below: number }>({ ...params.sizes });
/** Commands extensions added: (view key, name). */
export const extCommands = signal<{ key: string; ext: string; name: string }[]>([]);

export const mono = params.mono === true;
export const cols = computed(() => Math.max(20, Math.floor(windowSize().width / CW)));
export const rows = computed(() => Math.max(8, Math.floor(windowSize().height / CH)));
export const current = computed<Tab | undefined>(() => tabs()[active()]);
/** The tab the views that follow the focus read (`trackFocus`' last post): a session's, or a view's when no session is there. */
export const followed = signal<Tab | null>(null);

/** The board's colours (`./sdk/ui.js`'s `palette`, which every view shares). */
export const GRAPHITE = palette;
/** The palette in use: empty without colour (NO_COLOR), so every colour reads `undefined`. */
export const C: Partial<typeof GRAPHITE> = mono ? {} : GRAPHITE;

/** A machine's badge, `● connected`, `○ offline`: the shape reads without colour. `panel`: tinted over a panel. */
export function badge(m: MachineInfo, panel = false): { text: string; fg?: string; bg?: string } {
  switch (m.state) {
    case "connected":
      return { text: "● connected", fg: C.ok, bg: panel ? C.bgOkP : C.bgOk };
    case "connecting":
      return { text: "◌ connecting", fg: C.at, bg: panel ? C.bgAtP : C.bgAt };
    case "lost":
      return { text: "◌ reconnecting", fg: C.at, bg: panel ? C.bgAtP : C.bgAt };
    default:
      return { text: "○ offline", fg: C.d, bg: C.chip };
  }
}

export function shape(s: Status): string {
  // The board's shapes; each reads without colour (`running` and `working` share ●, the word tells them apart).
  return s === "working" || s === "running" ? "●" : s === "needs-you" ? "◆" : s === "done" ? "✓" : s === "exited" ? "■" : "○";
}
/** A state's colour and its badge's background (`.lv`/`.bg-lv`, `.at`/`.bg-at`, `.ok`/`.bg-ok`, `.d`/`.bg-d`). */
export function statusColor(s: Status): string | undefined {
  return s === "working" || s === "running" ? C.lv : s === "needs-you" ? C.at : s === "done" ? C.ok : C.d;
}
export function statusWord(s: Status): string {
  return s === "needs-you" ? "needs you" : s;
}
/** A button's label: in brackets without colour (the screens' mono rule). */
export function label(text: string): string {
  return mono ? `[${text}]` : text;
}
export function clip(text: string, width: number): string {
  const chars = [...text];
  if (chars.length <= width) return text;
  return chars.slice(0, Math.max(0, width - 1)).join("") + "…";
}
export function base(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

let nextNotice = 0;
/** Shows `text` on the status row for a few seconds. */
export function say(text: string, kind?: "mistake") {
  // All but a success goes to the log file too: a failure read in the footer is gone in six seconds. A `mistake`
  // is the person's own slip, said with its fix (nothing to paste): logged, never sent as an error report.
  if (!text.startsWith("✓")) post("said", kind ? { text, mistake: true } : { text });
  notice.set(text);
  const mine = ++nextNotice;
  setTimeout(() => {
    if (mine === nextNotice) notice.set(null);
  }, 6000);
}
