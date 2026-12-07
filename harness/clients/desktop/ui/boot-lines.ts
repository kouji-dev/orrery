// The boot screen's status line (board `#boot`, its lede and frame 03): one line per step, sentence case, and after
// `SLOW_MS` on one step what it waits for, with the seconds. Pure, so `boot.test.ts` runs it under node.
import type { BootState, BootStep } from "./boot.js";

/** One step this long and the line says what it waits for (and Open the log file shows). */
export const SLOW_MS = 5000;

const sessions = (n: number) => (n === 1 ? "session" : "sessions");

function plain(step: BootStep, done?: number, total?: number): string {
  switch (step) {
    case "service":
      return "Finding the service…";
    case "starting":
      return "Starting the service…";
    case "connecting":
      return "Connecting…";
    case "sessions":
      return "Reading your sessions…";
    case "restoring":
      if (total === undefined) return "Restoring your sessions…";
      return done === undefined ? `Restoring ${total} ${sessions(total)}…` : `Restoring ${done} of ${total} ${sessions(total)}…`;
    case "views":
      return "Loading the views…";
  }
}

function waiting(step: BootStep, s: number, done?: number, total?: number): string {
  switch (step) {
    case "service":
      return `Looking for the background service (${s} s)…`;
    case "starting":
      return `Waiting for the background service to start (${s} s)…`;
    case "connecting":
      return `Waiting for the background service to answer (${s} s)…`;
    case "sessions":
      return `Waiting for the service to list your sessions (${s} s)…`;
    case "restoring":
      return total !== undefined && done !== undefined && done < total
        ? `Waiting for session ${done + 1} of ${total} to come back (${s} s)…`
        : `Waiting for your sessions to come back (${s} s)…`;
    case "views":
      return `Waiting for the views to load (${s} s)…`;
  }
}

/** What the status line says at `now`, and whether the step is slow. Failed: `what`; ready: nothing. */
export function lineFor(state: BootState, now: number): { text: string; slow: boolean } {
  if (state.phase === "ready") return { text: "", slow: false };
  if (state.phase === "failed") return { text: state.what, slow: false };
  const waited = Math.max(0, now - state.since);
  if (waited < SLOW_MS) return { text: plain(state.step, state.done, state.total), slow: false };
  return { text: waiting(state.step, Math.floor(waited / 1000), state.done, state.total), slow: true };
}
