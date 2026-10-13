/**
 * Needs you (design App-04): the count across every agent, the deck's order,
 * answering each prompt the way it came, and a prompt settled elsewhere
 * leaving the list by itself.
 */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DeckService } from "../deck/deck.service";
import { type FleetSession, HarnessFleetService, type HarnessPrompt } from "../deck/harness-fleet.service";
import type { AgentNotification } from "../models";
import { NotificationService } from "../notifications/notification.service";
import { UiStore } from "../ui/ui.store";
import { age } from "./needs-you-pill.component";
import { NeedsYouService } from "./needs-you.service";

function note(id: string, agentId: string, kind: AgentNotification["kind"], extra: Partial<AgentNotification> = {}): AgentNotification {
  return { id, agentId, agentName: agentId, kind, title: "t", detail: "d", createdAt: 1000, status: "pending", ...extra };
}

function session(key: string, prompts: HarnessPrompt[]): FleetSession {
  return {
    key,
    target: { via: "local", address: key.split(":")[1]! },
    name: key.split(":")[1]!,
    group: "g",
    groupKey: "g",
    machine: "local",
    running: true,
    finished: false,
    prompts,
  };
}

describe("NeedsYouService", () => {
  afterEach(() => TestBed.resetTestingModule());

  function setup() {
    const pending = signal<AgentNotification[]>([]);
    const harness = signal<FleetSession[]>([]);
    const notifications = { pending, accept: vi.fn(), reject: vi.fn(), review: vi.fn(), dismiss: vi.fn() };
    const fleet = {
      prompts: () => harness().flatMap((s) => s.prompts.map((p) => ({ session: s, prompt: p }))),
      answer: vi.fn(async () => undefined),
    };
    const flat = signal([{ id: "agent:a2" }, { id: "harness:local:s1" }, { id: "agent:a1" }]);
    const deck = { order: () => ({ groups: [], flat: flat() }), reveal: vi.fn() };
    const ui = { flash: vi.fn() };
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: NotificationService, useValue: notifications },
        { provide: HarnessFleetService, useValue: fleet },
        { provide: DeckService, useValue: deck },
        { provide: UiStore, useValue: ui },
      ],
    });
    return { svc: TestBed.inject(NeedsYouService), pending, harness, notifications, fleet, deck, ui };
  }

  it("counts every prompt from every agent, in the deck's order", () => {
    const { svc, pending, harness } = setup();
    expect(svc.count()).toBe(0);
    pending.set([
      note("n1", "a1", "permission", { tool: "Bash", command: "pnpm add p-retry@5" }),
      note("n2", "a2", "question", { summary: "Storage backend decision" }),
      note("n3", "a1", "done"),
    ]);
    harness.set([session("local:s1", [{ id: "prompt-1", reason: "rm -rf target", at: 5 }])]);
    expect(svc.count()).toBe(4);
    expect(svc.items().map((i) => [i.cardId, i.kind, i.title])).toEqual([
      ["agent:a2", "decision", "Storage backend decision"],
      ["harness:local:s1", "permission", "rm -rf target"],
      ["agent:a1", "permission", "Run shell command"],
      ["agent:a1", "review", "Ready to merge"],
    ]);
  });

  it("a prompt settled elsewhere leaves by itself", () => {
    const { svc, pending, harness } = setup();
    pending.set([note("n1", "a1", "permission")]);
    harness.set([session("local:s1", [{ id: "prompt-1", reason: "x", at: 5 }])]);
    expect(svc.count()).toBe(2);
    // the agent moved on (hook bridge dismisses), another client answered (resolved frame)
    pending.set([]);
    harness.set([session("local:s1", [])]);
    expect(svc.count()).toBe(0);
  });

  it("answers the way the prompt came: the hook bridge, or consent.answer", async () => {
    const { svc, pending, harness, notifications, fleet, ui } = setup();
    pending.set([note("n1", "a1", "permission"), note("n3", "a1", "done")]);
    harness.set([session("local:s1", [{ id: "prompt-1", reason: "x", at: 5 }])]);
    const [h, p, r] = svc.items();
    await svc.answer(p!, "allow");
    expect(notifications.accept).toHaveBeenCalledWith(p!.notification);
    await svc.answer(p!, "deny");
    expect(notifications.reject).toHaveBeenCalledWith(p!.notification);
    await svc.answer(r!, "allow");
    expect(notifications.review).toHaveBeenCalledWith(r!.notification);
    await svc.answer(h!, "allow");
    expect(fleet.answer).toHaveBeenCalledWith("local:s1", "prompt-1", "allow-once");
    // a late answer is refused by the host: say so, do not throw
    fleet.answer.mockRejectedValueOnce(new Error("prompt `prompt-1` is already answered (the first answer wins)"));
    await svc.answer(h!, "deny");
    expect(ui.flash).toHaveBeenLastCalledWith(expect.stringContaining("already answered"));
  });

  it("jumps to the conversation in the deck", () => {
    const { svc, pending, deck } = setup();
    pending.set([note("n1", "a1", "permission")]);
    svc.open(svc.items()[0]!);
    expect(deck.reveal).toHaveBeenCalledWith("agent:a1");
  });

  it("ages read like the design", () => {
    expect(age(1000, 1000 + 30_000)).toBe("now");
    expect(age(0, 4 * 60_000)).toBe("4m");
    expect(age(0, 2 * 3_600_000)).toBe("2h");
  });
});
