/** The chat's relay credentials (security review M2): a ticket per attach, in memory only; legacy tokens dropped and revoked. */
import { TestBed } from "@angular/core/testing";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { CloudApi } from "../src/app/api/cloud-api";
import type { RelayTicket } from "../src/app/api/types";
import { CloudStore } from "../src/app/state/cloud.store";
import { LEGACY_TOKEN_KEY, RELAY_CLOCK, RelayToken, TICKET_MARGIN_MS } from "../src/app/state/relay-token";

interface Calls {
  tickets: { machine: string; session: string }[];
  revoked: string[];
}

function setup(over: Partial<Record<keyof CloudApi, unknown>> = {}): { relay: RelayToken; calls: Calls; clock: { now: number } } {
  const calls: Calls = { tickets: [], revoked: [] };
  const clock = { now: 1_000_000 };
  let n = 0;
  const api = {
    relayTicket: async (machine: string, session: string): Promise<RelayTicket> => {
      calls.tickets.push({ machine, session });
      n += 1;
      return { ticket: `occ_ticket_${n}`, expires_in: 60, machine_id: machine, session_id: session, attach_ws_url: "wss://r/client" };
    },
    revokeHeldToken: async (token: string) => {
      calls.revoked.push(token);
    },
    ...over,
  } as Partial<CloudApi>;
  TestBed.configureTestingModule({
    providers: [
      { provide: CloudApi, useValue: api },
      { provide: RELAY_CLOCK, useValue: () => clock.now },
    ],
  });
  return { relay: TestBed.inject(RelayToken), calls, clock };
}

function storageKeys(): string[] {
  const keys: string[] = [];
  for (let i = 0; i < localStorage.length; i++) keys.push(localStorage.key(i)!);
  for (let i = 0; i < sessionStorage.length; i++) keys.push(`session:${sessionStorage.key(i)!}`);
  return keys;
}

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});
afterEach(() => TestBed.resetTestingModule());

describe("RelayToken", () => {
  it("asks for a ticket per session and keeps it in memory only", async () => {
    const { relay, calls } = setup();
    expect(await relay.get("m1", "s1")).toBe("occ_ticket_1");
    expect(await relay.get("m1", "s1")).toBe("occ_ticket_1");
    expect(await relay.get("m1", "s2")).toBe("occ_ticket_2");
    expect(calls.tickets).toEqual([
      { machine: "m1", session: "s1" },
      { machine: "m1", session: "s2" },
    ]);
    expect(storageKeys()).toEqual([]);
  });

  it("shares one request between concurrent dials", async () => {
    const { relay, calls } = setup();
    const [a, b] = await Promise.all([relay.get("m", "s"), relay.get("m", "s")]);
    expect(a).toBe(b);
    expect(calls.tickets).toHaveLength(1);
  });

  it("asks again once a ticket is close to running out, or the relay refused it", async () => {
    const { relay, calls, clock } = setup();
    await relay.get("m", "s");
    clock.now += 60_000 - TICKET_MARGIN_MS - 1;
    expect(await relay.get("m", "s")).toBe("occ_ticket_1");
    clock.now += 2;
    expect(await relay.get("m", "s")).toBe("occ_ticket_2");
    relay.forget("m", "s");
    expect(await relay.get("m", "s")).toBe("occ_ticket_3");
    expect(calls.tickets).toHaveLength(3);
  });

  it("says why when no ticket can be had", async () => {
    const { relay } = setup({
      relayTicket: async () => {
        throw new Error("machine not found");
      },
    });
    await expect(relay.get("m", "s")).rejects.toThrow("No relay ticket for this session: machine not found");
  });

  it("drops and revokes the account-wide token older versions kept in localStorage", async () => {
    localStorage.setItem(`${LEGACY_TOKEN_KEY}.a1`, "occ_legacy_a1");
    localStorage.setItem(`${LEGACY_TOKEN_KEY}.anon`, "occ_legacy_anon");
    localStorage.setItem("orrery.cloud.theme", "dark");
    const { relay, calls } = setup();
    expect(await relay.migrate()).toBe(2);
    expect(calls.revoked.sort()).toEqual(["occ_legacy_a1", "occ_legacy_anon"]);
    expect(storageKeys()).toEqual(["orrery.cloud.theme"]);
    // Nothing left: a second run finds none.
    expect(await relay.migrate()).toBe(0);
  });

  it("drops a legacy token even when revoking it fails", async () => {
    localStorage.setItem(`${LEGACY_TOKEN_KEY}.a1`, "occ_legacy");
    const { relay } = setup({
      revokeHeldToken: async () => {
        throw new Error("unreachable");
      },
    });
    expect(await relay.migrate()).toBe(1);
    expect(storageKeys()).toEqual([]);
  });

  it("forgets every ticket on sign-out (CloudStore.forget)", async () => {
    localStorage.setItem(`${LEGACY_TOKEN_KEY}.a1`, "occ_legacy");
    const { relay, calls } = setup();
    await relay.get("m", "s");
    TestBed.inject(CloudStore).forget();
    await new Promise((r) => setTimeout(r, 0));
    expect(await relay.get("m", "s")).toBe("occ_ticket_2");
    expect(calls.revoked).toEqual(["occ_legacy"]);
    expect(storageKeys()).toEqual([]);
  });
});
