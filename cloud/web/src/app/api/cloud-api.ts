import { Injectable, InjectionToken, inject } from "@angular/core";

import type {
  Billing,
  ConfigLayer,
  Instance,
  Machine,
  Me,
  PairInfo,
  SessionSummary,
  Sizes,
  StartSession,
  StartedSession,
  Token,
} from "./types";

/** `fetch`, swappable in specs. */
export const FETCH = new InjectionToken<typeof fetch>("FETCH", {
  providedIn: "root",
  factory: () => (input: RequestInfo | URL, init?: RequestInit) => fetch(input, init),
});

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

  // ── accounts ─────────────────────────────────────────────────────────
  me(): Promise<Me> {
    return this.call("GET", "/me");
  }
  /** Where the browser goes to sign in with GitHub (a 303 chain back to `/`). */
  githubStartUrl(): string {
    return `${this.base}/auth/github/start`;
  }
  async magicStart(email: string): Promise<void> {
    await this.call("POST", "/auth/magic/start", { email });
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

  // ── pairing ──────────────────────────────────────────────────────────
  pairInfo(userCode: string): Promise<PairInfo> {
    return this.call("GET", `/pair/code/${enc(userCode)}`);
  }
  async pairApprove(userCode: string): Promise<void> {
    await this.call("POST", "/pair/approve", { user_code: userCode });
  }
  async pairDeny(userCode: string): Promise<void> {
    await this.call("POST", "/pair/deny", { user_code: userCode });
  }

  // ── machines and sessions ────────────────────────────────────────────
  async machines(): Promise<Machine[]> {
    return (await this.call<{ machines: Machine[] }>("GET", "/machines")).machines;
  }
  machine(id: string): Promise<Machine> {
    return this.call("GET", `/machines/${enc(id)}`);
  }
  async sessions(): Promise<SessionSummary[]> {
    return (await this.call<{ sessions: SessionSummary[] }>("GET", "/sessions")).sessions;
  }
  /** Not in cloud/server yet (plan 02): see [`StartSession`]. */
  startSession(body: StartSession): Promise<StartedSession> {
    return this.call("POST", "/sessions", body);
  }

  // ── config (harness decision 0003: every edit is a key) ─────────────
  userConfig(): Promise<ConfigLayer> {
    return this.call("GET", "/config");
  }
  putUserKey(key: string, value: unknown, secret?: boolean): Promise<ConfigLayer> {
    return this.call("PUT", "/config", secret === undefined ? { key, value } : { key, value, secret });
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
  async deleteMachineKey(id: string, key: string): Promise<void> {
    await this.call("DELETE", `/machines/${enc(id)}/config/keys/${enc(key)}`);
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
  createInstance(name: string, size: string, region: string): Promise<Instance> {
    return this.call("POST", "/instances", { name, size, region });
  }
  async powerOff(id: string): Promise<void> {
    await this.call("POST", `/instances/${enc(id)}/power-off`);
  }
  async powerOn(id: string): Promise<void> {
    await this.call("POST", `/instances/${enc(id)}/power-on`);
  }
  async destroyInstance(id: string): Promise<void> {
    await this.call("DELETE", `/instances/${enc(id)}`);
  }
  billing(): Promise<Billing> {
    return this.call("GET", "/billing");
  }

  // ── transport ────────────────────────────────────────────────────────
  private async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    let res: Response;
    const headers: Record<string, string> = { Accept: "application/json" };
    if (body !== undefined) headers["Content-Type"] = "application/json";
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
      throw new ApiError(res.status, e.error ?? `http_${res.status}`, e.message ?? `${method} ${path} failed (${res.status}).`);
    }
    return json as T;
  }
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
