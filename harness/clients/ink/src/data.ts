/**
 * The components' data (decision 0092 §4): AG-UI's `/data`, a sibling of
 * `/ui`. `@getorrery/client`'s store keeps `/ui` only, so this client folds
 * `/data` itself from the same frames: a `STATE_SNAPSHOT` carrying `ui`
 * replaces it whole (absent means empty), a `STATE_DELTA` op under `/data`
 * patches it. Kept per store, so every screen of one session reads the same.
 *
 * shortcut: `add`, `replace` and `remove` only (what the host's `data` event
 * sends); `move`, `copy` and `test` are ignored until the host sends them.
 */

import type { Json } from "@getorrery/bind";

type Obj = { [k: string]: Json };
const ROOTS = new WeakMap<object, Obj>();

/** Fold one frame into `store`'s data; whether it changed. */
export function foldData(store: object, frame: unknown): boolean {
  const f = frame as { type?: string; snapshot?: { ui?: unknown; data?: unknown }; delta?: { op: string; path: string; value?: unknown }[] };
  if (f.type === "STATE_SNAPSHOT" && f.snapshot?.ui !== undefined) {
    const d = f.snapshot.data;
    ROOTS.set(store, d !== null && typeof d === "object" && !Array.isArray(d) ? (structuredClone(d) as Obj) : {});
    return true;
  }
  if (f.type !== "STATE_DELTA" || !Array.isArray(f.delta)) return false;
  let changed = false;
  for (const op of f.delta) {
    if (op.path !== "/data" && !op.path.startsWith("/data/")) continue;
    if (!ROOTS.has(store)) ROOTS.set(store, {});
    changed = patch(ROOTS.get(store)!, op) || changed;
  }
  return changed;
}

const unescape = (s: string) => s.replaceAll("~1", "/").replaceAll("~0", "~");

function patch(root: Obj, op: { op: string; path: string; value?: unknown }): boolean {
  const tokens = op.path.split("/").slice(2).map(unescape);
  const last = tokens.pop();
  if (last === undefined) {
    if (op.op === "remove") for (const k of Object.keys(root)) delete root[k];
    else if (op.op === "add" || op.op === "replace") Object.assign(root, op.value as Obj);
    return true;
  }
  let parent: Json | undefined = root;
  for (const k of tokens) {
    parent = Array.isArray(parent) ? parent[Number(k)] : parent !== null && typeof parent === "object" ? parent[k] : undefined;
    if (parent === undefined || parent === null || typeof parent !== "object") return false;
  }
  if (Array.isArray(parent)) {
    const i = last === "-" ? parent.length : Number(last);
    if (op.op === "remove") parent.splice(i, 1);
    else if (op.op === "add") parent.splice(i, 0, op.value as Json);
    else if (op.op === "replace") parent[i] = op.value as Json;
    else return false;
    return true;
  }
  const o = parent as Obj;
  if (op.op === "remove") delete o[last];
  else if (op.op === "add" || op.op === "replace") o[last] = op.value as Json;
  else return false;
  return true;
}

/** The value at `pointer` (`/data/<owner>/<id>`, from the state root), or null. */
export function dataAt(store: object, pointer: string): Json {
  if (pointer !== "/data" && !pointer.startsWith("/data/")) return null;
  let v: Json | undefined = ROOTS.get(store) ?? {};
  for (const k of pointer.split("/").slice(2).map(unescape)) {
    v = Array.isArray(v) ? v[Number(k)] : v !== null && typeof v === "object" ? v[k] : undefined;
    if (v === undefined) return null;
  }
  return v ?? null;
}
