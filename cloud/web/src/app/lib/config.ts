/**
 * Reading `config.toml` keys out of the API's layers (harness decision 0003:
 * whatever the web app shows or sets is a key). A machine's effective value
 * is its user layer with its machine layer on top, exactly as the node merges
 * them (`GET /node/config`). Pure.
 */

import type { ConfigKey, ConfigLayer, ExtensionReport, Machine } from "../api/types";
import { DEFAULT_AGENT, PERMISSIONS, type PermissionValue, PROVIDERS } from "./catalog";

export type KeyMap = ReadonlyMap<string, ConfigKey>;

export function keyMap(layer: ConfigLayer | null | undefined): Map<string, ConfigKey> {
  return new Map((layer?.keys ?? []).map((k) => [k.key, k]));
}

/** User layer, then the machine layer on top. */
export function merged(user: ConfigLayer | null | undefined, machine: ConfigLayer | null | undefined): Map<string, ConfigKey> {
  const m = keyMap(user);
  for (const k of machine?.keys ?? []) m.set(k.key, k);
  return m;
}

/** A delivered key a machine's own `config.toml` keeps over Orrery Cloud's (platform decision 0007 §4). */
export interface Override {
  machineId: string;
  machine: string;
  key: string;
}

/**
 * The overrides the machines report for the keys `match` accepts: on every machine for the
 * user layer (`target` null), on that one machine otherwise.
 */
export function overridesOf(
  machines: readonly Machine[],
  target: string | null,
  match: (key: string) => boolean,
  pending: Readonly<Record<string, readonly { key: string }[]>> = {},
): Override[] {
  const out: Override[] = [];
  for (const m of machines) {
    if (target !== null && m.id !== target) continue;
    // A key with a local change awaiting an answer is drawn there, with its Sync / Use Cloud's (decision 0012).
    const asked = new Set((pending[m.id] ?? []).map((c) => c.key));
    for (const key of m.overrides ?? []) if (match(key) && !asked.has(key)) out.push({ machineId: m.id, machine: m.name, key });
  }
  return out;
}

export function extensionKey(id: string): string {
  return `extensions.${id}.enabled`;
}

/**
 * Every extension the node reported (`/node/register`, `/node/heartbeat`:
 * id, version, enabled) plus any a key names, the node's order first.
 */
export function extensionIds(keys: KeyMap, inventory: readonly ExtensionReport[] = []): string[] {
  const ids = inventory.map((e) => e.id);
  for (const k of keys.keys()) {
    const m = /^extensions\.([^.]+)\./.exec(k);
    if (m && !ids.includes(m[1]!)) ids.push(m[1]!);
  }
  return ids;
}

/** `extensions.<id>.enabled`, or what the node reported. */
export function extensionEnabled(keys: KeyMap, id: string, inventory: readonly ExtensionReport[] = []): boolean {
  const v = keys.get(extensionKey(id))?.value;
  if (typeof v === "boolean") return v;
  return inventory.find((e) => e.id === id)?.enabled ?? false;
}

export function extensionStates(keys: KeyMap, inventory: readonly ExtensionReport[] = []): Record<string, boolean> {
  const out: Record<string, boolean> = {};
  for (const id of extensionIds(keys, inventory)) out[id] = extensionEnabled(keys, id, inventory);
  return out;
}

/** Every machine's inventory in one list (the user layer's view): one row per id, the newest version. */
export function mergedInventory(lists: readonly (readonly ExtensionReport[])[]): ExtensionReport[] {
  const by = new Map<string, ExtensionReport>();
  for (const list of lists) {
    for (const e of list) {
      const had = by.get(e.id);
      if (!had || (e.version ?? "").localeCompare(had.version ?? "", undefined, { numeric: true }) > 0) by.set(e.id, e);
    }
  }
  return [...by.values()];
}

export function permission(keys: KeyMap, key: string): PermissionValue {
  const v = keys.get(key)?.value;
  if (v === "ask" || v === "allow" || v === "deny") return v;
  return PERMISSIONS.find((p) => p.key === key)?.fallback ?? "ask";
}

/** Where a provider is set: `cloud` (user layer), `machine` (that machine's layer) or nowhere. */
export type ProviderWhere = "cloud" | "machine" | "";

export interface ProviderStatus {
  id: string;
  where: ProviderWhere;
  /** The key the credential sits in, as the layer has it. */
  credential: ConfigKey | null;
  model: string | null;
}

function providerCredential(keys: KeyMap, id: string): ConfigKey | null {
  for (const f of ["apiKey", "auth", "baseUrl"]) {
    const k = keys.get(`providers.${id}.${f}`);
    if (k) return k;
  }
  // Any other key under the table still means "configured".
  for (const [name, k] of keys) if (name.startsWith(`providers.${id}.`)) return k;
  return null;
}

export function providerStatus(user: KeyMap, machine: KeyMap, id: string): ProviderStatus {
  const onMachine = providerCredential(machine, id);
  const inCloud = providerCredential(user, id);
  const where: ProviderWhere = onMachine ? "machine" : inCloud ? "cloud" : "";
  const model = (machine.get(`providers.${id}.model`)?.value ?? user.get(`providers.${id}.model`)?.value ?? null) as string | null;
  return { id, where, credential: onMachine ?? inCloud, model: typeof model === "string" ? model : null };
}

/** Provider ids a layer pair configures, catalogue order, for a machine card's "Providers" row. */
export function configuredProviders(user: KeyMap, machine: KeyMap): { id: string; synced: boolean }[] {
  const ids = new Set<string>(PROVIDERS.map((p) => p.id));
  for (const k of [...user.keys(), ...machine.keys()]) {
    const m = /^providers\.([^.]+)\./.exec(k);
    if (m) ids.add(m[1]!);
  }
  const out: { id: string; synced: boolean }[] = [];
  for (const id of ids) {
    const s = providerStatus(user, machine, id);
    if (s.where) out.push({ id, synced: s.where === "cloud" });
  }
  return out;
}

/** `anthropic · gemini (synced)`, or `none yet`. */
export function providersLine(list: { id: string; synced: boolean }[]): string {
  if (list.length === 0) return "none yet";
  const allSynced = list.every((p) => p.synced);
  const names = list.map((p) => p.id).join(" · ");
  return allSynced ? `${names} (synced)` : names;
}

export interface AgentDef {
  name: string;
  model: string | null;
  prompt: string | null;
  tools: string[];
  /** Declared by a key (false for the built-in default). */
  declared: boolean;
}

/** `[agents.<name>]` tables, plus `main` when none declares it. */
export function agents(keys: KeyMap): AgentDef[] {
  const by = new Map<string, AgentDef>();
  for (const [name, k] of keys) {
    const m = /^agents\.([^.]+)\.(.+)$/.exec(name);
    if (!m) continue;
    const a = by.get(m[1]!) ?? { name: m[1]!, model: null, prompt: null, tools: [], declared: true };
    if (m[2] === "model" && typeof k.value === "string") a.model = k.value;
    if (m[2] === "prompt" && typeof k.value === "string") a.prompt = k.value;
    if (m[2] === "tools" && Array.isArray(k.value)) a.tools = k.value.filter((t): t is string => typeof t === "string");
    by.set(a.name, a);
  }
  if (!by.has(DEFAULT_AGENT)) {
    by.set(DEFAULT_AGENT, { name: DEFAULT_AGENT, model: null, prompt: "The default agent. Plans, edits and runs tools.", tools: [], declared: false });
  }
  const list = [...by.values()];
  list.sort((a, b) => (a.name === DEFAULT_AGENT ? -1 : b.name === DEFAULT_AGENT ? 1 : a.name.localeCompare(b.name)));
  return list;
}

/** The profiles `[profile.<name>]` keys define, `default` first and always there (harness decision 0060 §3). */
export function profiles(keys: KeyMap): string[] {
  const names = new Set<string>();
  for (const name of keys.keys()) {
    const m = /^profile\.([^.]+)\./.exec(name);
    if (m && m[1] !== DEFAULT_PROFILE) names.add(m[1]!);
  }
  return [DEFAULT_PROFILE, ...[...names].sort()];
}

/** The profile a session runs when none is named. */
export const DEFAULT_PROFILE = "default";

export function boolKey(keys: KeyMap, key: string, fallback: boolean): boolean {
  const v = keys.get(key)?.value;
  return typeof v === "boolean" ? v : fallback;
}

/**
 * Whether a machine has a provider in effect (platform decision 0012 §7): what its node reports
 * (`machine.provider`) when the server sends it, else Cloud's layers for it, or a provider the
 * machine keeps locally (a pending local change).
 */
export function machineHasProvider(
  machine: Pick<Machine, "provider"> | undefined,
  user: ConfigLayer | null | undefined,
  machineLayer: ConfigLayer | null | undefined,
  local: readonly { key: string; shown: string | null }[] = [],
): boolean {
  if (machine && machine.provider !== undefined) return !!machine.provider;
  if (configuredProviders(keyMap(user), keyMap(machineLayer)).length > 0) return true;
  return local.some((c) => c.shown !== null && /^providers\.([^.]+\.(apiKey|auth|baseUrl)|default)$/.test(c.key));
}

/** The machines with local changes awaiting an answer (flows are answered on their own), for `target` or all. */
export function pendingLocal(
  machines: readonly Machine[],
  changes: Readonly<Record<string, readonly { key: string; origin: string }[]>>,
  target: string | null,
  match: (key: string) => boolean = () => true,
): { machineId: string; machine: string; keys: string[]; join: boolean }[] {
  const out: { machineId: string; machine: string; keys: string[]; join: boolean }[] = [];
  for (const m of machines) {
    if (target !== null && m.id !== target) continue;
    const list = (changes[m.id] ?? []).filter((c) => c.origin !== "flow" && match(c.key));
    if (list.length) out.push({ machineId: m.id, machine: m.name, keys: list.map((c) => c.key), join: list.some((c) => c.origin === "join") });
  }
  return out;
}
