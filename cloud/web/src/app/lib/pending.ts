/**
 * The pending change on Extensions & agents: what the toggles changed against
 * what the layer holds, as the `config.toml` diff shown before saving
 * (design/Cloud-02 "pending change") and as the key writes saving makes.
 * Pure.
 */

import { extensionKey } from "./config";

export interface ExtChange {
  id: string;
  from: boolean;
  to: boolean;
}

export interface DiffLine {
  text: string;
  kind: "ctx" | "add" | "del";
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

/** ` [extensions.web-search]` / `-enabled = false` / `+enabled = true`, per change. */
export function pendingDiff(changes: readonly ExtChange[]): DiffLine[] {
  return changes.flatMap((c) => [
    { text: ` [extensions.${c.id}]`, kind: "ctx" as const },
    { text: `-enabled = ${c.from}`, kind: "del" as const },
    { text: `+enabled = ${c.to}`, kind: "add" as const },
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
