/**
 * The ADE's one Cloud connection (platform plan 14 step 6): its states, the backoff, and the
 * event stream driving re-reads, against the scripted Cloud (`FixtureHarnessBackend`).
 */

import { provideZonelessChangeDetection } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { FixtureHarnessBackend, type CloudFixture } from "../harness-chat/fixture-backend";
import { HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { linkAfterFailure, linkLabel, noEventStream } from "./cloud-link";
import { CloudService } from "./cloud.service";

afterEach(() => {
  vi.useRealTimers();
  TestBed.resetTestingModule();
});

function setup(cloud: CloudFixture): { svc: CloudService; backend: FixtureHarnessBackend } {
  const backend = new FixtureHarnessBackend({ cloud });
  TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: HARNESS_BACKEND, useValue: backend }] });
  return { svc: TestBed.inject(CloudService), backend };
}

const settle = async () => {
  for (let i = 0; i < 8; i += 1) await Promise.resolve();
};

describe("the link's states", () => {
  it("maps a failure to what to do, with the backoff on retries", () => {
    expect(linkAfterFailure({ code: "not_signed_in", message: "x" }, 0, 0)).toEqual({ state: "signed_out" });
    expect(linkAfterFailure({ code: "unauthorized", message: "revoked" }, 3, 0)).toEqual({ state: "sign_in_again", message: "revoked" });
    expect(linkAfterFailure({ code: "unreachable", message: "down" }, 0, 100)).toEqual({ state: "unreachable", retryAt: 1_100, message: "down" });
    expect(linkAfterFailure({ code: "unreachable", message: "down" }, 9, 0)).toMatchObject({ retryAt: 30_000 });
  });

  it("an older cloud without the stream is not an outage", () => {
    expect(noEventStream({ code: "refused", message: "HTTP 404: not found" })).toBe(true);
    expect(noEventStream({ code: "refused", message: "relay_hook_disabled: set RELAY_TOKEN" })).toBe(false);
  });

  it("says the countdown", () => {
    expect(linkLabel({ state: "unreachable", retryAt: 4_000, message: "" }, 1_000)).toBe("Cloud unreachable · retry in 3s");
    expect(linkLabel({ state: "connected" }, 0)).toBe("Cloud");
    expect(linkLabel({ state: "sign_in_again", message: "" }, 0)).toBe("Cloud: sign in again");
  });
});

describe("the event stream", () => {
  it("connects when signed in, re-reads on an event, and resumes from the last id after a drop", async () => {
    vi.useFakeTimers();
    const { svc, backend } = setup({ signedIn: true, events: true, machines: [] });
    svc.startLink();
    await vi.advanceTimersByTimeAsync(0);
    await settle();
    expect(svc.link().state).toBe("connected");
    expect(svc.eventsUp()).toBe(true);

    const machines = vi.spyOn(backend, "cloudMachines");
    const heard: string[] = [];
    svc.onEvent((e) => heard.push(e.kind));
    backend.emitCloud("lease", { session_id: "s1", machine_id: "m1", epoch: 4 }, "41");
    await vi.advanceTimersByTimeAsync(200);
    expect(heard).toEqual(["lease"]);
    expect(svc.epochs()["s1"]).toBe(4);
    expect(machines).toHaveBeenCalled();

    backend.dropCloud();
    expect(svc.link()).toMatchObject({ state: "unreachable" });
    expect(svc.eventsUp()).toBe(false);
    await vi.advanceTimersByTimeAsync(1_000);
    await settle();
    expect(svc.link().state).toBe("connected");
    expect(backend.cloudEventsAsked).toEqual([null, "41"]);
  });

  it("a refused token stops and says sign in again; signed out says so", async () => {
    const { svc } = setup({ signedIn: true, events: true, unauthorized: true });
    svc.startLink();
    await vi.waitFor(() => expect(svc.link().state).toBe("sign_in_again"));
    await svc.signOut();
    expect(svc.link().state).toBe("signed_out");
  });

  it("without the stream the link is what the polls say", async () => {
    const { svc } = setup({ signedIn: true, machines: [] });
    svc.startLink();
    await vi.waitFor(() => expect(svc.link().state).toBe("connected"));
    expect(svc.eventsUp()).toBe(false);
  });
});
