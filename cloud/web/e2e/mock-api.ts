/**
 * cloud/server, mocked by route interception: an in-memory account with the
 * prototype's machines and sessions (design/CloudApp-00), answering
 * `/api/v1/*` with the server's shapes (cloud/server/README.md, API
 * additions). Like the server, a cookie-authenticated write without the
 * `orrery_csrf` cookie's value in `X-CSRF-Token` is refused (403 `csrf`).
 * The relay's WebSocket is mocked too: it checks the client token the app
 * minted (pair start → approve → poll), then a HelloAck and a conformance
 * scenario's frames. No server, no relay, no network.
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

/** A local change as `GET /machines/:id/changes` lists it (platform plan 11). */
export interface Change {
  key: string;
  kind: "added" | "changed" | "removed";
  shown: string | null;
  secret: boolean;
  origin: "join" | "hand" | "flow";
  cloud: string | null;
  seen_at: number;
}

/** A `GET /config/history` row (decision 0022). */
export interface HistoryRow {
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

export interface MockState {
  signedIn: boolean;
  machines: Record<string, unknown>[];
  sessions: Record<string, unknown>[];
  instances: Record<string, unknown>[];
  user: Key[];
  machineLayers: Record<string, Key[]>;
  /** Codes that may be tried before the mock answers 429. */
  codeTries: number;
  /** Every write the app made: method, path, body. */
  writes: { method: string; path: string; body: unknown }[];
  /** How many polls a new instance takes per state. */
  provisionPolls: number;
  /** Frames the relay mock plays to an attached chat. */
  scenario: string;
  /** Or these frames as they are (a scripted session), instead of the scenario's. */
  streamFrames: unknown[] | null;
  /** What `workspace.read` answers, by path: the staged (`base`) and the working side. */
  workspaceFiles: Record<string, { base: string; now: string }>;
  /** Machines `POST /sessions` answers 409 `machine_offline` for (gone offline since the list loaded). */
  offlineOnStart: string[];
  /** Hellos the relay mock received (the token rides in them). */
  hellos: Record<string, unknown>[];
  /** Writes refused for a missing or wrong CSRF token. */
  csrfRefused: number;
  /** The account's display currency (`PATCH /me`). */
  currency: string;
  /** Stop the scenario after the first frame with this CUSTOM name (a consent left waiting). */
  stopAfter: string | null;
  /** "Install from a source" commands: the machine, the source, how often it was read back. */
  installs: Record<string, { machine: string; source: string; polls: number }>;
  /** A machine paired at `/pair/approve` stays offline for this many `GET /machines` (its node not started yet). */
  pairOnlineAfter: number;
  /** Each machine's local changes awaiting an answer; `null` answers 404 (a server without the route). */
  changes: Record<string, Change[]> | null;
  /** `GET /hosts` (plan 14); `null` answers 404 (a server without the route). */
  hosts: Record<string, unknown>[] | null;
  /** `GET /config/history`, newest first; a restore adds a row. */
  history: HistoryRow[];
  /** The events `GET /events` replays after `Last-Event-ID`: push one and the app sees it on its next connect. */
  events: { id: number; kind: string; data: Record<string, unknown> }[];
  /** What `POST /sessions/:id/continue` answers, by session; the default is `attach` on the session's machine. */
  continueAs: Record<string, Record<string, unknown>>;
  /** An offline machine the pair page offers to replace (`PairInfo.take_over`). */
  takeOver: { machine_id: string; machine_name: string } | null;
  /** `GET /sessions/kept` (platform decision 0013): sessions Cloud keeps in full. */
  kept: Record<string, unknown>[];
  /** Each kept session's log, every entry; `GET /sessions/:id/log` pages it after `after`. */
  keptLog: Record<string, { epoch: number; seq: number; kind: string; key: string; hash: string; at: number; body: unknown }[]>;
}

const NOW = () => Math.floor(Date.now() / 1000);

export function defaultState(): MockState {
  const now = NOW();
  return {
    signedIn: true,
    machines: [
      { id: "m-desk", name: "narut-desktop", kind: "computer", os: "Windows 11", size: "16 cores · 64 GB", node_version: "0.25.0", repos: ["kouji-dev/orrery", "kouji-dev/kouji-ui"], presence: "online", last_seen_at: now - 5, active_sessions: 2, created_at: now - 864000, instance: null, extensions: EXT, uptime_s: 93_600, latency_ms: 18, location: "Paris, FR", restart_requested_at: null },
      { id: "m-cloud1", name: "cloud-orrery-1", kind: "instance", os: "Ubuntu 24.04", size: "cx22", node_version: "0.25.0", repos: ["kouji-dev/orrery"], presence: "needs", last_seen_at: now - 3, active_sessions: 1, created_at: now - 11520, instance: { id: "i-1", state: "ready", monthly_cents: 835, currency: "EUR", region: "fsn1" }, extensions: EXT, uptime_s: 11_000, latency_ms: 31, location: "fsn1", restart_requested_at: null },
      { id: "m-build", name: "build-box", kind: "computer", os: "macOS 15", size: "M2 · 16 GB", node_version: "0.24.9", repos: ["kouji-dev/orrery"], presence: "offline", last_seen_at: now - 7200, active_sessions: 0, created_at: now - 864000, instance: null, extensions: [], uptime_s: null, latency_ms: null, location: null, restart_requested_at: null },
    ],
    sessions: [
      { machine_id: "m-cloud1", id: "api-refactor", title: "Wants to run pnpm add -D supertest", repo: "kouji-dev/orrery", agent: "main", state: "waiting", needs_you: true, updated_at: now - 40 },
      { machine_id: "m-desk", id: "docs-platform", title: "Writing docs/plans/03-cloud.md", repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: now - 2 },
      { machine_id: "m-desk", id: "kouji-ui-tabs", title: "Left 2 review comments on keyboard support", repo: "kouji-dev/kouji-ui", agent: "reviewer", state: "done", needs_you: false, updated_at: now - 1080 },
    ],
    instances: [
      { id: "i-1", name: "cloud-orrery-1", size: "cx22", size_label: "Small", region: "fsn1", provider: "hetzner", provider_server_id: "1", ipv4: null, state: "ready", failure: null, machine_id: "m-cloud1", price: { provider_cents: 435, fee_cents: 400, monthly_cents: 835, currency: "EUR", display: eur(835) }, ssh_keys: [], created_at: now - 11520, destroyed_at: null },
    ],
    user: [
      { key: "providers.anthropic.apiKey", value: null, secret: true, masked: "••••x9Qa", updated_at: now - 86400 },
      { key: "providers.gemini.auth", value: "oauth", secret: false, masked: null, updated_at: now - 86400 },
      { key: "permissions.commit", value: "allow", secret: false, masked: null, updated_at: now - 86400 },
      { key: "agents.reviewer.model", value: "gemini/2.5-pro", secret: false, masked: null, updated_at: now - 86400 },
      { key: "agents.reviewer.prompt", value: "Reads diffs and leaves review comments. Never edits.", secret: false, masked: null, updated_at: now - 86400 },
    ],
    machineLayers: { "m-desk": [], "m-cloud1": [], "m-build": [{ key: "providers.ollama.baseUrl", value: "http://127.0.0.1:11434", secret: false, masked: null, updated_at: now - 86400 }] },
    codeTries: 5,
    writes: [],
    provisionPolls: 1,
    scenario: "ui-consent",
    streamFrames: null,
    workspaceFiles: {},
    offlineOnStart: [],
    hellos: [],
    csrfRefused: 0,
    currency: "EUR",
    stopAfter: null,
    installs: {},
    pairOnlineAfter: 0,
    changes: {},
    hosts: null,
    history: [],
    events: [],
    continueAs: {},
    takeOver: null,
    kept: [],
    keptLog: {},
  };
}

/** What the nodes report they have installed (`/node/heartbeat` `extensions`). */
const EXT = [
  { id: "git", version: "1.4.0", enabled: true, kind: "tools" },
  { id: "web-search", version: "0.3.1", enabled: false, kind: "tools" },
  { id: "agents", version: "0.25.0", enabled: true, kind: "tools" },
];

/** The server's `display` for an EUR amount shown in EUR. */
function eur(cents: number) {
  return { currency: "EUR", cents, rate: 1, approximate: false };
}

/** The server's fixed rates (cloud/server/src/currency.rs). */
const RATES: Record<string, number> = { EUR: 1, USD: 1.08, GBP: 0.85, CHF: 0.95, CAD: 1.48, JPY: 162 };

/** `display` for an EUR amount in `currency`, as the server converts it. */
function shownIn(currency: string, cents: number) {
  const rate = RATES[currency] ?? 1;
  return { currency, cents: Math.round(cents * rate * (currency === "JPY" ? 0.01 : 1)), rate, approximate: currency !== "EUR" };
}

/** The CSRF cookie the mock "server" set at sign-in. */
export const CSRF = "csrf-mock-token";
/** The code in the mock's sign-in mail. */
export const MAIL_CODE = "WXYZ-2345";
/** The relay ticket the mock hands the web chat. */
export const CLIENT_TOKEN = "occ_web_chat";

const SIZES = {
  currency: "EUR",
  display_currency: "EUR",
  display_currencies: ["EUR", "USD", "GBP", "CHF", "CAD", "JPY"],
  card_required: false,
  regions: ["fsn1", "nbg1", "hel1"],
  sizes: [
    { id: "cx22", label: "Small", vcpu: 2, memory_gb: 4, disk_gb: 40, fits: "up to 2 agents at once · 1.25 GiB memory each", max_sessions: 2, reserve_memory: "1g", session_memory: "1.25 GiB", provider_cents: 435, fee_cents: 400, total_cents: 835, currency: "EUR", display: eur(835) },
    { id: "cx32", label: "Medium", vcpu: 4, memory_gb: 8, disk_gb: 80, fits: "up to 3 agents at once · 2 GiB memory each", max_sessions: 3, reserve_memory: "1.5g", session_memory: "2 GiB", provider_cents: 809, fee_cents: 600, total_cents: 1409, currency: "EUR", display: eur(1409) },
    { id: "cx42", label: "Large", vcpu: 8, memory_gb: 16, disk_gb: 160, fits: "up to 5 agents at once · 2.5 GiB memory each", max_sessions: 5, reserve_memory: "2g", session_memory: "2.5 GiB", provider_cents: 1619, fee_cents: 900, total_cents: 2519, currency: "EUR", display: eur(2519) },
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

/** A `PUT` body, one key or a batch (`{keys, delete}`): all or nothing, like the server. */
function apply(keys: Key[], body: Record<string, unknown>): string | null {
  const batch = Array.isArray(body["keys"]) || Array.isArray(body["delete"]);
  const writes = (batch ? (body["keys"] as { key: string; value: unknown; secret?: boolean }[]) ?? [] : [body as { key: string; value: unknown; secret?: boolean }]);
  const bad = writes.find((w) => !/^(providers|extensions|agents|permissions|notify)\./.test(w.key));
  if (bad) return `\`${bad.key}\`: \`${bad.key.split(".")[0]}\` cannot be synced: the sections are providers, extensions, agents, permissions, notify`;
  for (const k of (body["delete"] as string[] | undefined) ?? []) {
    const i = keys.findIndex((x) => x.key === k);
    if (i >= 0) keys.splice(i, 1);
  }
  for (const w of writes) put(keys, w);
  return null;
}

/** Install the API and relay mocks on `page`; returns the live state to assert on. */
export async function mockCloud(page: Page, patch: Partial<MockState> = {}): Promise<MockState> {
  const st: MockState = { ...defaultState(), ...patch };
  const polls: Record<string, number> = {};
  // The server sets `orrery_csrf` with the session; the app echoes it on every write.
  await page.context().addCookies([{ name: "orrery_csrf", value: CSRF, domain: "127.0.0.1", path: "/" }]);

  await page.route("**/api/v1/**", async (route: Route) => {
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname.replace(/^\/api\/v1/, "");
    const method = req.method();
    const body = req.postData() ? (JSON.parse(req.postData()!) as Record<string, unknown>) : null;
    const json = (status: number, data: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(data) });
    const err = (status: number, error: string, message: string) => json(status, { error, message });
    if (method !== "GET") {
      if (st.signedIn && req.headers()["x-csrf-token"] !== CSRF && !path.startsWith("/auth/") && !path.startsWith("/pair/start") && !path.startsWith("/pair/poll")) {
        st.csrfRefused += 1;
        return err(403, "csrf", "missing or wrong X-CSRF-Token: send the value of the orrery_csrf cookie in the X-CSRF-Token header");
      }
      st.writes.push({ method, path, body });
    }

    if (path === "/auth/magic/start" && method === "POST") return route.fulfill({ status: 202, body: "" });
    // The mail's code, as the server checks it: one answer for wrong, used and expired; then a limit.
    if (path === "/auth/magic/code" && method === "POST") {
      if (st.codeTries-- <= 0) return err(429, "rate_limited", "too many codes tried for this address: open the link in the mail instead");
      if (body?.["code"] !== MAIL_CODE)
        return err(400, "code_wrong_or_expired", "this code is wrong, was already used or has expired: check the newest mail and type it where you asked for it, or ask for a new one");
      st.signedIn = true;
      return json(200, { signed_in: true });
    }
    if (path === "/auth/logout") {
      st.signedIn = false;
      return route.fulfill({ status: 204, body: "" });
    }
    // Close the account: the email typed exactly (any case), as cloud/server checks it.
    if (path === "/account" && method === "DELETE") {
      if (String(body?.["confirm"] ?? "").trim().toLowerCase() !== "kouji.dev1@example.com")
        return err(400, "confirm_mismatch", "type the account's email exactly in `confirm` to close the account; nothing changed");
      st.signedIn = false;
      return json(200, { closed: true, destroyed: { instances: 1, instances_destroyed: 1, machines: 3 }, failures: [], kept: "database backups keep these rows until they rotate out (14 days)" });
    }
    if (path === "/instances/sizes") return json(200, { ...SIZES, display_currency: st.currency, sizes: SIZES.sizes.map((z) => ({ ...z, display: shownIn(st.currency, z.total_cents) })) });
    if (!st.signedIn) return err(401, "unauthorized", "Sign in to continue.");

    if (path === "/me" && method === "PATCH") {
      const c = String(body?.["display_currency"] ?? st.currency).toUpperCase();
      if (!(c in RATES)) return err(400, "bad_currency", `currency \`${c}\` is not offered`);
      st.currency = c;
    }
    if (path === "/me")
      return json(200, {
        account: { id: "a1", email: "kouji.dev1@example.com", github_login: "kouji-dev", name: "Narut Dev", created_at: 0, display_currency: st.currency },
        scope: "web",
        relay: { url: "wss://relay.orrery.test", attach_base: "/relay/attach" },
        push: { vapid_public_key: null },
        billing: { provider: "mock", card_required: false },
        currencies: SIZES.display_currencies,
      });
    if (path === "/ssh-keys" && method === "GET") return json(200, { ssh_keys: [] });
    if (path === "/push/vapid") return err(503, "push_not_configured", "Web Push is off on this server: set VAPID_PRIVATE_KEY");
    // The chat's relay ticket (one per attach, 60 s; security review M2).
    if (path === "/relay/ticket" && method === "POST")
      return json(200, { ticket: CLIENT_TOKEN, expires_in: 60, machine_id: body?.["machine_id"], session_id: body?.["session_id"] ?? null, attach_ws_url: "wss://relay.orrery.test/client" });
    if (path === "/pair/start" && body?.["kind"] === "client") return json(201, { device_code: "dev-web", user_code: "WEBC-HATT", verification_uri: "/pair", expires_in: 600, interval: 5 });
    if (path === "/pair/poll" && body?.["device_code"] === "dev-web") return json(200, { token_type: "bearer", access_token: CLIENT_TOKEN, scope: "client", account_id: "a1" });
    if (path === "/pair/approve" && body?.["user_code"] === "WEBC-HATT") return json(200, { status: "approved" });
    if (path === "/machines" && method === "GET") {
      const paired = st.machines.find((m) => m["id"] === "m-studio");
      if (paired && paired["presence"] === "offline" && --st.pairOnlineAfter <= 0) paired["presence"] = "online";
      return json(200, { machines: st.machines });
    }
    if (path === "/sessions/kept" && method === "GET") return json(200, { sessions: st.kept });
    const keptLog = /^\/sessions\/([^/]+)\/log$/.exec(path);
    if (keptLog && method === "GET") {
      const id = decodeURIComponent(keptLog[1]!);
      const all = st.keptLog[id];
      if (!all) return err(404, "not_found", "session not found");
      const [ae, as] = (url.searchParams.get("after") ?? "0,0").split(",").map(Number);
      const after = all.filter((e) => e.epoch > ae! || (e.epoch === ae && e.seq > as!));
      const limit = Number(url.searchParams.get("limit") ?? 200);
      const entries = after.slice(0, limit);
      const last = entries[entries.length - 1];
      return json(200, { session_id: id, machine_id: "m", epoch: 1, lease: "expired", fork: null, entries, next: after.length > limit && last ? { epoch: last.epoch, seq: last.seq } : null });
    }
    if (path === "/sessions" && method === "GET") return json(200, { sessions: st.sessions.map((x) => ({ attach_url: `/relay/attach/${String(x["machine_id"])}/${String(x["id"])}`, ...x })) });
    if (path === "/sessions" && method === "POST") {
      const mid = String(body!["machine_id"]);
      if (st.offlineOnStart.includes(mid)) return err(409, "machine_offline", "that machine is offline: start `orrery node` on it (or power the instance on), then try again");
      if (!String(body!["prompt"] ?? "").trim()) return err(400, "bad_prompt", "write the first message (at most 64 KB)");
      const id = `session-${st.sessions.length + 1}`;
      st.sessions.unshift({ machine_id: mid, id, title: null, repo: body!["repo"], agent: body!["agent"], state: "running", needs_you: false, updated_at: NOW() });
      return json(202, { machine_id: mid, id, state: "starting", attach_url: `/relay/attach/${mid}/${id}`, woken: true });
    }
    const stop = /^\/sessions\/([^/]+)\/([^/]+)\/stop$/.exec(path);
    if (stop && method === "POST") return json(202, { machine_id: stop[1], id: stop[2], state: "stopping", woken: true });
    // Install from a source: queued (409 offline), then read back pending → running → done,
    // or failed with the node's words for a source with "missing" in it.
    const install = /^\/machines\/([^/]+)\/extensions\/install$/.exec(path);
    if (install && method === "POST") {
      const mid = install[1]!;
      const m = st.machines.find((x) => x["id"] === mid);
      if (!m) return err(404, "not_found", "machine not found");
      if (m["presence"] === "offline") return err(409, "machine_offline", "that machine is offline: start `orrery node` on it (or power the instance on), then install");
      const source = String(body?.["source"] ?? "").trim();
      if (!source || source.startsWith("-")) return err(400, "bad_source", "`source` must be a path, a git URL or a registry name, not start with `-`");
      const id = `cmd-${Object.keys(st.installs).length + 1}`;
      st.installs[id] = { machine: mid, source, polls: 0 };
      return json(202, { id, machine_id: mid, kind: "install_extension", source, state: "pending", woken: true });
    }
    const cmd = /^\/machines\/([^/]+)\/commands\/([^/]+)$/.exec(path);
    if (cmd && method === "GET") {
      const c = st.installs[cmd[2]!];
      if (!c || c.machine !== cmd[1]) return err(404, "not_found", "command not found");
      c.polls += 1;
      const fails = c.source.includes("missing");
      const lines = [`orrery install ${c.source}`];
      if (c.polls >= 2) lines.push("verifying the package");
      const state = c.polls < 2 ? "pending" : c.polls < 3 ? "running" : fails ? "failed" : "done";
      if (state === "done") {
        lines.push("UNPINNED: a local path is not the registry", "installed buildgraph 1.2.0 into the user layer at ~/.orrery/extensions/buildgraph", "warning: 1 capability request(s) were denied by default", "  → grant them: orrery install <source> --yes");
        const m = st.machines.find((x) => x["id"] === c.machine)!;
        const ext = (m["extensions"] as { id: string }[] | undefined) ?? [];
        if (!ext.some((e) => e.id === "buildgraph")) m["extensions"] = [...ext, { id: "buildgraph", version: "1.2.0", enabled: true, kind: null }];
      }
      if (state === "failed") lines.push(`error: ${c.source}: no such file or directory`);
      return json(200, {
        id: cmd[2], machine_id: c.machine, kind: "install_extension", args: { source: c.source }, state,
        failure: state === "failed" ? `error: ${c.source}: no such file or directory\n  → check the path on the machine` : null,
        progress: state === "pending" ? [] : lines, created_at: NOW(), started_at: state === "pending" ? null : NOW(), done_at: null,
      });
    }
    const restart = /^\/machines\/([^/]+)\/restart$/.exec(path);
    if (restart && method === "POST") return json(202, { machine_id: restart[1], restart: body?.["hard"] ? "reboot" : "node", woken: true });
    if (path === "/instances" && method === "GET") {
      const live = st.instances.filter((i) => i["state"] !== "destroyed");
      return json(200, { instances: live.map((i) => ({ ...i, price: { ...(i["price"] as object), display: shownIn(st.currency, (i["price"] as { monthly_cents: number }).monthly_cents) } })) });
    }
    if (path === "/instances" && method === "POST") {
      const size = SIZES.sizes.find((z) => z.id === body!["size"])!;
      const inst = { id: `i-${st.instances.length + 1}`, name: body!["name"], size: size.id, size_label: size.label, region: body!["region"], provider: "hetzner", provider_server_id: null, ipv4: null, state: "creating", failure: null, machine_id: null, price: { provider_cents: size.provider_cents, fee_cents: size.fee_cents, monthly_cents: size.total_cents, currency: "EUR", display: eur(size.total_cents) }, ssh_keys: [], created_at: NOW(), destroyed_at: null, steps: [] };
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
        st.machines.push({ id: mid, name: i["name"], kind: "instance", os: "Ubuntu 24.04", size: i["size"], node_version: "0.25.0", repos: [], presence: "online", last_seen_at: NOW(), active_sessions: 0, created_at: NOW(), instance: { id: i["id"], state: "ready", monthly_cents: (i["price"] as { monthly_cents: number }).monthly_cents, currency: "EUR", region: i["region"] }, extensions: EXT });
        st.machineLayers[mid] = [];
      }
      return json(200, { ...i, steps: [] });
    }
    if (/^\/instances\/[^/]+\/power-(off|on)$/.test(path)) return json(200, {});
    if (path === "/billing") {
      const items = st.instances.filter((i) => i["state"] !== "destroyed").map((i) => ({ instance_id: i["id"], instance_name: i["name"], size: i["size"], description: "instance", amount_cents: (i["price"] as { monthly_cents: number }).monthly_cents, currency: "EUR", started_at: 0, display: eur((i["price"] as { monthly_cents: number }).monthly_cents) }));
      const total = items.reduce((n, x) => n + x.amount_cents, 0);
      return json(200, { currency: "EUR", items, total_cents: total, display: shownIn(st.currency, total), next_invoice_date: "2026-11-01", provider: "mock", card: null, card_required: false, status: "ok" });
    }
    if (path === "/tokens") return json(200, { tokens: [{ id: "t1", scope: "web", label: "web", machine_id: null, created_at: 0, last_used_at: NOW(), expires_at: null, current: true }, { id: "t2", scope: "client", label: "iPhone · PWA", machine_id: null, created_at: 0, last_used_at: NOW() - 40, expires_at: null }] });

    if (path === "/config" && method === "GET") return json(200, layerJson(st.user));
    if (path === "/config" && method === "PUT") {
      const refused = apply(st.user, body!);
      if (refused) return err(400, "bad_section", refused);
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
      if (method === "PUT") {
        const refused = apply(st.machineLayers[id]!, body!);
        if (refused) return err(400, "bad_section", refused);
      }
      return json(200, layerJson(st.machineLayers[id]!, id, st.user));
    }
    const mk = /^\/machines\/([^/]+)\/config\/keys\/(.+)$/.exec(path);
    if (mk && method === "DELETE") {
      const id = decodeURIComponent(mk[1]!);
      st.machineLayers[id] = (st.machineLayers[id] ?? []).filter((k) => k.key !== decodeURIComponent(mk[2]!));
      return route.fulfill({ status: 204, body: "" });
    }
    // Local changes (platform plan 11): listed, then answered per key; what is left comes back.
    const ch = /^\/machines\/([^/]+)\/changes(\/resolve)?$/.exec(path);
    if (ch && st.changes) {
      const id = decodeURIComponent(ch[1]!);
      const list = (st.changes[id] ??= []);
      if (ch[2] && method === "POST") {
        const up = (body?.["upload"] as string[] | undefined) ?? [];
        const down = (body?.["use_cloud"] as string[] | undefined) ?? [];
        const layer = body?.["scope"] === "machine" ? (st.machineLayers[id] ??= []) : st.user;
        for (const key of up) {
          const c = list.find((x) => x.key === key);
          if (!c) continue;
          if (c.shown === null) {
            const i = layer.findIndex((k) => k.key === key);
            if (i >= 0) layer.splice(i, 1);
          } else put(layer, { key, value: c.secret ? `sealed-${c.shown.slice(-4)}` : c.shown, secret: c.secret });
        }
        st.changes[id] = list.filter((c) => !up.includes(c.key) && !down.includes(c.key));
      }
      return json(200, { machine_id: id, changes: st.changes[id] });
    }
    const pc = /^\/pair\/code\/(.+)$/.exec(path);
    if (pc) return json(200, { kind: "node", name: "studio-pc", os: "Windows 11", status: "pending", expires_at: NOW() + 600, started_at: NOW() - 120, source_ip: "198.51.100.7", ...(st.takeOver ? { take_over: st.takeOver } : {}) });
    // Plan 14: hosts, the push stream, config history, continue, instance machines.
    if (path === "/hosts" && method === "GET") return st.hosts ? json(200, { hosts: st.hosts }) : err(404, "not_found", "GET /hosts: not mocked");
    if (path === "/events" && method === "GET") {
      const last = Number(req.headers()["last-event-id"] ?? 0);
      const text = st.events.filter((e) => e.id > last).map((e) => `id: ${e.id}
event: ${e.kind}
data: ${JSON.stringify(e.data)}

`).join("");
      return route.fulfill({ status: 200, contentType: "text/event-stream", body: `: ping

${text}` });
    }
    if (path === "/config/history" && method === "GET") {
      const m = url.searchParams.get("machine");
      return json(200, { entries: st.history.filter((h) => (m ? h.machine_id === m : true)) });
    }
    const hr = /^\/config\/history\/([^/]+)\/restore$/.exec(path);
    if (hr && method === "POST") {
      const h = st.history.find((x) => x.id === decodeURIComponent(hr[1]!));
      if (!h) return err(404, "not_found", "history entry not found");
      st.history.unshift({ ...h, id: `h-${st.history.length + 1}`, prev_shown: h.new_shown, new_shown: h.prev_shown, origin: "restore", by_machine_id: null, by_client: "web", at: NOW() });
      return json(200, { restored: h.key });
    }
    const cont = /^\/sessions\/([^/]+)\/continue$/.exec(path);
    if (cont && method === "POST") {
      const id = decodeURIComponent(cont[1]!);
      const s = st.sessions.find((x) => x["id"] === id);
      return json(200, st.continueAs[id] ?? { action: "attach", machine_id: s?.["machine_id"] });
    }
    const addm = /^\/instances\/([^/]+)\/machines$/.exec(path);
    if (addm && method === "POST") return json(202, { pending_command_id: "cmd-add" });
    if (/^\/machines\/[^/]+\/limits$/.test(path) && method === "PUT") return json(200, {});
    const rmm = /^\/machines\/([^/]+)$/.exec(path);
    if (rmm && method === "DELETE") return json(202, { pending_command_id: "cmd-rm" });
    if (path === "/pair/approve") {
      st.machines.push({ id: "m-studio", name: "studio-pc", kind: "computer", os: "Windows 11", size: "8 cores · 32 GB", node_version: "0.25.0", repos: [], presence: st.pairOnlineAfter > 0 ? "offline" : "online", last_seen_at: NOW(), active_sessions: 0, created_at: NOW(), instance: null });
      return json(200, { status: "approved" });
    }
    return err(404, "not_found", `${method} ${path}: not mocked`);
  });

  await page.routeWebSocket(/\/relay\/attach/, (ws) => {
    let acked = false;
    ws.onMessage((msg) => {
      if (acked) {
        // `workspace.read` (the changes view): a file in `workspaceFiles` is answered, any other refused,
        // as a node that cannot read it does, so the view keeps the transcript's diff. Other requests: no reply.
        const req = JSON.parse(String(msg)) as { t?: string; id?: string; path?: string; base?: boolean };
        if (req.t !== "workspace.read" || !req.id) return;
        const file = st.workspaceFiles[req.path ?? ""];
        ws.send(JSON.stringify(file
          ? { t: "reply", reqId: req.id, ok: true, value: { path: req.path, text: req.base ? file.base : file.now, base: !!req.base } }
          : { t: "reply", reqId: req.id, ok: false, error: `${req.path}: not in this mock workspace`, code: "unsupported" }));
        return;
      }
      acked = true;
      const hello = JSON.parse(String(msg)) as Record<string, unknown>;
      st.hellos.push(hello);
      if (hello["token"] !== CLIENT_TOKEN) {
        ws.send(JSON.stringify({ error: "unknown, revoked or expired token" }));
        ws.close();
        return;
      }
      ws.send(JSON.stringify({ format: "json", protocol: "1.0" }));
      for (const f of st.streamFrames ?? frames(st.scenario)) {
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
