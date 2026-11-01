/**
 * The pending change on Extensions & agents: what the toggles changed against
 * what the layer holds, as the `config.toml` diff shown before saving
 * (design/Cloud-02 "pending change") and as the key writes saving makes.
 * Pure.
 */

import type { DiffLine } from "@getorrery/ui";

import { extensionKey } from "./config";

export interface ExtChange {
  id: string;
  from: boolean;
  to: boolean;
}

/** The ids whose draft differs from what is saved, in draft order. */
export function pendingChanges(saved: Readonly<Record<string, boolean>>, draft: Readonly<Record<string, boolean>>): ExtChange[] {
  const out: ExtChange[] = [];
  for (const id of Object.keys(draft)) {
    const to = !!draft[id];
    const from = !!saved[id];
    if (to !== from) out.push({ id, from, to });
  }
  return out;
}

/** ` [extensions.web-search]` / `-enabled = false` / `+enabled = true`, per change, as `orr-diff` lines. */
export function pendingDiff(changes: readonly ExtChange[]): DiffLine[] {
  return changes.flatMap((c): DiffLine[] => [
    { t: "ctx", text: `[extensions.${c.id}]` },
    { t: "del", text: `enabled = ${c.from}` },
    { t: "add", text: `enabled = ${c.to}` },
  ]);
}

/** `1 change to save`, `2 changes to save`. */
export function pendingLabel(n: number): string {
  return `${n} ${n === 1 ? "change" : "changes"} to save`;
}

/** The key writes that saving makes: one `PUT` per key. */
export function pendingWrites(changes: readonly ExtChange[]): { key: string; value: boolean }[] {
  return changes.map((c) => ({ key: extensionKey(c.id), value: c.to }));
}

/** The key line under an extension row: `[extensions.git] enabled = true`. */
export function extensionKeyLine(id: string, on: boolean): string {
  return `[extensions.${id}] enabled = ${on}`;
}

/** A string key the Agent defaults group changed. */
export interface KeyChange {
  key: string;
  from: string;
  to: string;
}

/** `[providers] default = "a"` → `"b"`, `[providers.x] model = …`, as `orr-diff` lines. */
export function defaultsDiff(changes: readonly KeyChange[]): DiffLine[] {
  return changes.flatMap((c): DiffLine[] => {
    const at = c.key.lastIndexOf(".");
    const table = c.key.slice(0, at);
    const name = c.key.slice(at + 1);
    const out: DiffLine[] = [{ t: "ctx", text: `[${table}]` }];
    if (c.from) out.push({ t: "del", text: `${name} = ${JSON.stringify(c.from)}` });
    if (c.to) out.push({ t: "add", text: `${name} = ${JSON.stringify(c.to)}` });
    return out;
  });
}

/** The key writes the Agent defaults changes make. An empty `to` is a removal, not a write. */
export function defaultsWrites(changes: readonly KeyChange[]): { key: string; value: string }[] {
  return changes.filter((c) => c.to).map((c) => ({ key: c.key, value: c.to }));
}

/** The keys the Agent defaults changes remove (`to` empty: back to the provider's default). */
export function defaultsRemovals(changes: readonly KeyChange[]): string[] {
  return changes.filter((c) => !c.to).map((c) => c.key);
}
