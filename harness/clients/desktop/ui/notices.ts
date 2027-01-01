// The footer's notices (UX A5) and the restart's offer (UX A19), with no import (node runs it as it is,
// `notices.test.ts`): `statusbar.tsx` keeps them in signals and draws them.

export interface Notice {
  text: string;
  /** A failure (`✗ …`): it stays in the footer until dismissed. */
  error: boolean;
  at: number;
  /** End them, for what stops left running; none once it is done. */
  end?: () => void;
  /** What it is about: a newer one of the same takes its place. */
  of?: string;
}
/** The most notices kept: older ones go. */
export const KEEP = 20;

/** `text` added after `list`, in place of the one that was `of` the same, the oldest dropped past `KEEP`. */
export function keep(list: Notice[], text: string, at: number, end?: () => void, of?: string): Notice[] {
  return [...list.filter((n) => !of || n.of !== of), { text, error: text.startsWith("✗"), at, ...(end ? { end } : {}), ...(of ? { of } : {}) }].slice(-KEEP);
}

/** How long an Undo stays in the footer (UX A17). */
export const UNDO_MS = 8000;

/**
 * The one rule for deleting (UX A16): what can be put back is done at once and offered Undo; what cannot (a running
 * terminal ends) asks first.
 */
export const deleteAsks = (running: boolean): "ask" | "undo" => (running ? "ask" : "undo");

/** The session after `name` in its own folder (`folder` unset: no folder), where Undo puts it back above; null: last. */
export function nextInFolder(list: { name: string; folder?: string }[], name: string): string | null {
  const i = list.findIndex((s) => s.name === name);
  if (i < 0) return null;
  return list.slice(i + 1).find((s) => (s.folder ?? null) === (list[i].folder ?? null))?.name ?? null;
}

/**
 * The agent sessions a restart of the computer stopped: open in a tab, running an agent (`run`), stopped now. Only on a
 * cold start (the service had to be started) with nothing running: a warm start's stopped ones were stopped by the person.
 */
export function stoppedByRestart(cold: boolean, running: number, sessions: { name: string; run?: string }[], open: string[], stopped: (name: string) => boolean): string[] {
  if (!cold || running > 0) return [];
  return sessions.filter((s) => s.run && open.includes(s.name) && stopped(s.name)).map((s) => s.name);
}

/** The folders on this machine the sessions of the sidebar's `folder` start in, each once, in order (audit A8). */
export function dirsIn(list: { folder?: string; dir?: string; machine?: string }[], folder: string, local: string): string[] {
  const dirs = list.filter((s) => (s.folder ?? "") === folder && s.dir && (s.machine ?? local) === local).map((s) => s.dir!);
  return [...new Set(dirs)];
}

/** `orrery.trust`'s answer for a folder. */
export interface TrustState {
  folder: string;
  trusted: boolean;
  hasSetup: boolean;
  restart?: boolean;
}
/** The footer's lasting offer for an answer (audit A8), with its Trust button; null: nothing waits on a press. */
export const trustOffer = (a: TrustState): string | null => (a.hasSetup && !a.trusted ? `This folder's setup is not loaded: ${a.folder}` : null);
/** What a Trust press says once granted: a setup only loads in sessions started after. */
export const trustGranted = (a: TrustState): string =>
  a.restart ? `✓ ${a.folder} is trusted. Restart its sessions to load its setup: the running ones started without it.` : `✓ ${a.folder} is trusted.`;

/** `orrery.configState`, and the event `config.changed` (decision 0200): how config-ade.toml reads. */
export interface ConfigState {
  /** Why it does not read, with its line when that is known. */
  problem?: string;
  file?: string;
  /** When the setup shown instead was kept, in seconds; unset: there is none. */
  kept?: number;
  /** The person's own file; false: the workspace's, which is skipped. */
  yours?: boolean;
  /** What is ignored: keys Orrery does not know, whole (`layout.rihgt`), and a height that does not hold, with why. */
  unknown?: string[];
}
export interface Trouble {
  problem: string;
  file: string;
  kept: number | null;
  yours: boolean;
}
export const troubleOf = (s: ConfigState | null): Trouble | null =>
  s?.problem ? { problem: s.problem.replace(/\s+/g, " ").trim().replace(/\.$/, ""), file: s.file ?? "", kept: s.kept ?? null, yours: s.yours !== false } : null;

const base = (path: string) => path.split(/[\\/]/).pop() ?? path;
/** `14:32` today, else `2026-12-27 14:32`. */
function clock(seconds: number, now: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const day = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  const d = new Date(seconds * 1000);
  const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
  return day(d) === day(new Date(now)) ? time : `${day(d)} ${time}`;
}
/** The footer's lasting line: the file (a workspace's by its whole path), why, and what is shown instead. */
export function troubleLine(t: Trouble, now: number): string {
  const shown = !t.yours ? "Your own setup applies, and open tabs are not saved." : t.kept === null ? "Showing the defaults." : `Showing your setup from ${clock(t.kept, now)}.`;
  return `${t.yours ? "config-ade.toml" : t.file || "The workspace's config-ade.toml"} is not read: ${t.problem}. ${shown}`;
}
/** After Use that setup. */
export const backLine = (t: Trouble, aside: string, now: number, off: string[] = []): string =>
  `✓ Your setup${t.kept === null ? "" : ` from ${clock(t.kept, now)}`} is back.${aside ? ` The file that did not read is beside it: ${base(aside)}${off.length ? "." : ""}` : ""}${off.length ? ` Off, since that file had a change about it: ${off.join(", ")}` : ""}`;

/** The unknown keys in one notice, three named at most; null: none. */
export function unknownLine(keys: string[]): string | null {
  if (!keys.length) return null;
  const more = keys.length > 3 ? ` and ${keys.length - 3} more` : "";
  return `Orrery ignores ${keys.length === 1 ? "a line" : `${keys.length} lines`} of config-ade.toml: ${keys.slice(0, 3).join(", ")}${more}. The rest applies.`;
}
