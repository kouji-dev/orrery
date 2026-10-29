/** The API client: the paths and bodies cloud/server expects, the cookie, and errors in the server's words. */
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { API_BASE, ApiError, CSRF_COOKIE, CloudApi, FETCH, errorText } from "../src/app/api/cloud-api";

interface Call {
  url: string;
  init: RequestInit;
}

function api(reply: (c: Call) => Response | Promise<Response>, csrf: string | null = "csrf-1"): { api: CloudApi; calls: Call[] } {
  const calls: Call[] = [];
  TestBed.configureTestingModule({
    providers: [
      { provide: API_BASE, useValue: "/api/v1" },
      { provide: CSRF_COOKIE, useValue: () => csrf },
      {
        provide: FETCH,
        useValue: async (url: string, init: RequestInit) => {
          const c = { url, init };
          calls.push(c);
          return reply(c);
        },
      },
    ],
  });
  return { api: TestBed.inject(CloudApi), calls };
}

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

afterEach(() => TestBed.resetTestingModule());

describe("CloudApi", () => {
  it("asks for a relay ticket per session, and revokes a held token as itself, without the cookie", async () => {
    const { api: a, calls } = api((c) => {
      if (c.url.endsWith("/relay/ticket")) return json(200, { ticket: "occ_t", expires_in: 60, machine_id: "m1", session_id: "s1", attach_ws_url: "wss://r" });
      if (c.url.endsWith("/tokens") && c.init.method === "GET") return json(200, { tokens: [{ id: "t-other" }, { id: "t-9", current: true }] });
      return new Response(null, { status: 204 });
    });
    expect((await a.relayTicket("m1", "s1")).ticket).toBe("occ_t");
    expect(calls[0]!.init.method).toBe("POST");
    expect(JSON.parse(String(calls[0]!.init.body))).toEqual({ machine_id: "m1", session_id: "s1" });
    await a.revokeHeldToken("occ_legacy");
    const [list, del] = calls.slice(1);
    for (const c of [list!, del!]) {
      expect(c.init.credentials).toBe("omit");
      expect((c.init.headers as Record<string, string>)["Authorization"]).toBe("Bearer occ_legacy");
    }
    expect(del!.url).toBe("/api/v1/tokens/t-9");
    expect(del!.init.method).toBe("DELETE");
  });

  it("treats a held token the server no longer knows as already revoked", async () => {
    const { api: a, calls } = api(() => json(401, { error: "unauthorized", message: "unknown, revoked or expired token" }));
    await a.revokeHeldToken("occ_gone");
    expect(calls).toHaveLength(1);
  });

  it("sends the session cookie and reads /machines", async () => {
    const { api: a, calls } = api(() => json(200, { machines: [{ id: "m1", name: "box" }] }));
    const ms = await a.machines();
    expect(ms.map((m) => m.id)).toEqual(["m1"]);
    expect(calls[0]!.url).toBe("/api/v1/machines");
    expect(calls[0]!.init.credentials).toBe("include");
    expect(calls[0]!.init.method).toBe("GET");
  });

  it("writes one config key, marking a secret, and encodes key paths", async () => {
    const { api: a, calls } = api(() => json(200, { layer: "user", keys: [], toml: "" }));
    await a.putUserKey("providers.openai.apiKey", "sk-1", true);
    await a.putMachineKey("m 1", "extensions.git.enabled", false);
    await a.deleteMachineKey("m1", "providers.ollama.baseUrl");
    expect(calls[0]!.init.method).toBe("PUT");
    expect(JSON.parse(String(calls[0]!.init.body))).toEqual({ key: "providers.openai.apiKey", value: "sk-1", secret: true });
    expect(calls[1]!.url).toBe("/api/v1/machines/m%201/config");
    expect(JSON.parse(String(calls[1]!.init.body))).toEqual({ key: "extensions.git.enabled", value: false });
    expect(calls[2]!.url).toBe("/api/v1/machines/m1/config/keys/providers.ollama.baseUrl");
    expect(calls[2]!.init.method).toBe("DELETE");
  });

  it("creates an instance with name, size and region", async () => {
    const { api: a, calls } = api(() => json(202, { id: "i1", state: "creating" }));
    await a.createInstance("cloud-orrery-2", "cx22", "fsn1");
    expect(calls[0]!.url).toBe("/api/v1/instances");
    expect(JSON.parse(String(calls[0]!.init.body))).toEqual({ name: "cloud-orrery-2", size: "cx22", region: "fsn1" });
  });

  it("turns `{error, message}` into an ApiError that says what to do", async () => {
    const { api: a } = api(() => json(400, { error: "bad_name", message: "instance names use a-z, 0-9 and '-'" }));
    const e = await a.createInstance("Bad Name", "cx22", "fsn1").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    expect((e as ApiError).status).toBe(400);
    expect((e as ApiError).code).toBe("bad_name");
    expect(errorText(e)).toBe("instance names use a-z, 0-9 and '-'");
  });

  it("knows a 401 means: sign in", async () => {
    const { api: a } = api(() => json(401, { error: "unauthorized", message: "sign in" }));
    const e = (await a.me().catch((x: unknown) => x)) as ApiError;
    expect(e.unauthorized).toBe(true);
  });

  it("reports an unreachable server in words, not a TypeError", async () => {
    const { api: a } = api(() => {
      throw new TypeError("Failed to fetch");
    });
    const e = (await a.sessions().catch((x: unknown) => x)) as ApiError;
    expect(e.status).toBe(0);
    expect(e.code).toBe("unreachable");
    expect(e.message).toMatch(/unreachable/);
  });

  it("accepts an empty 202/204 body", async () => {
    const { api: a } = api(() => new Response(null, { status: 202 }));
    await expect(a.magicStart("me@example.com")).resolves.toBeUndefined();
  });

  it("points GitHub sign-in at the server's start route", () => {
    const { api: a } = api(() => json(200, {}));
    expect(a.githubStartUrl()).toBe("/api/v1/auth/github/start");
  });

  it("sends X-CSRF-Token from the orrery_csrf cookie on writes, never on reads", async () => {
    const { api: a, calls } = api(() => json(200, { machines: [], layer: "user", keys: [], toml: "" }));
    await a.machines();
    await a.putUserKeys([{ key: "notify.quiet", value: true }]);
    const h = (i: number) => calls[i]!.init.headers as Record<string, string>;
    expect(h(0)["X-CSRF-Token"]).toBeUndefined();
    expect(h(1)["X-CSRF-Token"]).toBe("csrf-1");
    expect(JSON.parse(String(calls[1]!.init.body))).toEqual({ keys: [{ key: "notify.quiet", value: true }] });
  });

  it("on 403 csrf asks GET /csrf for the token and retries once", async () => {
    let n = 0;
    const { api: a, calls } = api((c) => {
      n += 1;
      if (c.url.endsWith("/csrf")) return json(200, { header: "X-CSRF-Token", token: "fresh" });
      if (n === 1) return json(403, { error: "csrf", message: "missing or wrong X-CSRF-Token" });
      return json(202, { machine_id: "m1", id: "s1", state: "starting", attach_url: "/relay/attach/m1/s1", woken: true });
    }, null);
    const started = await a.startSession({ machine_id: "m1", repo: "o/r", agent: "main", prompt: "go" });
    expect(started.attach_url).toBe("/relay/attach/m1/s1");
    expect(calls.map((c) => c.url)).toEqual(["/api/v1/sessions", "/api/v1/csrf", "/api/v1/sessions"]);
    expect((calls[2]!.init.headers as Record<string, string>)["X-CSRF-Token"]).toBe("fresh");
  });

  it("batches config with deletes, and restarts a machine", async () => {
    const { api: a, calls } = api(() => json(200, { layer: "machine", keys: [], toml: "", restart: "node", woken: true }));
    await a.putMachineKeys("m1", [], ["providers.openai.apiKey"]);
    await a.restartMachine("m1");
    await a.restartMachine("m1", true);
    expect(JSON.parse(String(calls[0]!.init.body))).toEqual({ keys: [], delete: ["providers.openai.apiKey"] });
    expect(calls[1]!.url).toBe("/api/v1/machines/m1/restart");
    expect(JSON.parse(String(calls[1]!.init.body))).toEqual({});
    expect(JSON.parse(String(calls[2]!.init.body))).toEqual({ hard: true });
  });

  it("asks whether GitHub sign-in is on before leaving the page", async () => {
    const off = api(() => json(503, { error: "github_not_configured", message: "GitHub sign-in is off on this server: set GITHUB_CLIENT_ID" }));
    expect(await off.api.githubReady()).toMatch(/GitHub sign-in is off/);
    expect(off.calls[0]!.init.redirect).toBe("manual");
    TestBed.resetTestingModule();
    const on = api(() => new Response(null, { status: 303, headers: { Location: "https://github.com/login/oauth/authorize" } }));
    expect(await on.api.githubReady()).toBeNull();
  });
});
