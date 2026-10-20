/**
 * The deck (design App-01): its order, its walk, the next blocked card, and
 * the harness side that feeds it — a scripted node (`FixtureHarnessBackend`)
 * whose sessions the fleet discovers and whose prompts its watchers see
 * raised and settled. No `orrery`, no network, no model.
 */

import { type DiffComment, OrrBadgeComponent, OrrChangesPanelComponent, OrrDotComponent, OrrEmptyActionDirective, OrrEmptyComponent, OrrIconComponent } from "@orrery/ui";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { Component, input, model, output, provideZonelessChangeDetection, signal } from "@angular/core";
import { By } from "@angular/platform-browser";
import { TestBed } from "@angular/core/testing";
import { type Frame, conformance } from "@orrery/client";
import { afterEach, describe, expect, it } from "vitest";

import { FixtureHarnessBackend, type HarnessFixture } from "../harness-chat/fixture-backend";
import { type CloudSession, HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { CloudService } from "../cloud/cloud.service";
import { NewSessionOpener } from "./new-session-opener";
import { ProjectsStore } from "../stores/projects.store";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { NotificationService } from "../notifications/notification.service";
import { UiStore } from "../ui/ui.store";
import { type DeckCard, agentReviewFiles, harnessStatus, nextBlocked, notesByPath, orderDeck, reviewComment, rowUsage, setupLabel, walk } from "./deck-model";
import { DeckService } from "./deck.service";
import { DeckComponent } from "./deck.component";
import { TicketDispatchService } from "./ticket-dispatch.service";
import { HarnessChatService } from "../harness-chat/harness-chat.service";
import { TicketsStore } from "../stores/tickets.store";
import { HarnessChatPanelComponent } from "../harness-chat/harness-chat-panel.component";
import { DeckChangesComponent } from "./deck-changes.component";
import { DeckDialogsService } from "./deck-dialogs.service";
import { ReviewStore } from "../agents/review.store";
import { AgentsStore } from "../stores/agents.store";
import type { AgentFile } from "../models";
import { fold } from "./fleet-watchers";
import { type FleetSession, HarnessFleetService, type WatchState, projectFor } from "./harness-fleet.service";

const here = dirname(fileURLToPath(import.meta.url));
const FIXTURES = join(here, "../../../../harness/clients/conformance");

function frames(name: string): Frame[] {
  return conformance.framesOf(conformance.parse(readFileSync(join(FIXTURES, `${name}.jsonl`), "utf8"), name));
}

function card(id: string, status: DeckCard["status"], group = "payments", needs = 0): DeckCard {
  return { id, source: "agent", name: id, group, groupKey: group, status, tool: "claude", model: "m", machine: "local", needs };
}

async function until(cond: () => boolean, ms = 3000): Promise<void> {
  const end = Date.now() + ms;
  while (!cond()) {
    if (Date.now() > end) throw new Error("timed out");
    await new Promise((r) => setTimeout(r, 10));
  }
}

describe("deck order", () => {
  it("groups keep their first order; each group runs blocked → running → waiting → done → queued → idle", () => {
    const { groups, flat } = orderDeck([
      card("idle-a", "idle"),
      card("done-a", "done"),
      card("web-run", "running", "web"),
      card("run-b", "running"),
      card("blocked-z", "blocked"),
      card("waiting-a", "waiting"),
      card("queued-a", "queued"),
      card("run-a", "running"),
    ]);
    expect(groups.map((g) => g.name)).toEqual(["payments", "web"]);
    expect(flat.map((c) => c.id)).toEqual(["blocked-z", "run-a", "run-b", "waiting-a", "done-a", "queued-a", "idle-a", "web-run"]);
  });

  it("j / k walk the rail top to bottom and stop at the ends", () => {
    const { flat } = orderDeck([card("a", "running"), card("b", "waiting"), card("c", "done")]);
    expect(walk(flat, null, 1)).toBe("a");
    expect(walk(flat, null, -1)).toBe("c");
    expect(walk(flat, "a", 1)).toBe("b");
    expect(walk(flat, "c", 1)).toBe("c");
    expect(walk(flat, "a", -1)).toBe("a");
    expect(walk(flat, "gone", 1)).toBe("a");
    expect(walk([], null, 1)).toBeNull();
  });

  it("⌥N finds the next blocked card after the current one, wrapping, and nothing when none needs you", () => {
    const { flat } = orderDeck([card("x", "blocked"), card("y", "running"), card("z", "done", "other", 1), card("w", "idle", "other")]);
    expect(flat.map((c) => c.id)).toEqual(["x", "y", "z", "w"]);
    expect(nextBlocked(flat, "x")).toBe("z");
    expect(nextBlocked(flat, "z")).toBe("x");
    expect(nextBlocked(flat, null)).toBe("x");
    expect(nextBlocked(orderDeck([card("q", "running")]).flat, null)).toBeNull();
  });

  it("a harness session's status: a waiting prompt outranks a run, the cloud's word fills in", () => {
    expect(harnessStatus({ prompts: 1, running: true, finished: false })).toBe("blocked");
    expect(harnessStatus({ prompts: 0, running: true, finished: false })).toBe("running");
    // Its machine offline: idle, not the green "done" it last reported (platform decision 0013 §7).
    expect(harnessStatus({ prompts: 0, running: false, finished: false, cloudState: "done", offline: true })).toBe("idle");
    expect(harnessStatus({ prompts: 0, running: false, finished: true })).toBe("done");
    expect(harnessStatus({ prompts: 0, running: false, finished: false, cloudState: "waiting" })).toBe("waiting");
    expect(harnessStatus({ prompts: 0, running: false, finished: false, needsYou: true })).toBe("blocked");
    expect(harnessStatus({ prompts: 0, running: false, finished: false })).toBe("idle");
  });

  it("a session's repository finds its project by path or name", () => {
    const projects = [{ id: "p1", name: "orrery", path: "C:\\code\\orrery" }] as never;
    expect(projectFor(projects, "c:/code/orrery/")?.id).toBe("p1");
    expect(projectFor(projects, "/elsewhere/orrery")?.id).toBe("p1");
    expect(projectFor(projects, "kouji-dev/docs")).toBeUndefined();
  });
});

describe("fleet watchers", () => {
  it("fold: runs, the last tool, prompts raised and settled", () => {
    let s = { running: false, finished: false, prompts: [] as { id: string; reason: string; at: number }[] };
    for (const f of frames("consent-prompt")) {
      s = fold(s, f, 7);
      if ((f as { name?: string }).name === "orrery.consent.request") {
        expect(s.prompts).toEqual([{ id: "prompt-1", reason: "rm -rf target", at: 7 }]);
        expect(s.running).toBe(true);
      }
    }
    expect(s.prompts).toEqual([]);
    expect(s.finished).toBe(true);
  });
});

describe("HarnessFleetService", () => {
  afterEach(() => TestBed.resetTestingModule());

  function fleet(fixture: HarnessFixture) {
    const backend = new FixtureHarnessBackend(fixture);
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
      ],
    });
    return { svc: TestBed.inject(HarnessFleetService), backend };
  }

  it("lists nothing and starts no node when none runs", async () => {
    const { svc, backend } = fleet({ sessions: [{ id: "s1", clients: 0, started_ms: 1 }] });
    await svc.refresh();
    expect(svc.sessions()).toEqual([]);
    expect(backend.ensured).toBe(0);
  });

  it("sees a prompt raised before it looked, and drops it when another client answers first", async () => {
    const script = frames("consent-prompt");
    const upToPrompt = script.slice(0, script.findIndex((f) => (f as { name?: string }).name === "orrery.consent.request") + 1);
    const { svc, backend } = fleet({
      running: true,
      script,
      sessions: [{ id: "s1", label: "/code/orrery", clients: 0, started_ms: 1 }],
      history: { s1: upToPrompt },
    });
    await svc.refresh();
    expect(svc.sessions().map((s) => [s.key, s.group, s.machine])).toEqual([["local:s1", "orrery", "local"]]);
    await until(() => svc.prompts().length === 1);
    expect(svc.prompts()[0]!.prompt).toMatchObject({ id: "prompt-1", reason: "rm -rf target" });

    // the TUI (another client) answers: first answer wins, Needs you settles
    backend.node.answerElsewhere("prompt-1");
    await until(() => svc.prompts().length === 0);
    // a late answer from here is refused by the host
    await expect(svc.answer("local:s1", "prompt-1", "allow-once")).rejects.toThrow(/already answered/);
    svc.stop();
  });

  it("answers a prompt through the session", async () => {
    const script = frames("consent-prompt");
    const upToPrompt = script.slice(0, script.findIndex((f) => (f as { name?: string }).name === "orrery.consent.request") + 1);
    const { svc, backend } = fleet({ running: true, sessions: [{ id: "s1", clients: 0, started_ms: 1 }], history: { s1: upToPrompt } });
    await svc.refresh();
    await until(() => svc.prompts().length === 1);
    await svc.answer("local:s1", "prompt-1", "deny");
    expect(backend.sent.find((r) => r["t"] === "consent.answer")).toMatchObject({ prompt: "prompt-1", answer: "deny" });
    await until(() => svc.prompts().length === 0);
    svc.stop();
  });

  it("carries each row's cost and context, local and relayed; an unchanged poll keeps the array, a moved figure does not", async () => {
    const { svc, backend } = fleet({
      running: true,
      sessions: [
        { id: "s1", label: "/code/orrery", clients: 0, started_ms: 1, cost_usd: 0.42, ctx_pct: 63 },
        { id: "s2", clients: 0, started_ms: 1, cost_usd: null, ctx_pct: null },
      ],
      cloud: { signedIn: true, machines: [{ id: "m-1", name: "gpu-box", presence: "offline" }] },
    });
    backend.cloudSessions = async () => ({ sessions: [{ machine_id: "m-1", id: "r1", state: "running", cost_usd: 1.5, ctx_pct: 12 }] });
    await svc.refresh();
    await new Promise((r) => setTimeout(r, 50)); // the local watchers attach
    const by = (k: string) => svc.sessions().find((x) => x.key === k)!;
    expect(by("local:s1")).toMatchObject({ costUsd: 0.42, ctxPct: 63 });
    expect(by("relay:m-1/r1")).toMatchObject({ costUsd: 1.5, ctxPct: 12, machine: "gpu-box" });
    expect("costUsd" in by("local:s2") || "ctxPct" in by("local:s2")).toBe(false);

    const first = svc.sessions();
    await svc.refresh();
    expect(svc.sessions()).toBe(first);
    backend.node.rows[0]!.ctx_pct = 64;
    await svc.refresh();
    expect(svc.sessions()).not.toBe(first);
    expect(by("local:s1").ctxPct).toBe(64);
    svc.stop();
  });

  it("wake: Agent mode brings this machine's node up and lists what it holds; no harness reaches the install offer", async () => {
    const { svc, backend } = fleet({ running: false, sessions: [{ id: "s9", clients: 0, started_ms: 1, state: "hibernated", cost_usd: 0.1 }] });
    let started = 0;
    const real = backend.ensureNode.bind(backend);
    backend.ensureNode = async () => {
      started += 1;
      return real();
    };
    await svc.wake();
    await svc.wake();
    expect(started).toBe(1);
    expect(svc.sessions().map((x) => x.key)).toEqual(["local:s9"]);
    svc.stop();
  });

  it("groups a session by the repository it was started on, not its worktree; the node's own session shows once it has run", async () => {
    const { svc, backend } = fleet({
      running: true,
      sessions: [
        { id: "own", label: "/code/orrery", clients: 1, started_ms: 1, default: true, state: "idle", cost_usd: null },
        {
          id: "s1",
          label: "/home/me/.orrery/node/workspaces/worktrees/01a13cbd",
          clients: 0,
          started_ms: 2,
          state: "done",
          repo: { repo: "/code/gperf", branch: "agent/s1", workspace: "/home/me/.orrery/node/workspaces/worktrees/01a13cbd" },
        },
      ],
    });
    await svc.refresh();
    expect(svc.sessions().map((x) => x.key)).toEqual(["local:s1"]);
    expect(svc.sessions()[0]).toMatchObject({ group: "gperf", repo: "/code/gperf" });
    backend.node.rows[0]!.state = "done";
    await svc.refresh();
    expect(svc.sessions().map((x) => x.key).sort()).toEqual(["local:own", "local:s1"]);
    svc.stop();
  });

  it("this machine's node joined to Cloud: a session on both sides is one card, local; the machine's other sessions too", async () => {
    const { svc } = fleet({
      running: true,
      sessions: [{ id: "s1", label: "/w/api", clients: 0, started_ms: 1, state: "done" }],
      cloud: {
        signedIn: true,
        machines: [{ id: "m-me", name: "my-pc", presence: "online" }, { id: "m-1", name: "gpu-box", presence: "online" }],
        nodes: { "m-me": { sessions: [{ id: "s1", label: "/w/api", clients: 0, started_ms: 1 }, { id: "s2", label: "/w/api", clients: 0, started_ms: 2 }] }, "m-1": { sessions: [{ id: "r1", clients: 0, started_ms: 1 }] } },
      },
    });
    await svc.refresh();
    expect(svc.sessions().map((x) => x.key).sort()).toEqual(["local:s1", "relay:m-1/r1"]);
    expect(svc.thisMachineIds().has("m-me")).toBe(true);
    svc.stop();
  });

  it("adds the account's relayed sessions when signed in, named by machine", async () => {
    const script = frames("consent-prompt");
    const upToPrompt = script.slice(0, script.findIndex((f) => (f as { name?: string }).name === "orrery.consent.request") + 1);
    const { svc } = fleet({
      cloud: {
        signedIn: true,
        machines: [{ id: "m-1", name: "gpu-box", presence: "online" }],
        nodes: { "m-1": { sessions: [{ id: "r1", label: "/w/api", clients: 0, started_ms: 1 }], history: { r1: upToPrompt } } },
      },
    });
    await svc.refresh();
    const s = svc.sessions().find((x) => x.key === "relay:m-1/r1")!;
    expect(s).toMatchObject({ machine: "gpu-box", group: "api", target: { via: "relay", address: "m-1/r1", machineName: "gpu-box" } });
    await until(() => svc.prompts().length === 1);
    svc.stop();
  });
});

describe("live changes and setup on the deck", () => {
  afterEach(() => TestBed.resetTestingModule());

  const setupFrame = (seq: number, value: Record<string, unknown>): Frame =>
    ({ seq, type: "CUSTOM", name: "orrery.session.setup", value }) as unknown as Frame;

  it("fold: the live changes' count and totals, then none once clean", () => {
    let s: WatchState = { running: false, finished: false, prompts: [] };
    const all = frames("ui-changes");
    for (const f of all.slice(0, 3)) s = fold(s, f);
    expect(s.changes).toEqual({ files: 2, add: 14, del: 1 });
    s = fold(s, all[3]!);
    expect(s.changes).toEqual({ files: 1, add: 12, del: 0 });
    for (const f of all.slice(4)) s = fold(s, f);
    expect(s.changes).toEqual({ files: 0, add: 0, del: 0 });
  });

  it("fold: the setup, until the first turn; a failure stays", () => {
    let s: WatchState = { running: false, finished: false, prompts: [] };
    s = fold(s, setupFrame(1, { phase: "resolving" }));
    s = fold(s, setupFrame(2, { phase: "install", line: "npm ci" }));
    expect(setupLabel(s.setup, true)).toBe("setting up");
    s = fold(s, { seq: 3, type: "RUN_STARTED", threadId: "s", runId: "t" } as Frame);
    expect(setupLabel(s.setup, false)).toBeUndefined();
    s = fold(s, setupFrame(4, { phase: "failed", error: "docker: not running" }));
    s = fold(s, { seq: 5, type: "RUN_STARTED", threadId: "s", runId: "t2" } as Frame);
    expect(setupLabel(s.setup, false)).toBe("setup failed");
  });

  function deck(sessions: Partial<FleetSession>[], agents: { id: string; branch: string; tool: string }[] = [], cloudSessions = signal<CloudSession[]>([])) {
    const calls: unknown[][] = [];
    const ui = {
      openAgent: (...a: unknown[]) => calls.push(["openAgent", ...a]),
      openProject: (...a: unknown[]) => calls.push(["openProject", ...a]),
      setDiffSelection: (...a: unknown[]) => calls.push(["setDiffSelection", ...a]),
      openChat: (...a: unknown[]) => calls.push(["openChat", ...a]),
      openSpawn: () => {},
      flash: (...a: unknown[]) => calls.push(["flash", ...a]),
    };
    const full = sessions.map((x, i) => ({
      running: false,
      finished: false,
      prompts: [],
      key: `local:s${i}`,
      target: { via: "local" as const, address: `s${i}`, repo: "/code/orrery" },
      name: `s${i}`,
      group: "orrery",
      groupKey: "project:p1",
      machine: "local",
      ...x,
    }));
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
        { provide: AgentRuntimeService, useValue: { agents: signal(agents), elapsedFor: () => 0 } },
        { provide: AgentWorkStore, useValue: { totalsFor: () => null } },
        { provide: NotificationService, useValue: { pending: signal([]) } },
        { provide: HarnessFleetService, useValue: { sessions: signal(full) } },
        { provide: UiStore, useValue: ui },
        { provide: CloudService, useValue: { sessions: cloudSessions } },
        { provide: NewSessionOpener, useValue: { open: async () => void calls.push(["openNewSession"]) } },
      ],
    });
    return { svc: TestBed.inject(DeckService), calls };
  }

  it("a harness card carries its live changes and setup", () => {
    const { svc } = deck([
      { changes: { files: 3, add: 40, del: 2 } },
      { setup: { phase: "install", image: null, fromCache: false, lines: [], steps: [], ok: null, brief: null, error: null, diagnosis: null, visible: true } },
      { changes: { files: 0, add: 0, del: 0 } },
    ]);
    const [a, b, c] = svc.cards();
    expect(a!.changes).toEqual({ files: 3, add: 40, del: 2 });
    expect(svc.totals(a!)).toEqual({ files: 3, add: 40, del: 2 });
    expect(a!.setup).toBeUndefined();
    expect(b!.setup).toBe("setting up");
    expect(b!.changes).toBeUndefined();
    expect(svc.totals(c!)).toEqual({ files: 0, add: 0, del: 0 });
  });

  it("a poll that changes nothing keeps the cards and their order: the rail does not redraw", () => {
    const { svc } = deck([{ changes: { files: 1, add: 2, del: 0 } }, { running: true }]);
    const fleet = TestBed.inject(HarnessFleetService) as unknown as { sessions: ReturnType<typeof signal<Partial<FleetSession>[]>> };
    const cards = svc.cards();
    const order = svc.order();
    // The fleet polls and builds every row anew, equal to the last.
    fleet.sessions.set(structuredClone(fleet.sessions()));
    expect(svc.cards()).toBe(cards);
    expect(svc.order()).toBe(order);
    // One row changed: a new list, the other card kept as it was.
    const next = structuredClone(fleet.sessions());
    next[1] = { ...next[1], running: false, finished: true };
    fleet.sessions.set(next);
    expect(svc.cards()).not.toBe(cards);
    expect(svc.cards()[0]).toBe(cards[0]);
    expect(svc.cards()[1]).not.toBe(cards[1]);
    expect(svc.cards()[1]!.status).not.toBe(cards[1]!.status);
  });

  it("Agent mode lists harness sessions only: a CLI agent never gets a card", () => {
    const { svc } = deck([{}, { machine: "laptop", key: "relay:m/s9", target: { via: "relay", address: "m/s9" } }], [{ id: "ag1", branch: "agent/s7", tool: "claude" }]);
    expect(svc.cards().map((c) => c.source)).toEqual(["harness", "harness"]);
    expect(svc.cards().some((c) => c.agentId)).toBe(false);
    expect(svc.cards().map((c) => c.machine)).toEqual(["local", "laptop"]);
  });

  it("a needs-you jump to a CLI agent opens it in IDE mode, not a card", () => {
    const { svc, calls } = deck([{}], [{ id: "ag1", branch: "agent/s7", tool: "claude" }]);
    svc.setFace("deck");
    svc.reveal("agent:ag1");
    expect(svc.face()).toBe("ide");
    expect(calls).toContainEqual(["openAgent", "ag1"]);
  });

  it("IDE mode with a local session selected opens its workspace", () => {
    const { svc, calls } = deck([{}]);
    svc.setFace("deck");
    TestBed.tick();
    svc.switchFace("ide");
    expect(svc.face()).toBe("ide");
    expect(calls).toContainEqual(["openProject", "p1"]);
  });

  it("New session opens its dialog over Agent mode: never IDE mode, never a chat tab", () => {
    const { svc, calls } = deck([]);
    svc.setFace("deck");
    svc.newSession();
    expect(svc.face()).toBe("deck");
    expect(calls).toEqual([["openNewSession"]]);
  });

  it("a row carries the cost Orrery Cloud's heartbeat reported; a local row has none", () => {
    const cloud = signal<CloudSession[]>([{ machine_id: "m", id: "s1", state: "running", cost_usd: 0.42 }]);
    const { svc } = deck([{}, { machine: "laptop", key: "relay:m/s1", target: { via: "relay", address: "m/s1", machineName: "laptop" } }], [], cloud);
    const [local, remote] = svc.cards();
    expect(local!.cost).toBeUndefined();
    expect(remote!.cost).toBe("$0.42");
  });

  it("IDE mode with a remote session selected is refused, naming the machine", () => {
    const { svc, calls } = deck([{ machine: "laptop", key: "relay:m/s1", target: { via: "relay", address: "m/s1", machineName: "laptop" } }]);
    svc.setFace("deck");
    TestBed.tick();
    expect(svc.ideBlocked()).toBe("This session runs on laptop; IDE mode works on this machine's files.");
    svc.switchFace("ide");
    expect(svc.face()).toBe("deck");
    expect(calls).toContainEqual(["flash", "This session runs on laptop; IDE mode works on this machine's files."]);
    svc.openInIde();
    expect(svc.face()).toBe("deck");
  });

  it("Changes: one column beside the conversation — collapsed, column, with the diff — kept across launches, never IDE mode", () => {
    localStorage.removeItem("orrery.deck.changes");
    const { svc, calls } = deck([], [{ id: "ag1", branch: "agent/s7", tool: "claude" }]);
    svc.setFace("deck");
    expect(svc.changes()).toBe("collapsed");
    svc.toggleChanges();
    expect(svc.changes()).toBe("column");
    svc.toggleChanges();
    expect(svc.changes()).toBe("collapsed");
    // ⌥C cycles all three
    svc.cycleChanges();
    svc.cycleChanges();
    expect(svc.changes()).toBe("expanded");
    svc.cycleChanges();
    expect(svc.changes()).toBe("collapsed");
    // "open changes →": the column; a file: the column with its diff
    svc.openChanges(null);
    expect(svc.changes()).toBe("column");
    TestBed.tick();
    svc.openChanges("src/a.rs");
    expect(svc.changes()).toBe("expanded");
    expect(svc.changesPath()).toBe("src/a.rs");
    TestBed.tick();
    expect(localStorage.getItem("orrery.deck.changes")).toBe("expanded");
    // another card starts on its first file
    svc.select("other");
    TestBed.tick();
    expect(svc.changesPath()).toBeNull();
    // no jump to the IDE's diff, no face switch
    expect(calls).toEqual([]);
    expect(svc.face()).toBe("deck");
  });

  it("a review for a harness session goes in as one turn once its chat is up in Agent mode", () => {
    const { svc } = deck([{}]);
    const sent: string[] = [];
    const harness = svc.cards()[0]!;
    expect(svc.sendToSession("nope", "x")).toBe(false);
    expect(svc.sendToSession("s0", "Review feedback:")).toBe(true);
    expect(svc.face()).toBe("deck");
    expect(svc.selected()).toBe(harness.id);
    TestBed.tick();
    expect(sent).toEqual([]);
    svc.chatLive.set({ address: "s0", state: { send: async (t: string) => void sent.push(t) } as never, readDiff: null });
    TestBed.tick();
    expect(sent).toEqual(["Review feedback:"]);
  });

  it("agentReviewFiles / notesByPath / reviewComment: git status as the column's files, the queue's lines", () => {
    expect(
      agentReviewFiles([
        { path: "a.ts", add: 3, del: 0, state: "A" },
        { path: "d.ts", add: 0, del: 0, state: "R", oldPath: "old/d.ts" },
      ]),
    ).toEqual([
      { path: "a.ts", status: "A", add: 3, del: 0, lines: [] },
      { path: "d.ts", status: "R", add: 0, del: 0, from: "old/d.ts", lines: [] },
    ]);
    expect(notesByPath([{ file: "a.ts", fromLine: 3, toLine: 3 }, { file: "a.ts", fromLine: 7, toLine: 8 }, { file: "b.ts", fromLine: 1, toLine: 1 }])).toEqual({ "a.ts": [3, 7, 8], "b.ts": [1] });
    expect(reviewComment({ path: "src/x.ts", line: 12, side: "new", text: "rename this", index: 4, quote: "const a = 1;" })).toEqual({
      file: "src/x.ts",
      view: "diff",
      lang: "ts",
      fromLine: 12,
      toLine: 12,
      side: "new",
      snippet: "const a = 1;",
      lines: ["const a = 1;"],
      note: "rename this",
    });
  });
});

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string | number>("");
}

/** `@orrery/ui`'s signal inputs are not visible to the JIT here: the panel is a stub, its own spec lives in ui/angular. */
@Component({ selector: "orr-changes-panel", template: "<ng-content />" })
class PanelStub {
  readonly files = input<readonly { path: string; status?: string; lines: readonly unknown[] }[]>([]);
  readonly state = model<string>("column");
  readonly selected = model<string | null>(null);
  readonly mode = input("tree");
  readonly reviewTitle = input("");
  readonly commentable = input(false);
  readonly commentLabel = input("");
  readonly notes = input<Record<string, readonly number[]>>({});
  readonly openable = input(true);
  readonly emptyTextFor = input<((p: string) => string | null) | null>(null);
  readonly cycleKey = input("");
  readonly comment = output<DiffComment>();
  readonly openFile = output<string>();
  readonly modeChange = output<string>();
}

@Component({ selector: "orr-dot", template: "" })
class DotStub2 {
  readonly state = input<string>("idle");
  readonly pulse = input<boolean>(false);
}

describe("Agent mode's changes column", () => {
  afterEach(() => TestBed.resetTestingModule());

  function mount() {
    const files = signal<AgentFile[]>([
      { path: "src/a.ts", add: 1, del: 1, state: "M" },
      { path: "new.ts", add: 1, del: 0, state: "A" },
    ]);
    const reads: string[] = [];
    const deckFake = { changes: signal<"collapsed" | "column" | "expanded">("column"), changesPath: signal<string | null>(null), chatLive: signal(null), expandAsk: signal(0) };
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: DeckService, useValue: deckFake },
        { provide: DeckDialogsService, useValue: { openFiles: () => {}, worktreeOf: () => "/wt/agent-a1" } },
        { provide: AgentWorkStore, useValue: { changesFor: () => ({ status: "ready", data: files() }), scanSeqFor: () => 1, pin: () => () => {}, loadChanges: () => {} } },
        {
          provide: AgentsStore,
          useValue: {
            diff: async (id: string, path: string) => {
              reads.push(`${id}:${path}`);
              return { old: "a\nb\nc\n", new: "a\nb2\nc\n", lang: "ts" };
            },
          },
        },
      ],
    });
    TestBed.overrideComponent(DeckChangesComponent, {
      remove: { imports: [OrrChangesPanelComponent, OrrDotComponent, OrrIconComponent] },
      add: { imports: [PanelStub, DotStub2, IconStub] },
    });
    const f = TestBed.createComponent(DeckChangesComponent);
    f.componentRef.setInput("card", { id: "agent:ag1", source: "agent", agentId: "ag1", name: "stripe-retry", group: "p", groupKey: "p", status: "running", tool: "claude", model: "m", machine: "local", needs: 0 });
    const render = async () => {
      for (let i = 0; i < 4; i += 1) {
        await new Promise((r) => setTimeout(r, 0));
        f.detectChanges();
        await f.whenStable();
      }
    };
    const panel = () => f.debugElement.query(By.directive(PanelStub)).componentInstance as PanelStub;
    return { f, el: f.nativeElement as HTMLElement, render, reads, panel, deck: deckFake, review: TestBed.inject(ReviewStore) };
  }

  it("hands the panel the worktree's files with their letters; reads a diff only when it shows beside them", async () => {
    const { el, render, reads, panel, deck } = mount();
    await render();
    expect(panel().files().map((x) => [x.path, x.status])).toEqual([["src/a.ts", "M"], ["new.ts", "A"]]);
    expect(panel().reviewTitle()).toBe("Review · stripe-retry");
    expect(panel().commentLabel()).toBe("Comment for stripe-retry on");
    expect(el.querySelector("[data-testid=deck-changes-wt]")?.textContent).toContain("agent-a1");
    expect(reads).toEqual([]);
    expect(panel().emptyTextFor()!("src/a.ts")).toBe("Reading the diff…");
    // the column with the diff (a file picked): that file's worktree diff, whole
    deck.changesPath.set("src/a.ts");
    deck.changes.set("expanded");
    await render();
    expect(reads).toEqual(["ag1:src/a.ts"]);
    const a = panel().files().find((x) => x.path === "src/a.ts")!;
    expect((a.lines as { t: string; text: string }[]).map((l) => l.t + l.text)).toEqual(["ctxa", "delb", "addb2", "ctxc"]);
    expect(panel().files().find((x) => x.path === "new.ts")!.lines).toEqual([]);
  });

  it("a line comment joins the review queue as in IDE mode; the panel marks it in review", async () => {
    const { render, panel, review } = mount();
    await render();
    panel().comment.emit({ path: "src/a.ts", line: 2, side: "new", text: "keep b", index: 2, quote: "b2" });
    await render();
    expect(review.list("ag1").map((c) => [c.file, c.fromLine, c.note])).toEqual([["src/a.ts", 2, "keep b"]]);
    expect(panel().notes()).toEqual({ "src/a.ts": [2] });
  });
});

@Component({ selector: "orr-empty", template: "<ng-content />" })
class EmptyStub {
  readonly icon = input<string>("");
  readonly heading = input<string>("");
}

@Component({ selector: "orr-badge", template: "<ng-content />" })
class BadgeStub {}

describe("Agent mode's rail", () => {
  afterEach(() => TestBed.resetTestingModule());

  function mount(cards: DeckCard[], rows: Partial<FleetSession>[] = []) {
    const calls: string[] = [];
    const sel = signal<string | null>(cards[0]?.id ?? null);
    const deckFake = {
      order: signal(orderDeck(cards)),
      selected: sel,
      current: signal(cards[0] ?? null),
      changes: signal<"collapsed" | "column" | "expanded">("collapsed"),
      chatHead: signal(null),
      chatLive: signal(null),
      totals: () => null,
      select: (id: string) => sel.set(id),
      newSession: () => calls.push("newSession"),
      openInIde: () => {},
      toggleChanges: () => {},
    };
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: DeckService, useValue: deckFake },
        { provide: DeckDialogsService, useValue: {} },
        { provide: AgentRuntimeService, useValue: { now: signal(0) } },
        { provide: HarnessFleetService, useValue: { sessions: signal(rows), wake: async () => {} } },
      ],
    });
    (Element.prototype as { scrollIntoView?: () => void }).scrollIntoView ??= () => {};
    (globalThis as { CSS?: { escape(s: string): string } }).CSS ??= { escape: (x: string) => x };
    TestBed.overrideComponent(DeckComponent, {
      remove: { imports: [HarnessChatPanelComponent, DeckChangesComponent, OrrIconComponent, OrrDotComponent, OrrBadgeComponent, OrrEmptyComponent, OrrEmptyActionDirective] },
      add: { imports: [IconStub, DotStub2, EmptyStub, BadgeStub] },
    });
    const f = TestBed.createComponent(DeckComponent);
    f.detectChanges();
    return { f, el: f.nativeElement as HTMLElement, calls };
  }

  const session: DeckCard = { id: "harness:local:s1", source: "harness", chat: { via: "local", address: "s1" }, name: "s1", group: "orrery", groupKey: "p", status: "running", tool: "orrery", model: "harness", machine: "local", needs: 0 };

  it("empty: one action, New session, which starts the picker", () => {
    const { el, calls } = mount([]);
    expect(el.querySelector("[data-testid=deck-card]")).toBeNull();
    expect(el.textContent).toContain("Start an Orrery harness session");
    expect(el.querySelectorAll("button").length).toBe(1);
    const btn = el.querySelector<HTMLButtonElement>("[data-testid=deck-empty-new]")!;
    expect(btn.textContent).toContain("New session");
    btn.click();
    expect(calls).toEqual(["newSession"]);
  });

  it("every row reads machine · state · cost · ctx, local and relayed, not only the open one", () => {
    const relayed: DeckCard = { ...session, id: "harness:relay:m-1/r1", chat: { via: "relay", address: "m-1/r1", machineName: "gpu-box" }, name: "r1", machine: "gpu-box", status: "waiting" };
    const quiet: DeckCard = { ...session, id: "harness:local:s3", chat: { via: "local", address: "s3" }, name: "s3", status: "idle" };
    const { el } = mount(
      [session, relayed, quiet],
      [
        { key: "local:s1", costUsd: 0.42, ctxPct: 63 },
        { key: "relay:m-1/r1", costUsd: 1.5, ctxPct: 12 },
        { key: "local:s3" },
      ],
    );
    const rows = [...el.querySelectorAll<HTMLElement>("[data-testid=deck-card]")];
    const said = (r: HTMLElement) =>
      ["deck-row-meta", "deck-row-cost", "deck-row-ctx"].map((t) => r.querySelector(`[data-testid=${t}]`)?.textContent?.trim() ?? null);
    expect(rows.map(said)).toEqual([
      ["local · running", "$0.42", "ctx 63%"],
      ["gpu-box · waiting", "$1.50", "ctx 12%"],
      ["local · idle", null, null],
    ]);
  });

  it("a row reads machine and state; the detail draws no terminal", () => {
    const { el } = mount([session]);
    expect(el.querySelector("[data-testid=deck-row-meta]")?.textContent).toContain("local · running");
    expect(el.querySelector("app-terminal")).toBeNull();
    expect(el.textContent).not.toMatch(/\bagents?\b/i);
  });
});

describe("a ticket dispatched", () => {
  afterEach(() => TestBed.resetTestingModule());

  function setup(face: "deck" | "ide") {
    const started: unknown[] = [];
    const calls: unknown[][] = [];
    const tk = { id: "t1", title: "Fix login", notes: "It 500s on empty password", projectId: "p1" };
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: DeckService, useValue: { face: signal(face), select: (id: string) => calls.push(["select", id]) } },
        { provide: UiStore, useValue: { dispatchTicket: (t: unknown) => calls.push(["dispatchTicket", t]), flash: (m: string) => calls.push(["flash", m]) } },
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
        { provide: TicketsStore, useValue: { byId: () => tk } },
        { provide: HarnessFleetService, useValue: { refresh: async () => {} } },
        { provide: HarnessChatService, useValue: { startLocalSession: async (ask: unknown) => (started.push(ask), { id: "s9", prompted: true }) } },
      ],
    });
    return { svc: TestBed.inject(TicketDispatchService), started, calls };
  }

  it("from Agent mode starts a harness session (sessions.new) with the ticket's text as the prompt", async () => {
    const { svc, started, calls } = setup("deck");
    await svc.dispatch({ id: "t1", projectId: "p1" });
    expect(started).toEqual([{ repo: "/code/orrery", prompt: "Fix login\n\nIt 500s on empty password" }]);
    expect(calls).toContainEqual(["select", "harness:local:s9"]);
    expect(calls.some((c) => c[0] === "dispatchTicket")).toBe(false);
  });

  it("from IDE mode keeps opening the spawn dialog for a CLI agent", async () => {
    const { svc, started, calls } = setup("ide");
    await svc.dispatch({ id: "t1", projectId: "p1" });
    expect(started).toEqual([]);
    expect(calls).toEqual([["dispatchTicket", { id: "t1", projectId: "p1" }]]);
  });
});

describe("rowUsage", () => {
  it("formats a row's cost and context; nothing when the row carries neither", () => {
    expect(rowUsage({ costUsd: 0.000834, ctxPct: 21 })).toEqual({ cost: "$0.0008", ctxPct: 21 });
    expect(rowUsage({ ctxPct: 140 })).toEqual({ cost: null, ctxPct: 100 });
    expect(rowUsage({ costUsd: 2 })).toEqual({ cost: "$2.00", ctxPct: null });
    expect(rowUsage({})).toBeNull();
    expect(rowUsage(undefined)).toBeNull();
  });
});
