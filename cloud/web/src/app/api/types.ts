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
}

export interface Me {
  account: Account;
  scope: "web" | "client" | "node";
}

export type Presence = "online" | "offline" | "needs";
export type SessionState = "running" | "waiting" | "done" | "failed" | "idle";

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
  /** Only on `GET /machines/:id`. */
  sessions?: SessionSummary[];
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
  vcpu: number;
  memory_gb: number;
  disk_gb: number;
  fits: string;
  provider_cents: number;
  fee_cents: number;
  total_cents: number;
  currency: string;
}

export interface Sizes {
  sizes: InstanceSize[];
  regions: string[];
  currency: string;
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
  region: string;
  provider: string;
  provider_server_id: string | null;
  ipv4: string | null;
  state: InstanceState;
  failure: string | null;
  machine_id: string | null;
  price: { provider_cents: number; fee_cents: number; monthly_cents: number; currency: string };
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
}

export interface Billing {
  currency: string;
  items: BillingItem[];
  total_cents: number;
  next_invoice_date: string;
  provider: string;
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
}

/**
 * `POST /api/v1/sessions` is NOT in cloud/server yet: starting a session goes
 * through the relay (platform plan 02). The web app sends this shape; the
 * server answers 404 today, which the dialog reports in words.
 */
export interface StartSession {
  machine_id: string;
  repo: string;
  agent: string;
  prompt: string;
}

export interface StartedSession {
  machine_id: string;
  id: string;
}

/** Every server error: `{ error, message }`; the message says what to do. */
export interface ApiErrorBody {
  error: string;
  message: string;
}
