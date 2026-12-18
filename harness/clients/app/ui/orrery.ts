// The `orrery` module (plan 53 C2): the node, to the shell. Every call goes
// through the host channel the Rust host answers; nothing here is trusted.
import { host } from "nsh";
import { LOCAL } from "./machine.js";

/** A refused or failed node request: the reply as the node wrote it. */
export interface Refusal {
  error?: string;
  refused?: { why: string; fix: string };
  code?: string;
}

/**
 * Reads a rejection back into the node's reply: the one place the wire's JSON (`CallError` in `node.rs`) is parsed.
 * A reply already read (a `Result` with `refused` or `error`) is taken as it is.
 */
export function refusal(e: unknown): Refusal {
  if (e && typeof e === "object" && !(e instanceof Error)) return e as Refusal;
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

/** A node request on `machine`: this computer's node, or another's over SSH (`machines.rs`). */
export function ask<T = unknown>(machine: string, json: { t: string; [k: string]: unknown }): Promise<T> {
  if (machine === LOCAL) return request<T>(json);
  return host.call("orrery.machineRequest", { machine, request: json }) as Promise<T>;
}

/** Keys to a terminal on `machine`. */
export function typeTo(machine: string, terminal: string, text: string): void {
  if (machine === LOCAL) post("input", { terminal, text });
  else post("machineInput", { machine, terminal, text });
}

/** Hears `terminal.output`, `terminal.exit` or `view.changed` for one id; returns the stop. */
export function subscribe(
  kind: "terminal.output" | "terminal.exit" | "terminal.state" | "view.changed",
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
  /** In a window: the monospace font one cell wide (`window::font`); none in a terminal. */
  font?: { family: string; size: number };
  window: boolean;
  /** The desktop client (decision 0163): the shell and the components draw the boards' desktop form. */
  desktop?: boolean;
  /** Orrery's version, as the release stamps it (`orrery --version`); shown beside the brand. */
  version?: string;
  nodeError?: string;
};
