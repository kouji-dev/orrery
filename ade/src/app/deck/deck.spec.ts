/**
 * The deck (design App-01): its order, its walk, the next blocked card, and
 * the harness side that feeds it — a scripted node (`FixtureHarnessBackend`)
 * whose sessions the fleet discovers and whose prompts its watchers see
 * raised and settled. No `orrery`, no network, no model.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { Component, input, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { type Frame, conformance } from "@orrery/client";
import { afterEach, describe, expect, it } from "vitest";

import { FixtureHarnessBackend, type HarnessFixture } from "../harness-chat/fixture-backend";
import { HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { ProjectsStore } from "../stores/projects.store";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { NotificationService } from "../notifications/notification.service";
import { UiStore } from "../ui/ui.store";
import { type DeckCard, agentChangeRows, harnessStatus, nextBlocked, orderDeck, setupLabel, walk } from "./deck-model";
import { DeckService } from "./deck.service";
import { AgentChangesComponent } from "./agent-changes.component";
import { SessionChangesComponent } from "../harness-chat/session-changes.component";
import { IconComponent } from "../shared/icon.component";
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

  function deck(sessions: Partial<FleetSession>[], agents: { id: string; branch: string; tool: string }[] = []) {
    const calls: unknown[][] = [];
    const ui = {
      openAgent: (...a: unknown[]) => calls.push(["openAgent", ...a]),
      openProject: (...a: unknown[]) => calls.push(["openProject", ...a]),
      setDiffSelection: (...a: unknown[]) => calls.push(["setDiffSelection", ...a]),
      openChat: () => {},
      openSpawn: () => {},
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
      ],
    });
    return { svc: TestBed.inject(DeckService), calls };
  }

  it("a harness card carries its live changes and setup", () => {
    const { svc } = deck([
      { changes: { files: 3, add: 40, del: 2 } },
      { setup: { phase: "install", image: null, fromCache: false, lines: [], steps: [], ok: null, brief: null, error: null, visible: true } },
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

  it("Changes: the session's review in agent mode, local or relayed alike — never the Full IDE", () => {
    const { svc, calls } = deck([], [{ id: "ag1", branch: "agent/s7", tool: "claude" }]);
    svc.setFace("deck");
    expect(svc.openChanges({ via: "local", address: "s7", branch: "agent/s7" }, "src/a.rs")).toBe(true);
    expect(svc.changesRequest()).toEqual({ address: "s7", path: "src/a.rs", n: 1 });
    expect(svc.openChanges({ via: "relay", address: "m/s8" })).toBe(true);
    expect(svc.changesRequest()).toEqual({ address: "m/s8", path: null, n: 2 });
    expect(svc.openChanges(undefined)).toBe(false);
    // no jump to the IDE's diff, no face switch
    expect(calls).toEqual([]);
    expect(svc.face()).toBe("deck");
  });

  it("Changes of an external agent: its worktree review in place, in agent mode — the Full IDE only on ask", () => {
    const { svc, calls } = deck([], [{ id: "ag1", branch: "agent/x", tool: "claude" }]);
    svc.setFace("deck");
    const ag = svc.cards().find((c) => c.agentId === "ag1")!;
    expect(svc.showsAgentChanges(ag)).toBe(false);
    expect(svc.openAgentChanges(ag, "src/a.ts")).toBe(true);
    expect(svc.agentChanges()).toEqual({ agentId: "ag1", path: "src/a.ts" });
    expect(svc.showsAgentChanges(ag)).toBe(true);
    expect(calls).toEqual([]);
    expect(svc.face()).toBe("deck");
    svc.closeAgentChanges();
    expect(svc.showsAgentChanges(ag)).toBe(false);
    // a harness card is not an external agent: its review goes through openChanges
    expect(svc.openAgentChanges({ ...ag, agentId: undefined })).toBe(false);
    expect(svc.openAgentChanges(null)).toBe(false);
    // the secondary action still reaches the IDE's diff
    svc.openInIde(ag, "diff");
    expect(svc.face()).toBe("ide");
  });

  it("agentChangeRows: git status as the review's rows", () => {
    expect(
      agentChangeRows([
        { path: "a.ts", add: 3, del: 0, state: "A" },
        { path: "b.ts", add: 1, del: 2, state: "M" },
        { path: "c.ts", add: 0, del: 9, state: "D" },
        { path: "d.ts", add: 0, del: 0, state: "R", oldPath: "old/d.ts" },
      ]),
    ).toEqual([
      { path: "a.ts", add: 3, del: 0, kind: "added", binary: false },
      { path: "b.ts", add: 1, del: 2, kind: "modified", binary: false },
      { path: "c.ts", add: 0, del: 9, kind: "deleted", binary: false },
      { path: "d.ts", add: 0, del: 0, kind: "modified", binary: false },
    ]);
  });
});

@Component({ selector: "app-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string>("");
}

describe("an external agent's changes review in the deck", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("draws the worktree's files and the selected file's worktree diff with the session review, re-read on a scan", async () => {
    const files = signal<AgentFile[]>([
      { path: "src/a.ts", add: 1, del: 1, state: "M" },
      { path: "new.ts", add: 1, del: 0, state: "A" },
    ]);
    const seq = signal(1);
    const pins: string[] = [];
    const reads: string[] = [];
    let text = "b2";
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        {
          provide: AgentWorkStore,
          useValue: {
            changesFor: () => ({ status: "ready", data: files() }),
            scanSeqFor: () => seq(),
            pin: (id: string) => (pins.push(id), () => {}),
            loadChanges: () => {},
          },
        },
        {
          provide: AgentsStore,
          useValue: {
            diff: async (id: string, path: string) => {
              reads.push(`${id}:${path}`);
              return { old: "a\nb\nc\n", new: `a\n${text}\nc\n`, lang: "ts" };
            },
          },
        },
      ],
    });
    TestBed.overrideComponent(SessionChangesComponent, { remove: { imports: [IconComponent] }, add: { imports: [IconStub] } });
    const f = TestBed.createComponent(AgentChangesComponent);
    f.componentRef.setInput("agentId", "ag1");
    const render = async () => {
      for (let i = 0; i < 4; i += 1) {
        await new Promise((r) => setTimeout(r, 0));
        f.detectChanges();
        await f.whenStable();
      }
    };
    await render();
    const el = f.nativeElement as HTMLElement;
    expect(pins).toEqual(["ag1"]);
    expect([...el.querySelectorAll("[data-testid=sc-file] .p")].map((x) => x.textContent)).toEqual(["src/a.ts", "new.ts"]);
    expect(el.querySelector("[data-testid=sc-count]")?.textContent).toBe("2");
    expect(reads).toEqual(["ag1:src/a.ts"]);
    expect(el.querySelector("[data-testid=sc-diff]")?.textContent).toContain("b2");
    // a scan with the same counts: the diff is read again
    text = "b3";
    seq.set(2);
    await render();
    expect(reads).toEqual(["ag1:src/a.ts", "ag1:src/a.ts"]);
    expect(el.querySelector("[data-testid=sc-diff]")?.textContent).toContain("b3");
  });
});
