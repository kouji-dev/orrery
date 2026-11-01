/**
 * The components' data (decision 0092 §4): AG-UI's `/data`, a sibling of
 * `/ui`. `@getorrery/client`'s store keeps `/ui` only, so the chat folds `/data`
 * itself from the same frames, as Ink's `data.ts` does: a `STATE_SNAPSHOT`
 * carrying `ui` replaces it whole (absent means empty), a `STATE_DELTA` op
 * under `/data` patches it.
 *
 * Copy on write: a patch copies the objects on its path and nothing else, so
 * a component whose data did not move keeps the same reference and does not
 * redraw (the plan's steadiness rule).
 *
 * shortcut: `add`, `replace` and `remove` only (what the host's `data` event
 * sends); `move`, `copy` and `test` are ignored until the host sends them.
 */

import type { Json } from "@getorrery/bind";

export type DataRoot = { readonly [k: string]: Json };
type Op = { op: string; path: string; value?: unknown };

const isObj = (v: unknown): v is { [k: string]: Json } => v !== null && typeof v === "object" && !Array.isArray(v);
const unescape = (s: string) => s.replaceAll("~1", "/").replaceAll("~0", "~");

/** Fold one frame into `root`: the next root, or `root` itself when the frame does not touch `/data`. */
export function foldData(root: DataRoot, frame: unknown): DataRoot {
  const f = frame as { type?: string; snapshot?: { ui?: unknown; data?: unknown }; delta?: Op[] };
  if (f.type === "STATE_SNAPSHOT" && f.snapshot?.ui !== undefined) {
    const d = f.snapshot.data;
    return isObj(d) ? (structuredClone(d) as DataRoot) : {};
  }
  if (f.type !== "STATE_DELTA" || !Array.isArray(f.delta)) return root;
  let next = root;
  for (const op of f.delta) {
    if (op.path !== "/data" && !op.path.startsWith("/data/")) continue;
    next = patch(next, op.path.split("/").slice(2).map(unescape), op) as DataRoot;
  }
  return next;
}

/** `op` applied at `tokens` under `at`, copying only the path; `at` itself when it does not apply. */
function patch(at: Json | undefined, tokens: string[], op: Op): Json | undefined {
  if (tokens.length === 0) {
    if (op.op === "remove") return {};
    return op.op === "add" || op.op === "replace" ? (op.value as Json) : at;
  }
  const [k, ...rest] = tokens as [string, ...string[]];
  if (Array.isArray(at)) {
    const i = k === "-" ? at.length : Number(k);
    if (!Number.isInteger(i) || i < 0 || i > at.length) return at;
    const copy = [...at];
    if (rest.length > 0) {
      const child = patch(at[i], rest, op);
      if (child === at[i]) return at;
      copy[i] = child as Json;
    } else if (op.op === "remove") copy.splice(i, 1);
    else if (op.op === "add") copy.splice(i, 0, op.value as Json);
    else if (op.op === "replace" && i < at.length) copy[i] = op.value as Json;
    else return at;
    return copy;
  }
  if (!isObj(at)) return at;
  if (rest.length > 0) {
    const child = patch(at[k], rest, op);
    return child === at[k] ? at : { ...at, [k]: child as Json };
  }
  if (op.op === "remove") {
    if (!(k in at)) return at;
    const { [k]: _gone, ...left } = at;
    return left;
  }
  return op.op === "add" || op.op === "replace" ? { ...at, [k]: op.value as Json } : at;
}

/** The value at `pointer` (`/data/<owner>/<id>`, from the state root), or null. */
export function dataAt(root: DataRoot, pointer: string): Json {
  if (pointer !== "/data" && !pointer.startsWith("/data/")) return null;
  let v: Json | undefined = root as Json;
  for (const k of pointer.split("/").slice(2).map(unescape)) {
    v = Array.isArray(v) ? v[Number(k)] : isObj(v) ? v[k] : undefined;
    if (v === undefined) return null;
  }
  return v ?? null;
}
