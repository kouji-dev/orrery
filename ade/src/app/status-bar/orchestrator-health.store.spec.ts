import { Injector, runInInjectionContext } from "@angular/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BRIDGE, Bridge } from "../data-source/bridge";
import { OrchestratorHealth } from "../models";
import { ORCHESTRATOR_POLL_MS, OrchestratorHealthStore } from "./orchestrator-health.store";

function make(answers: Array<OrchestratorHealth | Error>) {
  const invoke = vi.fn(async () => {
    const a = answers.length > 1 ? answers.shift()! : answers[0];
    if (a instanceof Error) throw a;
    return a;
  });
  const bridge = { invoke } as unknown as Bridge;
  const injector = Injector.create({ providers: [{ provide: BRIDGE, useValue: bridge }] });
  return { store: runInInjectionContext(injector, () => new OrchestratorHealthStore()), invoke };
}

const ok: OrchestratorHealth = { status: "healthy", agents: 2, reason: null };

describe("OrchestratorHealthStore", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("is null until the backend answers, then mirrors the answer", async () => {
    const { store, invoke } = make([ok]);
    expect(store.health()).toBeNull();
    await vi.advanceTimersByTimeAsync(0);
    expect(invoke).toHaveBeenCalledWith("orchestrator_health");
    expect(store.health()).toEqual(ok);
  });

  it("stays null when the backend never answers (browser dev server)", async () => {
    const { store } = make([new Error("no backend")]);
    await vi.advanceTimersByTimeAsync(ORCHESTRATOR_POLL_MS * 2);
    expect(store.health()).toBeNull();
  });

  it("polls, follows degraded, and reads down once an answering backend stops answering", async () => {
    const degraded: OrchestratorHealth = { status: "degraded", agents: 1, reason: "process-tree job object is missing" };
    const { store } = make([ok, degraded, new Error("ipc closed")]);
    await vi.advanceTimersByTimeAsync(0);
    expect(store.health()?.status).toBe("healthy");
    await vi.advanceTimersByTimeAsync(ORCHESTRATOR_POLL_MS);
    expect(store.health()).toEqual(degraded);
    await vi.advanceTimersByTimeAsync(ORCHESTRATOR_POLL_MS);
    expect(store.health()?.status).toBe("down");
    expect(store.health()?.reason).toContain("restart Orrery");
  });
});
