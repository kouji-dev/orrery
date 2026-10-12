/**
 * The Ctrl K palette, mounted: it lists machines, sessions and commands from
 * the store, filters as the query changes, and an activation goes where the
 * row says.
 */
import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { Router } from "@angular/router";
import { afterEach, describe, expect, it } from "vitest";

import { machineView, sessionView } from "../src/app/lib/views";
import { PaletteComponent } from "../src/app/shell/palette.component";
import { CloudStore } from "../src/app/state/cloud.store";
import { UiStore } from "../src/app/state/ui.store";
import { provideCloudIcons } from "../src/app/ui/icons";
import type { Machine } from "../src/app/api/types";

const raw: Machine[] = [
  { id: "m1", name: "narut-desktop", kind: "computer", os: "Windows 11", size: null, node_version: null, repos: [], presence: "online", last_seen_at: 0, active_sessions: 0, created_at: 0, instance: null },
  { id: "m2", name: "cloud-orrery-1", kind: "instance", os: "Ubuntu 24.04", size: "cx22", node_version: null, repos: [], presence: "online", last_seen_at: 0, active_sessions: 0, created_at: 0, instance: { id: "i", state: "ready", monthly_cents: 835, currency: "EUR", region: "fsn1" } },
];

function mount() {
  const nav: unknown[][] = [];
  const store = {
    machines: signal(raw.map((m) => machineView(m, { machines: raw, instances: [], sizes: [], user: null, machineConfigs: {} }))),
    sessions: signal([sessionView({ machine_id: "m2", id: "api-refactor", title: null, repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: 0 }, raw)]),
  };
  TestBed.configureTestingModule({
    providers: [
      provideCloudIcons(),
      { provide: CloudStore, useValue: store },
      { provide: Router, useValue: { navigate: async (c: unknown[]) => nav.push(c) } },
    ],
  });
  const ui = TestBed.inject(UiStore);
  const fixture = TestBed.createComponent(PaletteComponent);
  ui.openPalette();
  fixture.detectChanges();
  const cmp = fixture.componentInstance as unknown as { query: { set(v: string): void }; rows(): { label: string; value: string }[]; pick(v: unknown): void };
  return { fixture, ui, nav, cmp };
}

afterEach(() => TestBed.resetTestingModule());

describe("palette", () => {
  it("lists machines, the session and the three commands", () => {
    const { cmp } = mount();
    expect(cmp.rows().map((r) => r.label)).toEqual(["narut-desktop", "cloud-orrery-1", "api-refactor", "New session…", "Create an instance", "Connect a computer"]);
  });

  it("filters as the query changes", () => {
    const { cmp, fixture } = mount();
    cmp.query.set("instance");
    fixture.detectChanges();
    expect(cmp.rows().map((r) => r.label)).toEqual(["cloud-orrery-1", "Create an instance"]);
    cmp.query.set("ubuntu");
    expect(cmp.rows().map((r) => r.label)).toEqual(["cloud-orrery-1"]);
  });

  it("opens a session, a machine, or the New session dialog", async () => {
    const { cmp, nav, ui } = mount();
    cmp.pick("session:m2/api-refactor");
    expect(nav.at(-1)).toEqual(["/sessions", "m2", "api-refactor"]);
    expect(ui.paletteOpen()).toBe(false);
    ui.openPalette();
    cmp.pick("machine:m1");
    expect(nav.at(-1)).toEqual(["/machines", "m1"]);
    ui.openPalette();
    cmp.pick("cmd:new");
    expect(ui.paletteOpen()).toBe(false);
    expect(ui.newSession()).toEqual({});
  });
});
