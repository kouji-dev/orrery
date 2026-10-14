/**
 * Polls that answer what they answered last time wake nothing (plan 09 item G): the fleet's
 * `sessions.list` every 4 s and Orrery Cloud's every 15 s used to rebuild every session, every
 * deck card and the changes column on each tick, so the Git files panel flickered while idle.
 */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { type DiffLine } from "@orrery/ui";
import { type TranscriptItem } from "@orrery/chat";
import { afterEach, describe, expect, it } from "vitest";

import { CloudService } from "../cloud/cloud.service";
import { FixtureHarnessBackend } from "../harness-chat/fixture-backend";
import { HARNESS_BACKEND } from "../harness-chat/harness-backend";
import { sameEditsItem } from "../harness-chat/session-changes.component";
import { ProjectsStore } from "../stores/projects.store";
import { sameJson } from "../utils";
import { HarnessFleetService } from "./harness-fleet.service";

describe("sameJson", () => {
  it("equal plain data in new objects is the same; any moved value is not", () => {
    expect(sameJson([{ id: "s1", n: 1 }], [{ id: "s1", n: 1 }])).toBe(true);
    expect(sameJson([{ id: "s1", n: 1 }], [{ id: "s1", n: 2 }])).toBe(false);
    expect(sameJson(null, null)).toBe(true);
    expect(sameJson([], null)).toBe(false);
  });
});

describe("sameEditsItem", () => {
  const lines: DiffLine[] = [{ t: "add", b: 1, text: "fn main() {}" }];
  const item = (open: boolean, ls: DiffLine[] = lines): TranscriptItem =>
    ({ kind: "edits", key: "changes:a.rs", title: "a.rs", add: 1, del: 0, files: [{ name: "a.rs", add: 1, del: 0, lines: ls }], diff: [], open }) as unknown as TranscriptItem;

  it("the same card rebuilt by a frame is the same; a fold or a line is not", () => {
    expect(sameEditsItem(item(true), item(true, lines.map((l) => ({ ...l }))))).toBe(true);
    expect(sameEditsItem(item(true), item(false))).toBe(false);
    expect(sameEditsItem(item(true), item(true, [{ t: "add", b: 1, text: "fn x() {}" }]))).toBe(false);
    expect(sameEditsItem(null, null)).toBe(true);
    expect(sameEditsItem(item(true), null)).toBe(false);
  });
});

describe("an unchanged poll keeps every array", () => {
  afterEach(() => TestBed.resetTestingModule());

  function mount() {
    const backend = new FixtureHarnessBackend({ running: true, sessions: [{ id: "s1", label: "/code/orrery", clients: 0, started_ms: 1 }] });
    TestBed.configureTestingModule({
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
      ],
    });
    return { fleet: TestBed.inject(HarnessFleetService), cloud: TestBed.inject(CloudService), backend };
  }

  it("the fleet's sessions (what the deck's cards come from) keep their identity across polls", async () => {
    const { fleet } = mount();
    await fleet.refresh();
    await new Promise((r) => setTimeout(r, 50)); // the session's watcher attaches
    const first = fleet.sessions();
    expect(first.map((s) => s.key)).toEqual(["local:s1"]);
    await fleet.refresh();
    await fleet.refresh();
    expect(fleet.sessions()).toBe(first);
    fleet.stop();
  });

  it("a watcher patch that changes nothing keeps them too; a real one does not", async () => {
    const { fleet } = mount();
    await fleet.refresh();
    fleet.patch("local:s1", { running: true });
    const running = fleet.sessions();
    fleet.patch("local:s1", { running: true });
    expect(fleet.sessions()).toBe(running);
    fleet.patch("local:s1", { running: false });
    expect(fleet.sessions()).not.toBe(running);
    fleet.stop();
  });

  it("Orrery Cloud's machines and sessions keep their arrays when the answer did not move", async () => {
    const { cloud } = mount();
    await cloud.refresh();
    const machines = cloud.machines();
    const sessions = cloud.sessions();
    const status = cloud.status();
    await cloud.refresh();
    expect(cloud.machines()).toBe(machines);
    expect(cloud.sessions()).toBe(sessions);
    expect(cloud.status()).toBe(status);
  });
});
