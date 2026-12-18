// The boot screen's status line (board `#boot`, its lede and frame 03): one line per step, sentence case, and after
// `SLOW_MS` on one step what it waits for, with the seconds. Pure, so `boot.test.ts` runs it under node.
import type { BootState, BootStep } from "./boot.js";
import type { Row } from "app/extensions.js";

/** One step this long and the line says what it waits for (and Open the log file shows). */
export const SLOW_MS = 5000;

/** Any step before the daemon answers, once slow: one line, no seconds. */
const DAEMON = "Running the daemon service…";

const sessions = (n: number) => (n === 1 ? "session" : "sessions");

function plain(step: BootStep, done?: number, total?: number, name?: string): string {
  switch (step) {
    case "service":
      return "Finding the service…";
    case "starting":
      return "Starting the service…";
    case "connecting":
      return "Connecting…";
    case "replacing":
      return "Updating the background service…";
    case "sessions":
      return "Reading your sessions…";
    case "restoring":
      if (total === undefined) return "Restoring your sessions…";
      return done === undefined ? `Restoring ${total} ${sessions(total)}…` : `Restoring ${done} of ${total} ${sessions(total)}…`;
    case "views":
      return "Loading the views…";
    case "extensions":
      if (total === undefined || done === undefined) return "Checking your extensions for updates…";
      return total === 1 ? `Updating ${name}…` : `Updating ${name} (${done + 1} of ${total})…`;
  }
}

function waiting(step: BootStep, s: number, done?: number, total?: number, name?: string): string {
  switch (step) {
    case "service":
    case "starting":
    case "connecting":
    case "replacing":
      return DAEMON;
    case "sessions":
      return `Waiting for the service to list your sessions (${s} s)…`;
    case "restoring":
      return total !== undefined && done !== undefined && done < total
        ? `Waiting for session ${done + 1} of ${total} to come back (${s} s)…`
        : `Waiting for your sessions to come back (${s} s)…`;
    case "views":
      return `Waiting for the views to load (${s} s)…`;
    case "extensions":
      return name ? `Still updating ${name} (${s} s)…` : `Waiting for the list of extensions (${s} s)…`;
  }
}

/** How long the boot screen stays at least (the Monogram plays once, 3.2 s) after these host steps: only a cold start,
 *  one that had to start or replace the service; a warm start shows the app as soon as it is ready. */
export function minShowMs(steps: Iterable<string>): number {
  for (const s of steps) if (s === "starting" || s === "replacing") return 3200;
  return 0;
}

/** Frame 04b's two lines: an older Orrery's service runs here, and what restarting it costs. */
export function oldWords(n: number | null): { what: string; fix: string } {
  return { what: "Orrery needs to restart its background service.", fix: n === null ? "Running sessions will end." : `${n} running ${sessions(n)} will end.` };
}

/** Frame 04e's two lines: the `orrery` the app runs is missing or too old. */
export const OUTDATED = { what: "Orrery needs an update to start.", fix: "Download the latest version and install it, then open Orrery again." };

/** What the status line says at `now`, and whether the step is slow. Failed: `what`; ready: nothing. */
export function lineFor(state: BootState, now: number): { text: string; slow: boolean } {
  if (state.phase === "ready") return { text: "", slow: false };
  if (state.phase === "failed") return { text: state.what, slow: false };
  if (state.phase === "outdated") return { text: OUTDATED.what, slow: false };
  if (state.phase === "old") return { text: oldWords(state.sessions).what, slow: false };
  const waited = Math.max(0, now - state.since);
  if (waited < SLOW_MS) return { text: plain(state.step, state.done, state.total, state.name), slow: false };
  return { text: waiting(state.step, Math.floor(waited / 1000), state.done, state.total, state.name), slow: true };
}

/** The installed extensions a start updates by itself (`ext-update.ts`, where its limits are). */
export function autoUpdatable(rows: Row[]): Row[] {
  return rows.filter((r) => {
    if (!r.installed || !r.update || r.dev || r.builtin || !r.version || r.version === r.current) return false;
    const has = new Set(r.requires.map((q) => q.aspect));
    return r.capabilities.every((c) => has.has(c));
  });
}
