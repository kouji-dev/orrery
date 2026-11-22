// The shell's state: tabs, the screen over them, the views, the layout in
// cells. One store, read by every part of the shell.
import { computed, signal, windowSize, type Signal } from "nsh";
import { params } from "./orrery.js";

/** One Cell is 8 × 16 points (nsh's terminal default). */
export const CW = 8;
export const CH = 16;

export type Status = "working" | "needs-you" | "done" | "idle";

export interface Tab {
  /** The terminal's id, or `view:<ext>:<surface>` for a view's own tab. */
  id: string;
  kind: "agent" | "view";
  name: string;
  command: string;
  cwd: string;
  machine: string;
  viewKey?: string;
  status: Signal<Status>;
}

export interface ViewInfo {
  key: string;
  ext: string;
  surface: string;
  title: string;
  place: "pane.left" | "pane.right" | "below" | "tab";
  dev: boolean;
  state: "ready" | "stopped" | "stale" | "refused";
  detail: any;
}

export type Screen = null | "start" | "new-agent" | "extensions" | "close" | "quit" | "commands" | "keys";

export const tabs = signal<Tab[]>([]);
export const active = signal(0);
export const screen = signal<Screen>(null);
export const views = signal<ViewInfo[]>([]);
export const viewsHidden = signal(false);
export const leaderPending = signal(false);
/** A line for the status row: what just happened, or what failed. */
export const notice = signal<string | null>(null);
/** The block that has the keys (a click on it), or the agent. */
export const viewFocus = signal<string | null>(null);
/** Under 100 columns a side view is an inner tab of the agent's tab. */
export const innerTab = signal<string>("terminal");
/** Commands extensions added: (view key, name). */
export const extCommands = signal<{ key: string; ext: string; name: string }[]>([]);

export const mono = params.mono === true;
export const cols = computed(() => Math.max(20, Math.floor(windowSize().width / CW)));
export const rows = computed(() => Math.max(8, Math.floor(windowSize().height / CH)));
export const current = computed<Tab | undefined>(() => tabs()[active()]);

export function shape(s: Status): string {
  return s === "working" ? "●" : s === "needs-you" ? "◆" : s === "done" ? "✓" : "○";
}
export function statusColor(s: Status): string | undefined {
  if (mono) return undefined;
  return s === "working" ? "#22c55e" : s === "needs-you" ? "#f59e0b" : "#8b949e";
}
export function statusWord(s: Status): string {
  return s === "working" ? "working" : s === "needs-you" ? "needs you" : s === "done" ? "done" : "idle";
}
/** A button's label: in brackets without colour (the screens' mono rule). */
export function label(text: string): string {
  return mono ? `[${text}]` : text;
}
/** `left`, then `right` flush with the end of `width` cells. */
export function spread(left: string, right: string, width: number): string {
  const gap = width - [...left].length - [...right].length;
  if (gap < 1) return (left + " " + right).slice(0, Math.max(0, width));
  return left + " ".repeat(gap) + right;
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
export function home(path: string): string {
  return path.replace(/\\/g, "/");
}

let nextNotice = 0;
/** Shows `text` on the status row for a few seconds. */
export function say(text: string) {
  notice.set(text);
  const mine = ++nextNotice;
  setTimeout(() => {
    if (mine === nextNotice) notice.set(null);
  }, 6000);
}
