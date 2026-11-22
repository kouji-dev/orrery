// The `orrery` module (plan 53 C2): the node, to the shell. Every call goes
// through the host channel the Rust host answers; nothing here is trusted.
import { host } from "nsh";

/** A refused or failed node request: the reply as the node wrote it. */
export interface Refusal {
  error?: string;
  refused?: { why: string; fix: string };
  code?: string;
}

/** Reads a rejection back into the node's reply. */
export function refusal(e: unknown): Refusal {
  const message = e instanceof Error ? e.message : String(e);
  try {
    const parsed = JSON.parse(message);
    if (parsed && typeof parsed === "object") return parsed as Refusal;
  } catch {
    // Not JSON: the host's own words.
  }
  return { error: message };
}

/** One line a person reads: the refusal's why and fix, or the error. */
export function explain(e: unknown): string {
  const r = refusal(e);
  if (r.refused) return `${r.refused.why}. ${r.refused.fix}`;
  return r.error ?? "it failed";
}

/** Sends a node request (`{ t: "terminal.open", … }`); resolves with its value. */
export function request<T = unknown>(json: { t: string; [k: string]: unknown }): Promise<T> {
  return host.call("orrery.request", json) as Promise<T>;
}

/** Hears `terminal.output`, `terminal.exit` or `view.changed` for one id; returns the stop. */
export function subscribe(
  kind: "terminal.output" | "terminal.exit" | "view.changed",
  id: string,
  cb: (frame: any) => void,
): () => void {
  const field = kind === "view.changed" ? "watch" : "terminal";
  return host.on(kind, (frame: any) => {
    if (frame && frame[field] === id) cb(frame);
  });
}

/** One of the app's own calls (`launchers`, `extensions`, `browse`, `install`, `views`). */
export function call<T = unknown>(name: string, args?: unknown): Promise<T> {
  return host.call(`orrery.${name}`, args ?? null) as Promise<T>;
}

/** Tells the host something (`blocks`, `focus`, `viewFocus`, `reload`, `quit`, `input`). */
export function post(name: string, data?: unknown): void {
  host.post(`orrery.${name}`, data ?? null);
}

/** Hears the host's events (`leader`, `views`, `view.ask`, `view.focus`, `node.lost`). */
export function on(event: string, cb: (payload: any) => void): () => void {
  return host.on(event, cb);
}

/** What the host started the shell with. */
export const params = host.params as {
  cwd: string;
  leader: string;
  sizes: { right: number; left: number; below: number };
  mono: boolean;
  window: boolean;
  nodeError?: string;
};
