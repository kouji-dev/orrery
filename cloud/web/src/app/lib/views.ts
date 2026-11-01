/**
 * View models: what a machine card, a session row and the shell's counters
 * show, built from the API's records (design/CloudApp-00 `machineView`,
 * `sessionView`). Pure.
 */

import type { ConfigLayer, DisplayMoney, ExtensionReport, Instance, InstanceSize, Machine, SessionState, SessionSummary } from "../api/types";
import { DEFAULT_AGENT } from "./catalog";
import { configuredProviders, keyMap, providersLine } from "./config";
import { metricsLine } from "./activity";
import { ago, duration, money, monthly, plural, shownMonthly } from "./format";

/** A presence or session state, as the dot and its label draw it (design/Cloud-01 §02). */
export type DotState = "online" | "needs" | "offline" | "running" | "waiting" | "done" | "failed" | "idle" | "hibernated";

/** The `@getorrery/ui` dot state a Cloud state draws as (`<orr-dot [state]="dot(x)" [pulse]="pulses(x)">`). */
export function orrDot(s: DotState): "online" | "offline" | "running" | "waiting" | "done" | "blocked" | "idle" {
  if (s === "needs") return "waiting";
  if (s === "failed") return "blocked";
  if (s === "hibernated") return "offline";
  return s;
}

/** Running, and anything waiting for a person, pulses (design/CloudApp-00 `pulse`). */
export function dotPulses(s: DotState): boolean {
  return s === "running" || s === "waiting" || s === "needs";
}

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
  /** `€8.35/mo` (or `≈$9.02/mo` in the person's currency), instances only. */
  price: string;
  monthlyCents: number;
  currency: string;
  /** The monthly price in the display currency, when the server sent it. */
  display: DisplayMoney | null;
  priceDetail: string;
  node: string;
  seen: string;
  instanceId: string | null;
  instanceState: string | null;
  /** What the node reported it has installed, with versions. */
  extensions: ExtensionReport[];
  uptime: string;
  latency: string;
  location: string;
  /** A restart was asked and the node has not come back since. */
  restarting: boolean;
}

export interface SessionView {
  key: string;
  id: string;
  machine: string;
  machineName: string;
  repo: string;
  title: string;
  agent: string;
  state: SessionViewState;
  label: string;
  needsYou: boolean;
  last: string;
  onInstance: boolean;
  /** Where the chat attaches (`/relay/attach/<machine>/<session>`). */
  attachUrl: string;
  branch: string | null;
  model: string | null;
  /** Screens attached right now. */
  openIn: string[];
  /** `12.4k in · 3.1k out · $0.08`, or `""`. */
  usage: string;
  /** `3 turns · 12m · 37% cpu · 512 MB`, or `""`. */
  metrics: string;
}

/** A session as drawn: its own state, or `offline` while its machine is (platform decision 0013 §7, design/CloudApp-00). */
export type SessionViewState = SessionState | "offline";

const STATE_LABEL: Record<SessionViewState, string> = {
  waiting: "waiting for you",
  running: "running",
  done: "done",
  failed: "failed",
  idle: "idle",
  hibernated: "hibernated · the next message resumes it",
  offline: "node offline · kept in Cloud",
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
    priceDetail = `Hetzner ${(inst.server_type ?? inst.size).toUpperCase()} ${money(inst.price.provider_cents, currency)} + service ${money(inst.price.fee_cents, currency)}`;
    if (inst.price.display?.approximate) priceDetail += ` · billed ${monthly(inst.price.monthly_cents, currency)}`;
  }
  const display = inst?.price.display ?? null;
  const restarting = !!m.restart_requested_at && (m.last_seen_at == null || m.last_seen_at < m.restart_requested_at || now - m.restart_requested_at < 60);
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
    price: isInstance ? shownMonthly(display, monthlyCents, currency) : "",
    monthlyCents: isInstance ? monthlyCents : 0,
    currency,
    display: isInstance ? display : null,
    priceDetail,
    node: m.node_version ?? "—",
    seen: m.presence === "offline" ? (m.last_seen_at ? `last seen ${ago(m.last_seen_at, now)} ago` : "never seen") : ago(m.last_seen_at, now),
    instanceId: m.instance?.id ?? null,
    instanceState: m.instance?.state ?? null,
    extensions: m.extensions ?? [],
    uptime: m.presence === "offline" ? "—" : duration(m.uptime_s),
    latency: m.latency_ms == null ? "—" : `${m.latency_ms} ms`,
    location: m.location ?? (isInstance ? (m.instance?.region ?? "—") : "—"),
    restarting: m.presence !== "offline" && restarting,
  };
}

export function sessionView(s: SessionSummary, machines: readonly Machine[], now: number = Date.now() / 1000): SessionView {
  const m = machines.find((x) => x.id === s.machine_id);
  const state: SessionViewState = m?.presence === "offline" ? "offline" : s.needs_you ? "waiting" : s.state;
  return {
    key: `${s.machine_id}/${s.id}`,
    id: s.id,
    machine: s.machine_id,
    machineName: m?.name ?? s.machine_id,
    repo: s.repo ?? "—",
    title: s.title ?? s.id,
    agent: s.agent ?? DEFAULT_AGENT,
    state,
    label: STATE_LABEL[state],
    needsYou: s.needs_you || state === "waiting",
    last: ago(s.updated_at, now),
    onInstance: m?.kind === "instance",
    attachUrl: s.attach_url ?? `/relay/attach/${encodeURIComponent(s.machine_id)}/${encodeURIComponent(s.id)}`,
    branch: s.branch ?? null,
    model: s.model ?? null,
    openIn: s.open_in ?? [],
    usage: usageLine(s),
    metrics: metricsLine(s.metrics),
  };
}

export function kilo(n: number): string {
  return n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n);
}

/** `12.4k in · 3.1k out · $0.08`: what a session used, when the node reported it. */
export function usageLine(s: Pick<SessionSummary, "tokens" | "cost_usd">): string {
  const parts: string[] = [];
  if (s.tokens?.input != null) parts.push(`${kilo(s.tokens.input)} in`);
  if (s.tokens?.output != null) parts.push(`${kilo(s.tokens.output)} out`);
  if (s.cost_usd != null) parts.push(`$${s.cost_usd.toFixed(2)}`);
  return parts.join(" · ");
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
  return `${plural(inst.length, "instance")} · ${totalMonthly(inst)}`;
}

/** The monthly total of some instances, in the display currency when every one has it. */
export function totalMonthly(inst: readonly Pick<MachineView, "monthlyCents" | "currency" | "display">[]): string {
  const total = inst.reduce((n, m) => n + m.monthlyCents, 0);
  const currency = inst[0]?.currency ?? "EUR";
  const d = inst.map((m) => m.display);
  if (inst.length > 0 && d.every((x) => x && x.currency === d[0]!.currency)) {
    const first = d[0]!;
    return shownMonthly({ ...first, cents: d.reduce((n, x) => n + x!.cents, 0) }, total, currency);
  }
  return monthly(total, currency);
}

/** The highest node version among the machines, for the status bar. */
export function newestNode(machines: readonly Machine[]): string | null {
  const vs = machines.map((m) => m.node_version).filter((v): v is string => !!v);
  if (vs.length === 0) return null;
  return vs.sort((a, b) => b.localeCompare(a, undefined, { numeric: true }))[0]!;
}
