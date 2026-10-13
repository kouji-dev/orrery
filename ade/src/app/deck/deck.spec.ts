/**
 * The deck (design App-01): its order, its walk, the next blocked card, and
 * the harness side that feeds it — a scripted node (`FixtureHarnessBackend`)
 * whose sessions the fleet discovers and whose prompts its watchers see
 * raised and settled. No `orrery`, no network, no model.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { type Frame, conformance } from "@orrery/client";
import { afterEach, describe, expect, it } from "vitest";

import { FixtureHarnessBackend, type HarnessFixture } from "../harness-chat/fixture-backend";
import { HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { ProjectsStore } from "../stores/projects.store";
import { type DeckCard, harnessStatus, nextBlocked, orderDeck, walk } from "./deck-model";
import { fold } from "./fleet-watchers";
import { HarnessFleetService, projectFor } from "./harness-fleet.service";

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
