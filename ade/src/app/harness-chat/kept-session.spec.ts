/**
 * A relayed session whose machine is offline (platform decision 0013 §7, plan 12 step 2): the
 * panel reads it from Orrery Cloud and draws it read-only, "Node offline since … · n not synced",
 * with "Move to cloud" asking Cloud to move it (decision 0014 §6). No relay attach is needed to read it.
 */

import { Component, input, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { OrrIconComponent } from "@orrery/ui";
import { OrreryKeptSessionComponent } from "@orrery/chat";
import { afterEach, describe, expect, it } from "vitest";

import { CloudService } from "../cloud/cloud.service";
import { DeckService } from "../deck/deck.service";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { HARNESS_BACKEND } from "./harness-backend";
import { HarnessChatPanelComponent } from "./harness-chat-panel.component";
import { FixtureHarnessBackend } from "./fixture-backend";

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string | number>("");
}

const settle = () => new Promise((r) => setTimeout(r, 0));

afterEach(() => TestBed.resetTestingModule());

describe("an offline machine's session in the ADE", () => {
  it("is read from Orrery Cloud, read-only, saying since when and what is not synced", async () => {
    const backend = new FixtureHarnessBackend({
      sessions: [],
      cloud: {
        signedIn: true,
        machines: [
          { id: "m-1", name: "gpu-box", presence: "offline", last_seen_at: Math.floor(Date.now() / 1000) - 600 },
          { id: "m-cloud", name: "cloud-1", kind: "instance", presence: "online" },
        ],
      },
    });
    backend.cloudSessions = async () => ({ sessions: [{ machine_id: "m-1", id: "nightly", state: "running", unsynced: 2 }] });
    const turn = (seq: number, payload: unknown) => ({ epoch: 1, seq, kind: "turn", key: `turn:t${seq}`, hash: "h", at: seq, body: { id: `t${seq}`, payload } });
    backend.keptLogs["nightly"] = [
      turn(1, { t: "user", input: { text: "why is the nightly red?" } }),
      turn(2, { t: "assistant", content: [{ t: "text", text: "A flaky snapshot." }], usage: {} }),
    ];
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive: signal(null), chatHead: signal(null), openChanges: () => undefined } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryKeptSessionComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    await TestBed.inject(CloudService).refresh();
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "relay", address: "m-1/nightly", machineName: "gpu-box" });
    for (let i = 0; i < 4; i += 1) {
      await settle();
      f.detectChanges();
    }
    const el = f.nativeElement as HTMLElement;
    const kept = el.querySelector("orrery-kept-session")!;
    expect(kept).not.toBeNull();
    expect(el.querySelector("orrery-chat")).toBeNull();
    expect(kept.querySelector(".kept-bar")!.textContent).toMatch(/Node offline since \d/);
    expect(kept.querySelector(".kept-bar")!.textContent).toContain("2 not synced");
    expect(kept.textContent).toContain("why is the nightly red?");
    expect(kept.textContent).toContain("A flaky snapshot.");
    // "Move to…" lists every online machine but its own; picking one asks Cloud, then the panel follows the session there.
    expect(kept.querySelector("kj-select.kept-move")).not.toBeNull();
    backend.handoffSteps = [{ state: "done", step: "attached on cloud-1", target: { machine_id: "m-cloud", name: "cloud-1" } }];
    (f.debugElement.query(By.directive(OrreryKeptSessionComponent)).componentInstance as OrreryKeptSessionComponent).handoff.emit({ request: "session.handoff", to: "m-cloud" });
    for (let i = 0; i < 4; i += 1) {
      await settle();
      f.detectChanges();
    }
    expect(backend.handoffsAsked).toEqual([{ session: "nightly", to: "m-cloud" }]);
    expect(TestBed.inject(UiStore).tabs().some((t) => t.chat?.address === "m-cloud/nightly" && t.chat.machineName === "cloud-1")).toBe(true);
    f.destroy();
  });

  it("says so when no other machine is online to move it to", async () => {
    const backend = new FixtureHarnessBackend({
      sessions: [],
      cloud: { signedIn: true, machines: [{ id: "m-1", name: "gpu-box", presence: "offline", last_seen_at: Math.floor(Date.now() / 1000) - 600 }] },
    });
    backend.cloudSessions = async () => ({ sessions: [{ machine_id: "m-1", id: "nightly", state: "running" }] });
    backend.keptLogs["nightly"] = [];
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive: signal(null), chatHead: signal(null), openChanges: () => undefined } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryKeptSessionComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    await TestBed.inject(CloudService).refresh();
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "relay", address: "m-1/nightly", machineName: "gpu-box" });
    for (let i = 0; i < 4; i += 1) {
      await settle();
      f.detectChanges();
    }
    const kept = (f.nativeElement as HTMLElement).querySelector("orrery-kept-session")!;
    const move = kept.querySelector("kj-button.kept-move")!;
    expect(move.textContent).toContain("Move to…");
    expect(move.querySelector(".kj-button")?.getAttribute("aria-disabled")).toBe("true");
    expect(backend.handoffsAsked).toEqual([]);
    f.destroy();
  });
});
