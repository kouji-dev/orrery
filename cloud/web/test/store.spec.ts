/** The store: one load for the shell, views derived from it, 401 means signed out, failure is said in words. */
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { ApiError, CloudApi } from "../src/app/api/cloud-api";
import type { Machine, SessionSummary } from "../src/app/api/types";
import { CloudStore } from "../src/app/state/cloud.store";
import { Router } from "@angular/router";

const machines: Machine[] = [
  { id: "m1", name: "my-desktop", kind: "computer", os: "Windows 11", size: null, node_version: "0.25.0", repos: ["kouji-dev/orrery"], presence: "online", last_seen_at: 1, active_sessions: 1, created_at: 0, instance: null },
  { id: "m2", name: "cloud-orrery-1", kind: "instance", os: "Ubuntu 24.04", size: "cx22", node_version: "0.24.9", repos: [], presence: "needs", last_seen_at: 1, active_sessions: 1, created_at: 0, instance: { id: "i1", state: "ready", monthly_cents: 835, currency: "EUR", region: "fsn1" } },
];
const sessions: SessionSummary[] = [{ machine_id: "m2", id: "api-refactor", title: null, repo: "kouji-dev/orrery", agent: "main", state: "waiting", needs_you: true, updated_at: 1 }];

function fakeApi(over: Partial<Record<keyof CloudApi, unknown>> = {}): Partial<CloudApi> {
  return {
    machines: async () => machines,
    hosts: async () => [],
    sessions: async () => sessions,
    instances: async () => [],
    sizes: async () => ({ sizes: [], regions: ["fsn1"], currency: "EUR" }),
    userConfig: async () => ({ layer: "user" as const, keys: [{ key: "providers.anthropic.apiKey", value: null, secret: true, masked: "••••abcd", updated_at: 0 }], toml: "" }),
    machineConfig: async (id: string) => ({ layer: "machine" as const, keys: [], toml: "", machine_id: id }),
    me: async () => ({ account: { id: "a", email: null, github_login: "kouji-dev", name: null, created_at: 0 }, scope: "web" as const }),
    ...over,
  } as Partial<CloudApi>;
}

function store(api: Partial<CloudApi>): CloudStore {
  TestBed.configureTestingModule({ providers: [{ provide: CloudApi, useValue: api }] });
  return TestBed.inject(CloudStore);
}

afterEach(() => TestBed.resetTestingModule());

describe("CloudStore", () => {
  it("loads once and derives the shell's counters", async () => {
    const s = store(fakeApi());
    expect(s.load()).toBe("idle");
    await s.refresh();
    expect(s.load()).toBe("ready");
    expect(s.machines().map((m) => m.name)).toEqual(["my-desktop", "cloud-orrery-1"]);
    expect(s.needs().map((x) => x.id)).toEqual(["api-refactor"]);
    expect(s.onlineLabel()).toBe("2 of 2 machines online");
    expect(s.instancesLabel()).toBe("1 instance · €8.35/mo");
    expect(s.version()).toBe("0.25.0");
    expect(s.repos().map((r) => r.repo)).toEqual(["kouji-dev/orrery"]);
    // Providers set in the user layer show as synced on every machine.
    expect(s.machines()[0]!.providers).toBe("anthropic (synced)");
  });

  it("says a failed first load in the server's words", async () => {
    const s = store(fakeApi({ machines: async () => Promise.reject(new ApiError(500, "internal", "the database is locked; try again")) }));
    await s.refresh();
    expect(s.load()).toBe("failed");
    expect(s.error()).toBe("the database is locked; try again");
    expect(s.reachable()).toBe(true);
  });

  it("marks the relay item when the API is unreachable", async () => {
    const s = store(fakeApi({ machines: async () => Promise.reject(new ApiError(0, "unreachable", "Orrery Cloud is unreachable.")) }));
    await s.refresh();
    expect(s.reachable()).toBe(false);
  });

  it("treats a 401 as signed out, and other failures as errors", async () => {
    const s = store(fakeApi({ me: async () => Promise.reject(new ApiError(401, "unauthorized", "sign in")) }));
    await expect(s.loadMe()).resolves.toBeNull();
    TestBed.resetTestingModule();
    const t = store(fakeApi({ me: async () => Promise.reject(new ApiError(503, "down", "down")) }));
    await expect(t.loadMe()).rejects.toBeInstanceOf(ApiError);
  });

  it("signs out on a 401 mid-session and goes to sign in saying why", async () => {
    let fail: ApiError | null = null;
    const nav: unknown[][] = [];
    TestBed.configureTestingModule({
      providers: [
        { provide: CloudApi, useValue: fakeApi({ machines: async () => (fail ? Promise.reject(fail) : machines) }) },
        { provide: Router, useValue: { url: "/machines", navigate: async (...a: unknown[]) => nav.push(a) } },
      ],
    });
    const s = TestBed.inject(CloudStore);
    await s.loadMe();
    await s.refresh();
    expect(s.me()).not.toBeNull();
    fail = new ApiError(401, "token_expired", "token expired (unused for 30 days): sign in again");
    await s.refresh();
    expect(s.me()).toBeNull();
    expect(s.error()).toBeNull();
    expect(nav).toEqual([[["/sign-in"], { queryParams: { expired: "1", next: "/machines" } }]]);
  });

  it("keeps machine layers it was handed after a write", async () => {
    const s = store(fakeApi());
    s.setMachineConfig("m1", { layer: "machine", keys: [{ key: "extensions.git.enabled", value: false, secret: false, masked: null, updated_at: 0 }], toml: "" });
    expect(s.machineConfigs()["m1"]!.keys[0]!.key).toBe("extensions.git.enabled");
  });
});
