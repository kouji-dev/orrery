// The heal's pure rules (decision 0180, plan 62 T5), no imports: node runs them as they are (`heal.test.ts`). What is
// noted before the node is replaced, what the restart waits for, and the footer's words. `heal.ts` does the rest.

/** What `<home>/node/restart.json` holds: the sessions that ran, and whether each one continues its conversation. */
export interface Note {
  sessions: { name: string; cont: boolean }[];
}
/** A local session as the heal sees it: its state (`lifecycle.ts`'s `stateOf`) and `canContinue`. */
export interface Seen {
  name: string;
  state: "stopped" | "running" | "working" | "needs-you";
  cont: boolean;
}

/** `wait`: the agents the restart waits for (working or asking); `note`: every session that runs. */
export function plan(list: Seen[]): { wait: string[]; note: Note } {
  const running = list.filter((s) => s.state !== "stopped");
  return {
    wait: running.filter((s) => s.state === "working" || s.state === "needs-you").map((s) => s.name),
    note: { sessions: running.map((s) => ({ name: s.name, cont: s.cont })) },
  };
}

/** A note left by a cut-short restart, and this one's: each name once, the newer word on `cont` wins. */
export function merge(old: Note | null, now: Note): Note {
  const kept = (old?.sessions ?? []).filter((o) => !now.sessions.some((n) => n.name === o.name));
  return { sessions: [...kept, ...now.sessions] };
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** After the sessions came back: `service updated · 5 sessions continued, 2 started again`, then each that did not. */
export function footer(r: { continued: number; started: number; failed: { name: string; why: string }[] }): string {
  const parts: string[] = [];
  if (r.continued) parts.push(`${plural(r.continued, "session", "sessions")} continued`);
  if (r.started) parts.push(r.continued ? `${r.started} started again` : `${plural(r.started, "session", "sessions")} started again`);
  const head = parts.length ? `service updated · ${parts.join(", ")}` : "service updated";
  return [head, ...r.failed.map((f) => `✗ ${f.name} did not come back: ${f.why}`)].join(" · ");
}

/** While an agent works or asks (`[updates] service = "restart"`). */
export const waitLine = (n: number) => `service update waits for ${plural(n, "agent", "agents")} to finish · Restart now: Commands › Restart service`;
/** `[updates] service = "ask"`: the window never restarts on its own. */
export const askLine = "Orrery's service is older than the app: Restart service (Commands › Restart service)";
/** The top bar's chip while the older service stays (`n`: agents the restart waits for). */
export const olderChip = (n: number) => (n ? `Service is older · waiting for ${plural(n, "agent", "agents")}` : "Service is older");
/** The new node did not start: the note stays, nothing runs until it does. */
export const failedLine = (what: string, fix: string) => `✗ The new service did not start: ${what} ${fix}`.trim();
