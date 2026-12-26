import { Injectable, InjectionToken, inject } from "@angular/core";

import type { KeptPage } from "@getorrery/client";

import type {
  Billing,
  CloseAccountResult,
  ConfigHistoryEntry,
  ConfigLayer,
  ContinueResult,
  Handoff,
  Host,
  Instance,
  KeptSession,
  KeyWrite,
  Machine,
  MachineChanges,
  Me,
  NodeCommand,
  PairInfo,
  RelayTicket,
  ResolveChanges,
  SessionLogs,
  SessionMetrics,
  SessionSummary,
  Sizes,
  SshKey,
  SshKeyRef,
  StartSession,
  StartedSession,
  Token,
} from "./types";

/** `fetch`, swappable in specs. */
export const FETCH = new InjectionToken<typeof fetch>("FETCH", {
  providedIn: "root",
  factory: () => (input: RequestInfo | URL, init?: RequestInit) => fetch(input, init),
});

/**
 * The `orrery_csrf` cookie's value (readable by the page, unlike the session
 * cookie). Every cookie-authenticated write sends it back as `X-CSRF-Token`
 * (cloud/README.md, Security notes). Swappable in specs.
 */
export const CSRF_COOKIE = new InjectionToken<() => string | null>("CSRF_COOKIE", {
  providedIn: "root",
  factory: () => () => readCookie("orrery_csrf"),
});

export function readCookie(name: string): string | null {
  if (typeof document === "undefined") return null;
  for (const part of document.cookie.split(";")) {
    const [k, ...v] = part.trim().split("=");
    if (k === name) return decodeURIComponent(v.join("=")) || null;
  }
  return null;
}

const WRITE = new Set(["POST", "PUT", "PATCH", "DELETE"]);

/** Where the API lives. Same origin by default (the server serves the app, or the dev proxy forwards). */
export const API_BASE = new InjectionToken<string>("API_BASE", { providedIn: "root", factory: () => "/api/v1" });

/** A failed call: the server's `error` code and its `message`, which says what to do. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }

  /** The session is gone or was never there: sign in. */
  get unauthorized(): boolean {
    return this.status === 401;
  }
}

/** The words to show for any failure. */
export function errorText(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

/**
 * The control plane's REST API (`/api/v1`, cloud/server/README.md). The web
 * session rides on the `orrery_session` cookie (HttpOnly), so every call is
 * `credentials: "include"`.
 */
@Injectable({ providedIn: "root" })
export class CloudApi {
  private readonly fetchFn = inject(FETCH);
  private readonly base = inject(API_BASE);
  private readonly csrfCookie = inject(CSRF_COOKIE);
  /** From `GET /csrf` when the cookie is not readable. */
  private csrf: string | null = null;

  // ── accounts ─────────────────────────────────────────────────────────
  me(): Promise<Me> {
    return this.call("GET", "/me");
  }
  /** Where the browser goes to sign in with GitHub (a 303 chain back to `/`). */
  githubStartUrl(): string {
    return `${this.base}/auth/github/start`;
  }
  /**
   * Whether GitHub sign-in is on: the start route answers a redirect, or
   * `503 github_not_configured` with what to do. Asked before leaving the
   * page, so a server without GitHub never shows raw JSON.
   */
  async githubReady(): Promise<string | null> {
    try {
      const res = await this.fetchFn(this.githubStartUrl(), { method: "GET", credentials: "include", redirect: "manual" });
      if (res.type === "opaqueredirect" || (res.status >= 300 && res.status < 400)) return null;
      const body = safeJson(await res.text()) as { message?: string } | null;
      return body?.message ?? `GitHub sign-in answered ${res.status}.`;
    } catch {
      return "Orrery Cloud is unreachable. Check your connection and try again.";
    }
  }
  async magicStart(email: string): Promise<void> {
    await this.call("POST", "/auth/magic/start", { email });
  }
  /** The code from the same mail, typed in the browser (or the Home Screen app) that asked: sets the session cookie. */
  async magicCode(code: string): Promise<void> {
    await this.call("POST", "/auth/magic/code", { code });
  }
  /** The display currency and the name. Answers the new `/me`. */
  updateMe(patch: { display_currency?: string; name?: string }): Promise<Me> {
    return this.call("PATCH", "/me", patch);
  }
  /** Close the account: `confirm` is its email (or GitHub login). The cookie is cleared in the answer. */
  closeAccount(confirm: string): Promise<CloseAccountResult> {
    return this.call("DELETE", "/account", { confirm });
  }
  async logout(): Promise<void> {
    await this.call("POST", "/auth/logout");
  }
  async tokens(): Promise<Token[]> {
    return (await this.call<{ tokens: Token[] }>("GET", "/tokens")).tokens;
  }
  async revokeToken(id: string): Promise<void> {
    await this.call("DELETE", `/tokens/${enc(id)}`);
  }
  /**
   * Revoke a token this page holds the value of (a legacy relay token from
   * `localStorage`): find its id as itself (`GET /tokens`, `current`), then
   * `DELETE /tokens/:id`. Bearer only, no cookie: it signs out that token, not
   * this browser's session.
   */
  async revokeHeldToken(token: string): Promise<void> {
    const as = async (method: string, path: string): Promise<unknown> => {
      const res = await this.fetchFn(`${this.base}${path}`, {
        method,
        credentials: "omit",
        headers: { Accept: "application/json", Authorization: `Bearer ${token}` },
      });
      if (res.status === 401) return null; // already revoked or expired
      if (!res.ok) throw new ApiError(res.status, `http_${res.status}`, `${method} ${path} failed (${res.status}).`);
      const text = await res.text();
      return text ? safeJson(text) : null;
    };
    const list = (await as("GET", "/tokens")) as { tokens?: Token[] } | null;
    const id = list?.tokens?.find((t) => t.current)?.id;
    if (id) await as("DELETE", `/tokens/${enc(id)}`);
  }

  // ── relay ────────────────────────────────────────────────────────────
  /** A 60-second ticket that opens this machine's session on the relay, and nothing else. */
  relayTicket(machineId: string, sessionId: string): Promise<RelayTicket> {
    return this.call("POST", "/relay/ticket", { machine_id: machineId, session_id: sessionId });
  }

  // ── pairing ──────────────────────────────────────────────────────────
  pairInfo(userCode: string): Promise<PairInfo> {
    return this.call("GET", `/pair/code/${enc(userCode)}`);
  }
  async pairApprove(userCode: string, takeOver = false): Promise<void> {
    await this.call("POST", "/pair/approve", takeOver ? { user_code: userCode, take_over: true } : { user_code: userCode });
  }
  async pairDeny(userCode: string): Promise<void> {
    await this.call("POST", "/pair/deny", { user_code: userCode });
  }

  // ── machines and sessions ────────────────────────────────────────────
  async machines(): Promise<Machine[]> {
    return (await this.call<{ machines: Machine[] }>("GET", "/machines")).machines;
  }
  /** Machines grouped by host (plan 14, decision 0026); a server without the route has none. */
  async hosts(): Promise<Host[]> {
    return (await this.call<{ hosts: Host[] }>("GET", "/hosts")).hosts;
  }
  /** Another machine on an instance: its default machine gets `add_home`. */
  addInstanceMachine(instance: string, name: string): Promise<{ machine_id?: string; pending_command_id: string }> {
    return this.call("POST", `/instances/${enc(instance)}/machines`, { name });
  }
  /** On an instance's machine other than `default`: the node removes its home. */
  async removeMachine(id: string): Promise<void> {
    await this.call("DELETE", `/machines/${enc(id)}`);
  }
  /** An optional cap for one machine of an instance; limits are shared otherwise. */
  putMachineLimits(id: string, cap: { cpu?: number; memory_mb?: number }): Promise<void> {
    return this.call("PUT", `/machines/${enc(id)}/limits`, cap);
  }
  /** Continue a session whose machine may be off (decision 0023 §4). */
  continueSession(session: string): Promise<ContinueResult> {
    return this.call("POST", `/sessions/${enc(session)}/continue`);
  }
  machine(id: string): Promise<Machine> {
    return this.call("GET", `/machines/${enc(id)}`);
  }
  async sessions(): Promise<SessionSummary[]> {
    return (await this.call<{ sessions: SessionSummary[] }>("GET", "/sessions")).sessions;
  }
  /** Every session Cloud keeps, offline machines' too (platform decision 0013); none from a server without the route. */
  async keptSessions(): Promise<KeptSession[]> {
    return (await this.call<{ sessions: KeptSession[] }>("GET", "/sessions/kept")).sessions;
  }
  /** One page of a kept session's log after `<epoch>,<seq>`, decrypted (plan 12, "Wire"). */
  sessionLog(id: string, after?: string): Promise<KeptPage> {
    const q = new URLSearchParams({ limit: "500" });
    if (after) q.set("after", after);
    return this.call("GET", `/sessions/${enc(id)}/log?${q.toString()}`);
  }
  /**
   * Move a kept session to another machine (platform decision 0014): Cloud's
   * job, which the source agrees to and the target claims.
   */
  handoff(session: string, to: string, untracked?: "include" | "skip"): Promise<Handoff> {
    return this.call("POST", `/sessions/${enc(session)}/handoff`, { to, client: "web", ...(untracked ? { untracked } : {}) });
  }
  /** The session's latest move, as it stands. */
  handoffStatus(session: string): Promise<Handoff> {
    return this.call("GET", `/sessions/${enc(session)}/handoff`);
  }
  /** 202: the node is told through the relay; 409 `machine_offline`. */
  startSession(body: StartSession): Promise<StartedSession> {
    return this.call("POST", "/sessions", body);
  }
  stopSession(machine: string, session: string): Promise<{ state: "stopping" | "cancelled" }> {
    return this.call("POST", `/sessions/${enc(machine)}/${enc(session)}/stop`);
  }
  /** The stored tail of a session's log (after `since`); the node is asked for newer lines. */
  sessionLogs(machine: string, session: string, since?: number | null): Promise<SessionLogs> {
    const q = since != null ? `?since=${since}` : "";
    return this.call("GET", `/sessions/${enc(machine)}/${enc(session)}/logs${q}`);
  }
  sessionMetrics(machine: string, session: string): Promise<SessionMetrics> {
    return this.call("GET", `/sessions/${enc(machine)}/${enc(session)}/metrics`);
  }
  /** The node restarts itself; `hard` reboots an instance's server. */
  restartMachine(id: string, hard = false): Promise<{ restart: "node" | "reboot"; woken: boolean }> {
    return this.call("POST", `/machines/${enc(id)}/restart`, hard ? { hard: true } : {});
  }

  /** "Install from a source": the machine's node runs `orrery install <source>` (202, the command's id). */
  installExtension(machine: string, source: string): Promise<{ id: string; state: NodeCommand["state"]; woken: boolean }> {
    return this.call("POST", `/machines/${enc(machine)}/extensions/install`, { source });
  }
  /** A queued command, with the output its node posted so far. */
  command(machine: string, id: string): Promise<NodeCommand> {
    return this.call("GET", `/machines/${enc(machine)}/commands/${enc(id)}`);
  }

  // ── config (harness decision 0003: every edit is a key) ─────────────
  userConfig(): Promise<ConfigLayer> {
    return this.call("GET", "/config");
  }
  putUserKey(key: string, value: unknown, secret?: boolean): Promise<ConfigLayer> {
    return this.call("PUT", "/config", secret === undefined ? { key, value } : { key, value, secret });
  }
  /** Several keys at once: if one is refused, none is written. */
  putUserKeys(keys: readonly KeyWrite[], remove: readonly string[] = []): Promise<ConfigLayer> {
    return this.call("PUT", "/config", batch(keys, remove));
  }
  async deleteUserKey(key: string): Promise<void> {
    await this.call("DELETE", `/config/keys/${enc(key)}`);
  }
  machineConfig(id: string): Promise<ConfigLayer> {
    return this.call("GET", `/machines/${enc(id)}/config`);
  }
  putMachineKey(id: string, key: string, value: unknown, secret?: boolean): Promise<ConfigLayer> {
    return this.call("PUT", `/machines/${enc(id)}/config`, secret === undefined ? { key, value } : { key, value, secret });
  }
  putMachineKeys(id: string, keys: readonly KeyWrite[], remove: readonly string[] = []): Promise<ConfigLayer> {
    return this.call("PUT", `/machines/${enc(id)}/config`, batch(keys, remove));
  }
  async deleteMachineKey(id: string, key: string): Promise<void> {
    await this.call("DELETE", `/machines/${enc(id)}/config/keys/${enc(key)}`);
  }

  /** Who changed which key, newest first (decision 0022); `machine` narrows to one machine's layer. */
  async configHistory(opts: { key?: string; machine?: string } = {}): Promise<ConfigHistoryEntry[]> {
    const q = new URLSearchParams();
    if (opts.key) q.set("key", opts.key);
    if (opts.machine) q.set("machine", opts.machine);
    const qs = q.toString();
    return (await this.call<{ entries: ConfigHistoryEntry[] }>("GET", `/config/history${qs ? `?${qs}` : ""}`)).entries;
  }
  /** Write a history row's previous value back (a new row, origin `restore`). */
  async restoreHistory(id: string): Promise<void> {
    await this.call("POST", `/config/history/${enc(id)}/restore`);
  }

  /** A joined machine's local changes awaiting an answer (platform decision 0012). */
  machineChanges(id: string): Promise<MachineChanges> {
    return this.call("GET", `/machines/${enc(id)}/changes`);
  }
  /** Answer them: what is left comes back. */
  resolveChanges(id: string, body: ResolveChanges): Promise<MachineChanges> {
    return this.call("POST", `/machines/${enc(id)}/changes/resolve`, body);
  }

  // ── instances and billing ────────────────────────────────────────────
  sizes(): Promise<Sizes> {
    return this.call("GET", "/instances/sizes");
  }
  async instances(): Promise<Instance[]> {
    return (await this.call<{ instances: Instance[] }>("GET", "/instances")).instances;
  }
  instance(id: string): Promise<Instance> {
    return this.call("GET", `/instances/${enc(id)}`);
  }
  createInstance(name: string, size: string, region: string, sshKeys: readonly string[] = []): Promise<Instance> {
    return this.call("POST", "/instances", sshKeys.length ? { name, size, region, ssh_keys: sshKeys } : { name, size, region });
  }
  /** Both answer the names of the machines they stop or start (plan 14). */
  async powerOff(id: string): Promise<{ machines?: string[] }> {
    return (await this.call<{ machines?: string[] } | null>("POST", `/instances/${enc(id)}/power-off`)) ?? {};
  }
  async powerOn(id: string): Promise<{ machines?: string[] }> {
    return (await this.call<{ machines?: string[] } | null>("POST", `/instances/${enc(id)}/power-on`)) ?? {};
  }
  async destroyInstance(id: string): Promise<void> {
    await this.call("DELETE", `/instances/${enc(id)}`);
  }
  billing(): Promise<Billing> {
    return this.call("GET", "/billing");
  }
  /** Stripe's hosted page to put a card on file; it comes back to `/settings?card=added`. */
  async cardSetupUrl(): Promise<string> {
    return (await this.call<{ url: string }>("POST", "/billing/card")).url;
  }

  // ── SSH keys (decision 0008: optional, keys only) ────────────────────
  async sshKeys(): Promise<SshKey[]> {
    return (await this.call<{ ssh_keys: SshKey[] }>("GET", "/ssh-keys")).ssh_keys;
  }
  addSshKey(publicKey: string, name?: string): Promise<SshKeyRef> {
    return this.call("POST", "/ssh-keys", name ? { public_key: publicKey, name } : { public_key: publicKey });
  }
  async removeSshKey(id: string): Promise<void> {
    await this.call("DELETE", `/ssh-keys/${enc(id)}`);
  }
  /** Opens port 22 to these keys, or shuts it with none. */
  setInstanceSshKeys(instance: string, keyIds: readonly string[]): Promise<{ ssh_keys: SshKeyRef[]; port_22: "open" | "closed" }> {
    return this.call("PUT", `/instances/${enc(instance)}/ssh-keys`, { key_ids: keyIds });
  }

  // ── push ─────────────────────────────────────────────────────────────
  /** The VAPID public key for `PushManager.subscribe`; 503 `push_not_configured` when off. */
  async vapidKey(): Promise<string> {
    return (await this.call<{ public_key: string }>("GET", "/push/vapid")).public_key;
  }
  pushSubscribe(sub: { endpoint: string; keys: { p256dh: string; auth: string } }): Promise<{ id: string }> {
    return this.call("POST", "/push/subscriptions", sub);
  }
  async pushSubscriptions(): Promise<{ id: string; endpoint: string; created_at: number }[]> {
    return (await this.call<{ subscriptions: { id: string; endpoint: string; created_at: number }[] }>("GET", "/push/subscriptions")).subscriptions;
  }
  async pushUnsubscribe(id: string): Promise<void> {
    await this.call("DELETE", `/push/subscriptions/${enc(id)}`);
  }

  // ── transport ────────────────────────────────────────────────────────
  private async call<T>(method: string, path: string, body?: unknown, retried = false): Promise<T> {
    let res: Response;
    const headers: Record<string, string> = { Accept: "application/json" };
    if (body !== undefined) headers["Content-Type"] = "application/json";
    if (WRITE.has(method)) {
      const token = this.csrfCookie() ?? this.csrf;
      if (token) headers["X-CSRF-Token"] = token;
    }
    try {
      res = await this.fetchFn(`${this.base}${path}`, {
        method,
        credentials: "include",
        headers,
        ...(body === undefined ? {} : { body: JSON.stringify(body) }),
      });
    } catch {
      throw new ApiError(0, "unreachable", "Orrery Cloud is unreachable. Check your connection; this page retries on its own.");
    }
    const text = await res.text();
    const json: unknown = text ? safeJson(text) : null;
    if (!res.ok) {
      const e = (json ?? {}) as { error?: string; message?: string };
      // A stale or missing CSRF token: ask the server for it once, and try again.
      if (res.status === 403 && e.error === "csrf" && !retried) {
        this.csrf = await this.fetchCsrf();
        if (this.csrf) return this.call<T>(method, path, body, true);
      }
      throw new ApiError(res.status, e.error ?? `http_${res.status}`, e.message ?? `${method} ${path} failed (${res.status}).`);
    }
    return json as T;
  }

  private async fetchCsrf(): Promise<string | null> {
    try {
      return (await this.call<{ token: string | null }>("GET", "/csrf")).token;
    } catch {
      return null;
    }
  }
}

function batch(keys: readonly KeyWrite[], remove: readonly string[]): { keys: KeyWrite[]; delete?: string[] } {
  return remove.length ? { keys: [...keys], delete: [...remove] } : { keys: [...keys] };
}

function enc(s: string): string {
  return encodeURIComponent(s);
}

function safeJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}
