// The footer's notices (UX A5) and the restart's offer (UX A19), with no import (node runs it as it is,
// `notices.test.ts`): `statusbar.tsx` keeps them in signals and draws them.

export interface Notice {
  text: string;
  /** A failure (`✗ …`): it stays in the footer until dismissed. */
  error: boolean;
  at: number;
}
/** The most notices kept: older ones go. */
export const KEEP = 20;

/** `text` added after `list`, the oldest dropped past `KEEP`. */
export function keep(list: Notice[], text: string, at: number): Notice[] {
  return [...list, { text, error: text.startsWith("✗"), at }].slice(-KEEP);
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
