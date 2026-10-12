/**
 * View models: what a machine card, a session row and the shell's counters
 * show, built from the API's records (design/CloudApp-00 `machineView`,
 * `sessionView`). Pure.
 */

import type { ConfigLayer, Instance, InstanceSize, Machine, SessionState, SessionSummary } from "../api/types";
import { configuredProviders, keyMap, providersLine } from "./config";
import { ago, money, monthly, plural } from "./format";

/** A presence or session state, as the dot and its label draw it (design/Cloud-01 §02). */
export type DotState = "online" | "needs" | "offline" | "running" | "waiting" | "done" | "failed" | "idle";

export interface MachineView {
  id: string;
  name: string;
  kind: "computer" | "instance";
  isInstance: boolean;
  presence: "online" | "needs" | "offline";
  stateLabel: string;
  os: string;
  where: string;
  size: string;
  sessions: number;
  providers: string;
  repos: string[];
  repoList: string;
  /** `€8.35/mo`, instances only. */
  price: string;
  monthlyCents: number;
  currency: string;
  priceDetail: string;
  node: string;
  seen: string;
  instanceId: string | null;
  instanceState: string | null;
}

export interface SessionView {
  key: string;
  id: string;
  machine: string;
  machineName: string;
  repo: string;
  title: string;
  agent: string;
  state: SessionState;
  label: string;
  needsYou: boolean;
  last: string;
  onInstance: boolean;
}

const STATE_LABEL: Record<SessionState, string> = {
  waiting: "waiting for you",
  running: "running",
  done: "done",
  failed: "failed",
  idle: "idle",
};

const PRESENCE_LABEL = { online: "online", needs: "needs you", offline: "offline" } as const;

export function sizeSpec(z: InstanceSize): string {
  return `${z.vcpu} vCPU · ${z.memory_gb} GB · ${z.disk_gb} GB`;
}

export interface ViewInputs {
  machines: readonly Machine[];
  instances: readonly Instance[];
  sizes: readonly InstanceSize[];
  user: ConfigLayer | null;
  machineConfigs: Readonly<Record<string, ConfigLayer>>;
  now?: number;
}

export function machineView(m: Machine, inp: ViewInputs): MachineView {
  const now = inp.now ?? Date.now() / 1000;
  const inst = m.instance ? inp.instances.find((i) => i.id === m.instance!.id) ?? null : null;
  const size = inst ? inp.sizes.find((z) => z.id === inst.size) ?? null : null;
  const isInstance = m.kind === "instance";
  const providers = providersLine(configuredProviders(keyMap(inp.user), keyMap(inp.machineConfigs[m.id])));
  const currency = m.instance?.currency ?? "EUR";
  const monthlyCents = m.instance?.monthly_cents ?? 0;
  let sizeLine = m.size ?? "—";
  if (isInstance && size) sizeLine = `${size.label} · ${size.vcpu} vCPU · ${size.memory_gb} GB`;
  let priceDetail = "yours";
  if (isInstance && inst) {
    priceDetail = `Hetzner ${inst.size.toUpperCase()} ${money(inst.price.provider_cents, currency)} + service ${money(inst.price.fee_cents, currency)}`;
  }
  return {
    id: m.id,
    name: m.name,
    kind: m.kind,
    isInstance,
    presence: m.presence,
    stateLabel: PRESENCE_LABEL[m.presence],
    os: m.os ?? "—",
    where: isInstance ? `Hetzner · ${m.instance?.region ?? inst?.region ?? "—"}` : "your computer",
    size: sizeLine,
    sessions: m.active_sessions,
    providers,
    repos: m.repos,
    repoList: m.repos.join(", ") || "—",
    price: isInstance ? monthly(monthlyCents, currency) : "",
    monthlyCents: isInstance ? monthlyCents : 0,
    currency,
    priceDetail,
    node: m.node_version ?? "—",
    seen: m.presence === "offline" ? (m.last_seen_at ? `last seen ${ago(m.last_seen_at, now)} ago` : "never seen") : ago(m.last_seen_at, now),
    instanceId: m.instance?.id ?? null,
    instanceState: m.instance?.state ?? null,
  };
}

export function sessionView(s: SessionSummary, machines: readonly Machine[], now: number = Date.now() / 1000): SessionView {
  const m = machines.find((x) => x.id === s.machine_id);
  const state: SessionState = s.needs_you ? "waiting" : s.state;
  return {
    key: `${s.machine_id}/${s.id}`,
    id: s.id,
    machine: s.machine_id,
    machineName: m?.name ?? s.machine_id,
    repo: s.repo ?? "—",
    title: s.title ?? s.id,
    agent: s.agent ?? "main",
    state,
    label: STATE_LABEL[state],
    needsYou: s.needs_you || state === "waiting",
    last: ago(s.updated_at, now),
    onInstance: m?.kind === "instance",
  };
}

export interface RepoGroup {
  repo: string;
  sessions: SessionView[];
}

/** Sessions grouped by repo, first-seen order (the sidebar's "Sessions · by repo"). */
export function byRepo(sessions: readonly SessionView[]): RepoGroup[] {
  const out: RepoGroup[] = [];
  for (const s of sessions) {
    let g = out.find((r) => r.repo === s.repo);
    if (!g) {
      g = { repo: s.repo, sessions: [] };
      out.push(g);
    }
    g.sessions.push(s);
  }
  return out;
}

/** The status bar: `2 of 3 machines online`. */
export function onlineLabel(machines: readonly MachineView[]): string {
  const on = machines.filter((m) => m.presence !== "offline").length;
  return `${on} of ${plural(machines.length, "machine")} online`;
}

/** The status bar: `1 instance · €8.35/mo`. */
export function instancesLabel(machines: readonly MachineView[]): string {
  const inst = machines.filter((m) => m.isInstance);
  const total = inst.reduce((n, m) => n + m.monthlyCents, 0);
  const currency = inst[0]?.currency ?? "EUR";
  return `${plural(inst.length, "instance")} · ${monthly(total, currency)}`;
}

/** The highest node version among the machines, for the status bar. */
export function newestNode(machines: readonly Machine[]): string | null {
  const vs = machines.map((m) => m.node_version).filter((v): v is string => !!v);
  if (vs.length === 0) return null;
  return vs.sort((a, b) => b.localeCompare(a, undefined, { numeric: true }))[0]!;
}
