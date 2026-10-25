/**
 * The `/api/v1` shapes, as `cloud/server` returns them (cloud/server/README.md
 * and `src/routes/*.rs`). Field names are the server's, unchanged.
 */

export interface Account {
  id: string;
  email: string | null;
  github_login: string | null;
  name: string | null;
  created_at: number;
  /** `EUR`, `USD`, … (`PATCH /me`); prices are billed in EUR and shown in this. */
  display_currency?: string;
}

/** `DELETE /account`: what went, and what could not (each with the provider's words). */
export interface CloseAccountResult {
  closed: true;
  destroyed: Record<string, number>;
  failures: { what: "instance" | "subscription"; id: string; name?: string; server_id?: string; error: string }[];
  kept: string;
}

/** A stored EUR amount in the person's display currency (`approximate` when converted). */
export interface DisplayMoney {
  currency: string;
  /** Minor units; for JPY, whole yen. */
  cents: number;
  rate: number;
  approximate: boolean;
}

export interface Me {
  account: Account;
  scope: "web" | "client" | "node";
  /** Where clients reach sessions: the relay, and the attach path this origin forwards to it. */
  relay?: { url: string; attach_base: string };
  push?: { vapid_public_key: string | null };
  billing?: { provider: string; card_required: boolean };
  currencies?: string[];
}

/** One extension a node reported (`/node/register`, `/node/heartbeat`). */
export interface ExtensionReport {
  id: string;
  version: string | null;
  enabled: boolean;
  kind: string | null;
}

/**
 * Work queued for a node, read back by `GET /machines/:id/commands/:cid`.
 * "Install from a source" is `install_extension {source}`: `running` from the
 * node's first line of output, `progress` holds the last 200 lines.
 */
export interface NodeCommand {
  id: string;
  machine_id: string;
  kind: string;
  args: Record<string, unknown>;
  state: "pending" | "running" | "done" | "failed";
  failure: string | null;
  progress: string[];
  created_at: number;
  started_at: number | null;
  done_at: number | null;
}

export type Presence = "online" | "offline" | "needs";
/** `hibernated`: held by its node, nothing running; the next message resumes it. */
export type SessionState = "running" | "waiting" | "done" | "failed" | "idle" | "hibernated";

export interface MachineInstanceRef {
  id: string;
  state: InstanceState;
  monthly_cents: number;
  currency: string;
  region: string;
}

export interface Machine {
  id: string;
  name: string;
  kind: "computer" | "instance";
  os: string | null;
  size: string | null;
  node_version: string | null;
  repos: string[];
  presence: Presence;
  last_seen_at: number | null;
  active_sessions: number;
  created_at: number;
  instance: MachineInstanceRef | null;
  /** What the node reported it has installed. */
  extensions?: ExtensionReport[];
  /** Live: what the node reported plus the time since. `null` offline. */
  uptime_s?: number | null;
  latency_ms?: number | null;
  /** Where it runs (the node's report, or an instance's region). */
  location?: string | null;
  restart_requested_at?: number | null;
  /**
   * Delivered config keys this machine's own `config.toml` keeps over Orrery Cloud's
   * (platform decision 0007 §4), as its node's heartbeat names them: key names, never values.
   */
  overrides?: string[];
  /**
   * The provider in effect on the machine, as its node reports it (platform plan 11); `null` when
   * it has none. Absent from older servers: the layers are read instead.
   */
  provider?: string | null;
  /** Only on `GET /machines/:id`. */
  sessions?: SessionSummary[];
  /** The host it runs on (plan 14, decision 0026). */
  host_id?: string;
}

/** `GET /hosts` (plan 14 "Wire"): a computer or an instance, with the machines on it. */
export interface Host {
  id: string;
  kind: "computer" | "instance";
  name: string;
  instance_id?: string | null;
  power?: "on" | "off";
  machines: Machine[];
}

/** `GET /config/history` (decision 0022): who changed a key, from where, and what it was before. */
export interface ConfigHistoryEntry {
  id: string;
  layer: "account" | "machine";
  machine_id: string | null;
  key: string;
  prev_shown: string | null;
  new_shown: string | null;
  secret: boolean;
  origin: "hand" | "flow" | "join" | "restore" | "web";
  by_machine_id: string | null;
  by_client: string | null;
  at: number;
}

/** `POST /sessions/:id/continue` (decision 0023 §4). */
export interface ContinueResult {
  action: "attach" | "powering_on" | "start_node";
  machine_id: string;
  instance_id?: string;
  /** `start_node`: what to run on the machine. */
  command?: string;
}

/** One `GET /events` message (decision 0024). `data` is the parsed JSON. */
export interface CloudEvent {
  id: string | null;
  kind: "machine" | "host" | "session" | "lease" | "config" | "reset" | string;
  data: Record<string, unknown>;
}

export interface SessionSummary {
  machine_id: string;
  id: string;
  title: string | null;
  repo: string | null;
  agent: string | null;
  state: SessionState;
  needs_you: boolean;
  updated_at: number;
  /** `/relay/attach/<machine>/<session>`, on this origin. */
  attach_url?: string;
  branch?: string | null;
  model?: string | null;
  tokens?: { input: number | null; output: number | null };
  cost_usd?: number | null;
  /** Every screen attached right now. */
  open_in?: string[];
  /** What the node counted (cloud/server/README.md, "Session metrics and logs"). */
  metrics?: SessionMetrics;
  /** Entries its node had not pushed to Cloud yet (decision 0013). */
  unsynced?: number | null;
}

/**
 * A session's move to another machine (platform decision 0014): `POST` /
 * `GET /sessions/:id/handoff`. `step` is the line a person reads as it goes.
 */
export interface Handoff {
  id: string;
  session_id: string;
  source: { machine_id: string; name: string };
  target: { machine_id: string; name: string };
  state: "asked" | "ready" | "claimed" | "done" | "failed";
  step: string | null;
  requested_by: string;
  untracked: "include" | "skip" | null;
  via: "bundle" | "ref" | "none" | "snapshot" | null;
  code: string | null;
  error: string | null;
  /** The files a refusal names. */
  detail: { files?: string[] } | null;
}

/**
 * `GET /sessions/kept`: a session Orrery Cloud keeps in full (platform decision 0013), listed
 * while its machine is offline too.
 */
export interface KeptSession {
  id: string;
  machine_id: string;
  machine_name: string;
  presence: Presence | "removed";
  /** The lease epoch: the cursor's first part. */
  epoch: number;
  lease: "held" | "expired";
  title: string | null;
  entries: number;
  last: { epoch: number; seq: number } | null;
  updated_at: number;
  /** Its machine is offline: the last time Cloud heard from it (epoch seconds). */
  offline_since?: number | null;
  /** Entries its node had not pushed yet, as its last heartbeat said. */
  unsynced?: number | null;
  forks: { machine_id: string; machine_name: string; epoch: number; entries: number; label: string; fork: string }[];
}

/** `GET /sessions/:machine/:session/metrics`, and each session row's `metrics`. */
export interface SessionMetrics {
  state?: SessionState;
  turns: number | null;
  tokens: { input: number | null; output: number | null };
  cost_usd: number | null;
  /** Epoch seconds. */
  started_at: number | null;
  duration_s: number | null;
  last_activity_at: number | null;
  /** Seconds since the last frame, when it is not running. */
  idle_s: number | null;
  /** The container's CPU now, percent of one core. */
  cpu_pct: number | null;
  mem_bytes: number | null;
  mem_limit_bytes: number | null;
  last_error: string | null;
  /** When the node last reported, epoch seconds. */
  reported_at: number;
}

/** One line of a session's log. */
export interface SessionLogLine {
  seq: number;
  /** Epoch seconds. */
  at: number;
  level: "error" | "warn" | "info" | "debug";
  /** `node` (its events), `setup` (container setup output), `serve` (the serve's stderr). */
  source: string;
  text: string;
}

/** `GET /sessions/:machine/:session/logs`. */
export interface SessionLogs {
  lines: SessionLogLine[];
  /** The newest `seq` stored: pass it back as `since`. */
  next: number | null;
  /** The node was asked for newer lines; ask again in a moment. */
  refreshing: boolean;
  /** Why there may be nothing new (machine offline, node too old). */
  note: string | null;
}

export interface ConfigKey {
  key: string;
  /** `null` for a secret: it is never returned. */
  value: unknown;
  secret: boolean;
  /** `••••wxyz` for a secret. */
  masked: string | null;
  updated_at: number;
}

export interface ConfigLayer {
  layer: "user" | "machine";
  keys: ConfigKey[];
  toml: string;
  machine_id?: string;
  merged_toml?: string;
}

export type InstanceState = "creating" | "installing" | "joining" | "ready" | "off" | "failed" | "destroyed";

export interface InstanceSize {
  id: string;
  label: string;
  /** The provider's server type the VPS is created as (Hetzner `cx23`); the catalogue is `CLOUD_SIZES`. */
  server_type?: string;
  vcpu: number;
  memory_gb: number;
  disk_gb: number;
  fits: string;
  provider_cents: number;
  fee_cents: number;
  total_cents: number;
  currency: string;
  display?: DisplayMoney;
}

export interface Sizes {
  sizes: InstanceSize[];
  regions: string[];
  currency: string;
  display_currency?: string;
  display_currencies?: string[];
  /** Stripe is on and no card is on file yet: creating an instance answers 402. */
  card_required?: boolean;
}

export interface SshKeyRef {
  id: string;
  name: string;
  fingerprint: string;
}

export interface SshKey extends SshKeyRef {
  public_key: string;
  created_at: number;
}

export interface InstanceStep {
  seq: number;
  state: string;
  detail: string;
  at: number;
}

export interface Instance {
  id: string;
  name: string;
  size: string;
  size_label: string | null;
  server_type?: string | null;
  region: string;
  provider: string;
  provider_server_id: string | null;
  ipv4: string | null;
  state: InstanceState;
  failure: string | null;
  machine_id: string | null;
  price: { provider_cents: number; fee_cents: number; monthly_cents: number; currency: string; display?: DisplayMoney };
  ssh_keys?: SshKeyRef[];
  created_at: number;
  destroyed_at: number | null;
  /** Only on `GET /instances/:id`. */
  steps?: InstanceStep[];
}

export interface BillingItem {
  instance_id: string;
  instance_name: string | null;
  size: string | null;
  description: string;
  amount_cents: number;
  currency: string;
  started_at: number;
  display?: DisplayMoney;
}

export interface Card {
  brand: string;
  last4: string;
  exp_month: number;
  exp_year: number;
  updated_at: number;
}

export interface Billing {
  currency: string;
  items: BillingItem[];
  total_cents: number;
  display?: DisplayMoney;
  next_invoice_date: string;
  provider: string;
  card?: Card | null;
  card_required?: boolean;
  /** `ok`, `past_due`, or null before any billing. */
  status?: string | null;
}

export interface Token {
  id: string;
  scope: "web" | "client" | "node";
  label: string | null;
  machine_id: string | null;
  created_at: number;
  last_used_at: number | null;
  expires_at: number | null;
  current?: boolean;
}

export interface PairInfo {
  kind: "node" | "client";
  name: string;
  os: string | null;
  status: string;
  expires_at: number;
  /** When the device asked (epoch seconds). */
  started_at: number;
  /** The address the device asked from; `null` when the server could not tell. */
  source_ip: string | null;
  /** Plan 14: an offline machine on the same computer and home that this one would replace; approve with `take_over`. */
  take_over?: { machine_id: string; machine_name: string } | null;
}

/** `POST /sessions`: the node is told through the relay's hint and starts it. */
export interface StartSession {
  machine_id: string;
  repo: string;
  agent: string;
  /** The first message (required). */
  prompt: string;
  branch?: string;
  model?: string;
  /** The profile it runs (platform decision 0017 §3); absent is `default`. */
  profile?: string;
}

export interface StartedSession {
  machine_id: string;
  id: string;
  state: "starting";
  attach_url: string;
  /** false: the relay could not reach the node now; it starts at the next heartbeat. */
  woken: boolean;
}

/** One config key in a batch save (`PUT /config` `{keys, delete}`): all or nothing. */
export interface KeyWrite {
  key: string;
  value: unknown;
  secret?: boolean;
}

/** `POST /pair/start` (RFC 8628). */
export interface PairStart {
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
}

/** `POST /pair/poll` once approved, for a client. */
/** `POST /relay/ticket`: a client token for one machine (and session), for 60 seconds. */
export interface RelayTicket {
  ticket: string;
  expires_in: number;
  machine_id: string;
  session_id: string | null;
  attach_ws_url: string;
}

export interface PairToken {
  token_type: "bearer";
  access_token: string;
  scope: "client" | "node";
  account_id: string;
}

/** Every server error: `{ error, message }`; the message says what to do. */
export interface ApiErrorBody {
  error: string;
  message: string;
}

/**
 * A local change (platform decision 0012, plan 11 "Wire"): a user-layer key on a joined machine
 * whose value is not what Orrery Cloud delivered. Values are shown, never sent: a secret is
 * `••••` + its last 4.
 */
export interface LocalChange {
  key: string;
  kind: "added" | "changed" | "removed";
  /** The machine's value as shown; `null` when it removed the key. */
  shown: string | null;
  secret: boolean;
  /** `join`: found when the machine joined; `hand`: typed into its config.toml; `flow`: a setup flow (answered on its own). */
  origin: "join" | "hand" | "flow";
  /** Orrery Cloud's value as shown; `null` when Cloud has none. */
  cloud: string | null;
  /** When the node reported it, epoch seconds. */
  seen_at: number;
}

/** `GET /machines/:id/changes`, and the answer to a resolve (what is left). */
export interface MachineChanges {
  machine_id: string;
  changes: LocalChange[];
}

/**
 * `POST /machines/:id/changes/resolve`: per key, **Sync to Cloud** (`upload`) or **Use Cloud's**
 * (`use_cloud`); a key in neither stays pending. `scope` `machine` keeps an upload to this
 * machine's layer ("this machine only").
 */
export interface ResolveChanges {
  upload: string[];
  use_cloud: string[];
  scope?: "account" | "machine";
}
