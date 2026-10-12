/** The API client: the paths and bodies cloud/server expects, the cookie, and errors in the server's words. */
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { API_BASE, ApiError, CloudApi, FETCH, errorText } from "../src/app/api/cloud-api";

interface Call {
  url: string;
  init: RequestInit;
}

function api(reply: (c: Call) => Response | Promise<Response>): { api: CloudApi; calls: Call[] } {
  const calls: Call[] = [];
  TestBed.configureTestingModule({
    providers: [
      { provide: API_BASE, useValue: "/api/v1" },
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
});
