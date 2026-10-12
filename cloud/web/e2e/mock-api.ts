/**
 * cloud/server, mocked by route interception: an in-memory account with the
 * prototype's machines and sessions (design/CloudApp-00), answering
 * `/api/v1/*` with the server's shapes (cloud/server/README.md). The relay's
 * WebSocket is mocked too: a HelloAck, then a conformance scenario's frames.
 * No server, no relay, no network.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import type { Page, Route } from "@playwright/test";

const here = dirname(fileURLToPath(import.meta.url));
const CONFORMANCE = join(here, "../../../harness/clients/conformance");

export interface Key {
  key: string;
  value: unknown;
  secret: boolean;
  masked: string | null;
  updated_at: number;
}

export interface MockState {
  signedIn: boolean;
  machines: Record<string, unknown>[];
  sessions: Record<string, unknown>[];
  instances: Record<string, unknown>[];
  user: Key[];
  machineLayers: Record<string, Key[]>;
  /** Every write the app made: method, path, body. */
  writes: { method: string; path: string; body: unknown }[];
  /** How many polls a new instance takes per state. */
  provisionPolls: number;
  /** Frames the relay mock plays to an attached chat. */
  scenario: string;
  /** Whether `POST /sessions` exists (it does not on cloud/server yet). */
  canStartSessions: boolean;
  /** Stop the scenario after the first frame with this CUSTOM name (a consent left waiting). */
  stopAfter: string | null;
}

const NOW = () => Math.floor(Date.now() / 1000);

export function defaultState(): MockState {
  const now = NOW();
  return {
    signedIn: true,
    machines: [
      { id: "m-desk", name: "narut-desktop", kind: "computer", os: "Windows 11", size: "16 cores · 64 GB", node_version: "0.25.0", repos: ["kouji-dev/orrery", "kouji-dev/kouji-ui"], presence: "online", last_seen_at: now - 5, active_sessions: 2, created_at: now - 864000, instance: null },
      { id: "m-cloud1", name: "cloud-orrery-1", kind: "instance", os: "Ubuntu 24.04", size: "cx22", node_version: "0.25.0", repos: ["kouji-dev/orrery"], presence: "needs", last_seen_at: now - 3, active_sessions: 1, created_at: now - 11520, instance: { id: "i-1", state: "ready", monthly_cents: 835, currency: "EUR", region: "fsn1" } },
      { id: "m-build", name: "build-box", kind: "computer", os: "macOS 15", size: "M2 · 16 GB", node_version: "0.24.9", repos: ["kouji-dev/orrery"], presence: "offline", last_seen_at: now - 7200, active_sessions: 0, created_at: now - 864000, instance: null },
    ],
    sessions: [
      { machine_id: "m-cloud1", id: "api-refactor", title: "Wants to run pnpm add -D supertest", repo: "kouji-dev/orrery", agent: "main", state: "waiting", needs_you: true, updated_at: now - 40 },
      { machine_id: "m-desk", id: "docs-platform", title: "Writing docs/plans/03-cloud.md", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: now - 2 },
      { machine_id: "m-desk", id: "kouji-ui-tabs", title: "Left 2 review comments on keyboard support", repo: "kouji-dev/kouji-ui", agent: "reviewer", state: "done", needs_you: false, updated_at: now - 1080 },
    ],
    instances: [
      { id: "i-1", name: "cloud-orrery-1", size: "cx22", size_label: "Small", region: "fsn1", provider: "hetzner", provider_server_id: "1", ipv4: null, state: "ready", failure: null, machine_id: "m-cloud1", price: { provider_cents: 435, fee_cents: 400, monthly_cents: 835, currency: "EUR" }, created_at: now - 11520, destroyed_at: null },
    ],
    user: [
      { key: "providers.anthropic.apiKey", value: null, secret: true, masked: "••••x9Qa", updated_at: now - 86400 },
      { key: "providers.gemini.auth", value: "oauth", secret: false, masked: null, updated_at: now - 86400 },
      { key: "permissions.commit", value: "allow", secret: false, masked: null, updated_at: now - 86400 },
      { key: "agents.reviewer.model", value: "gemini/2.5-pro", secret: false, masked: null, updated_at: now - 86400 },
      { key: "agents.reviewer.prompt", value: "Reads diffs and leaves review comments. Never edits.", secret: false, masked: null, updated_at: now - 86400 },
    ],
    machineLayers: { "m-desk": [], "m-cloud1": [], "m-build": [{ key: "providers.ollama.baseUrl", value: "http://127.0.0.1:11434", secret: false, masked: null, updated_at: now - 86400 }] },
    writes: [],
    provisionPolls: 1,
    scenario: "ui-consent",
    canStartSessions: true,
    stopAfter: null,
  };
}

const SIZES = {
  currency: "EUR",
  regions: ["fsn1", "nbg1", "hel1"],
  sizes: [
    { id: "cx22", label: "Small", vcpu: 2, memory_gb: 4, disk_gb: 40, fits: "up to 2 agents at once", provider_cents: 435, fee_cents: 400, total_cents: 835, currency: "EUR" },
    { id: "cx32", label: "Medium", vcpu: 4, memory_gb: 8, disk_gb: 80, fits: "up to 5 agents at once", provider_cents: 809, fee_cents: 600, total_cents: 1409, currency: "EUR" },
    { id: "cx42", label: "Large", vcpu: 8, memory_gb: 16, disk_gb: 160, fits: "up to 10 agents at once", provider_cents: 1619, fee_cents: 900, total_cents: 2519, currency: "EUR" },
  ],
};

function isSecret(key: string): boolean {
  return /\.(apiKey|token|secret|password)$/.test(key);
}

function layerJson(keys: Key[], machine?: string, user?: Key[]): Record<string, unknown> {
  const out: Record<string, unknown> = { layer: machine ? "machine" : "user", keys, toml: "" };
  if (machine) {
    out["machine_id"] = machine;
    out["merged_toml"] = "";
    void user;
  }
  return out;
}

function put(keys: Key[], body: { key: string; value: unknown; secret?: boolean }): void {
  const secret = body.secret ?? isSecret(body.key);
  const k: Key = {
    key: body.key,
    value: secret ? null : body.value,
    secret,
    masked: secret ? `••••${String(body.value).slice(-4)}` : null,
    updated_at: NOW(),
  };
  const i = keys.findIndex((x) => x.key === body.key);
  if (i >= 0) keys[i] = k;
  else keys.push(k);
}

/** Install the API and relay mocks on `page`; returns the live state to assert on. */
export async function mockCloud(page: Page, patch: Partial<MockState> = {}): Promise<MockState> {
  const st: MockState = { ...defaultState(), ...patch };
  const polls: Record<string, number> = {};

  await page.route("**/api/v1/**", async (route: Route) => {
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname.replace(/^\/api\/v1/, "");
    const method = req.method();
    const body = req.postData() ? (JSON.parse(req.postData()!) as Record<string, unknown>) : null;
    const json = (status: number, data: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(data) });
    const err = (status: number, error: string, message: string) => json(status, { error, message });
    if (method !== "GET") st.writes.push({ method, path, body });

    if (path === "/auth/magic/start" && method === "POST") return route.fulfill({ status: 202, body: "" });
    if (path === "/auth/logout") {
      st.signedIn = false;
      return route.fulfill({ status: 204, body: "" });
    }
    if (path === "/instances/sizes") return json(200, SIZES);
    if (!st.signedIn) return err(401, "unauthorized", "Sign in to continue.");

    if (path === "/me") return json(200, { account: { id: "a1", email: "kouji.dev1@example.com", github_login: "kouji-dev", name: "Narut Dev", created_at: 0 }, scope: "web" });
    if (path === "/machines" && method === "GET") return json(200, { machines: st.machines });
    if (path === "/sessions" && method === "GET") return json(200, { sessions: st.sessions });
    if (path === "/sessions" && method === "POST") {
      if (!st.canStartSessions) return err(404, "not_found", "no route");
      const id = `session-${st.sessions.length + 1}`;
      st.sessions.unshift({ machine_id: body!["machine_id"], id, title: body!["prompt"] || "New session", repo: body!["repo"], agent: body!["agent"], state: "running", needs_you: false, updated_at: NOW() });
      return json(201, { machine_id: body!["machine_id"], id });
    }
    if (path === "/instances" && method === "GET") return json(200, { instances: st.instances.filter((i) => i["state"] !== "destroyed") });
    if (path === "/instances" && method === "POST") {
      const size = SIZES.sizes.find((z) => z.id === body!["size"])!;
      const inst = { id: `i-${st.instances.length + 1}`, name: body!["name"], size: size.id, size_label: size.label, region: body!["region"], provider: "hetzner", provider_server_id: null, ipv4: null, state: "creating", failure: null, machine_id: null, price: { provider_cents: size.provider_cents, fee_cents: size.fee_cents, monthly_cents: size.total_cents, currency: "EUR" }, created_at: NOW(), destroyed_at: null, steps: [] };
      st.instances.push(inst);
      return json(202, inst);
    }
    const inst = /^\/instances\/([^/]+)$/.exec(path);
    if (inst && method === "GET") {
      const i = st.instances.find((x) => x["id"] === inst[1]);
      if (!i) return err(404, "not_found", "instance not found");
      const n = (polls[inst[1]!] = (polls[inst[1]!] ?? 0) + 1);
      const order = ["creating", "installing", "joining", "ready"];
      const at = Math.min(order.length - 1, Math.floor(n / st.provisionPolls));
      i["state"] = order[at];
      if (i["state"] === "ready" && !i["machine_id"]) {
        const mid = `m-${String(i["name"])}`;
        i["machine_id"] = mid;
        st.machines.push({ id: mid, name: i["name"], kind: "instance", os: "Ubuntu 24.04", size: i["size"], node_version: "0.25.0", repos: [], presence: "online", last_seen_at: NOW(), active_sessions: 0, created_at: NOW(), instance: { id: i["id"], state: "ready", monthly_cents: (i["price"] as { monthly_cents: number }).monthly_cents, currency: "EUR", region: i["region"] } });
        st.machineLayers[mid] = [];
      }
      return json(200, { ...i, steps: [] });
    }
    if (/^\/instances\/[^/]+\/power-(off|on)$/.test(path)) return json(200, {});
    if (path === "/billing") {
      const items = st.instances.filter((i) => i["state"] !== "destroyed").map((i) => ({ instance_id: i["id"], instance_name: i["name"], size: i["size"], description: "instance", amount_cents: (i["price"] as { monthly_cents: number }).monthly_cents, currency: "EUR", started_at: 0 }));
      return json(200, { currency: "EUR", items, total_cents: items.reduce((n, x) => n + x.amount_cents, 0), next_invoice_date: "2026-11-01", provider: "mock" });
    }
    if (path === "/tokens") return json(200, { tokens: [{ id: "t1", scope: "web", label: "web", machine_id: null, created_at: 0, last_used_at: NOW(), expires_at: null, current: true }, { id: "t2", scope: "client", label: "iPhone · PWA", machine_id: null, created_at: 0, last_used_at: NOW() - 40, expires_at: null }] });

    if (path === "/config" && method === "GET") return json(200, layerJson(st.user));
    if (path === "/config" && method === "PUT") {
      if (!/^(providers|extensions|agents|permissions)\./.test(String(body!["key"]))) return err(400, "bad_section", `\`${String(body!["key"]).split(".")[0]}\` cannot be synced: the sections are providers, extensions, agents, permissions`);
      put(st.user, body as { key: string; value: unknown });
      return json(200, layerJson(st.user));
    }
    const uk = /^\/config\/keys\/(.+)$/.exec(path);
    if (uk && method === "DELETE") {
      st.user = st.user.filter((k) => k.key !== decodeURIComponent(uk[1]!));
      return route.fulfill({ status: 204, body: "" });
    }
    const mc = /^\/machines\/([^/]+)\/config$/.exec(path);
    if (mc) {
      const id = decodeURIComponent(mc[1]!);
      st.machineLayers[id] ??= [];
      if (method === "PUT") put(st.machineLayers[id]!, body as { key: string; value: unknown });
      return json(200, layerJson(st.machineLayers[id]!, id, st.user));
    }
    const mk = /^\/machines\/([^/]+)\/config\/keys\/(.+)$/.exec(path);
    if (mk && method === "DELETE") {
      const id = decodeURIComponent(mk[1]!);
      st.machineLayers[id] = (st.machineLayers[id] ?? []).filter((k) => k.key !== decodeURIComponent(mk[2]!));
      return route.fulfill({ status: 204, body: "" });
    }
    const pc = /^\/pair\/code\/(.+)$/.exec(path);
    if (pc) return json(200, { kind: "node", name: "studio-pc", os: "Windows 11", status: "pending", expires_at: NOW() + 600 });
    if (path === "/pair/approve") {
      st.machines.push({ id: "m-studio", name: "studio-pc", kind: "computer", os: "Windows 11", size: "8 cores · 32 GB", node_version: "0.25.0", repos: [], presence: "online", last_seen_at: NOW(), active_sessions: 0, created_at: NOW(), instance: null });
      return json(200, { status: "approved" });
    }
    return err(404, "not_found", `${method} ${path}: not mocked`);
  });

  await page.routeWebSocket(/\/relay\/attach/, (ws) => {
    let acked = false;
    ws.onMessage(() => {
      if (acked) return;
      acked = true;
      ws.send(JSON.stringify({ format: "json", protocol: "1.0" }));
      for (const f of frames(st.scenario)) {
        ws.send(JSON.stringify(f));
        if (st.stopAfter && (f as { name?: string }).name === st.stopAfter) break;
      }
    });
  });

  return st;
}

/** A conformance scenario's AG-UI frames (harness/clients/conformance/*.jsonl). */
export function frames(name: string): unknown[] {
  return readFileSync(join(CONFORMANCE, `${name}.jsonl`), "utf8")
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#"))
    .map((l) => JSON.parse(l) as Record<string, unknown>)
    .filter((v) => "ev" in v)
    .map((v) => v["ev"]);
}
