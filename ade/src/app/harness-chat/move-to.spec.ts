/**
 * "Move to…" in the ADE (platform decision 0014 §9, plan 12 step 3): the
 * chat panel hands the deck a `move` for the session it shows; picking a
 * machine sends `session.handoff { to }` on the session's own connection,
 * and when the node answers `orrery.moved` the chat follows the session to
 * the other machine through the relay, by the same id.
 */

import { Component, type WritableSignal, input, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { OrrDiffComponent, OrrDotComponent, OrrFileTreeComponent, OrrIconComponent } from "@orrery/ui";
import { OrreryChatComponent, OrreryConsentComponent, OrreryTranscriptItemComponent } from "@orrery/chat";
import { type Frame, conformance } from "@orrery/client";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";

import { CloudService } from "../cloud/cloud.service";
import { DeckService } from "../deck/deck.service";
import { ProjectsStore } from "../stores/projects.store";
import { HARNESS_BACKEND } from "./harness-backend";
import { HarnessChatPanelComponent } from "./harness-chat-panel.component";
import { HarnessChatService } from "./harness-chat.service";
import { FixtureHarnessBackend } from "./fixture-backend";
import { HarnessSessionPickerComponent } from "./session-picker.component";
import { SessionChangesComponent } from "./session-changes.component";

const here = dirname(fileURLToPath(import.meta.url));
const textOnly = conformance.framesOf(conformance.parse(readFileSync(join(here, "../../../../harness/clients/conformance/text-only.jsonl"), "utf8"), "text-only"));

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string | number>("");
  readonly color = input<string | null>(null);
}
@Component({ selector: "orr-dot", template: "" })
class DotStub {
  readonly state = input<string>("idle");
  readonly pulse = input<boolean>(false);
}
@Component({ selector: "orr-diff", template: "" })
class DiffStub {
  readonly lines = input<unknown>(null);
  readonly file = input<string>("");
  readonly keys = input<boolean>(true);
}
@Component({ selector: "orr-filetree", inputs: ["files", "selected", "mode", "heading", "emptyText"], template: "" })
class FileTreeStub {}

async function render(f: { detectChanges(): void; whenStable(): Promise<unknown> }): Promise<void> {
  for (let i = 0; i < 6; i += 1) {
    await new Promise((r) => setTimeout(r, 0));
    f.detectChanges();
    await f.whenStable();
  }
}

afterEach(() => TestBed.resetTestingModule());

describe("Move to… in the ADE", () => {
  it("sends session.handoff to the picked machine, then follows the session there through the relay", async () => {
    const backend = new FixtureHarnessBackend({
      sessions: [{ id: "api-refactor", label: "kouji-dev/orrery", clients: 0, started_ms: 1 }],
      cloud: {
        signedIn: true,
        machines: [{ id: "m-vps", name: "vps", presence: "online", last_seen_at: Math.floor(Date.now() / 1000) }],
        nodes: { "m-vps": { sessions: [{ id: "api-refactor", label: "kouji-dev/orrery", clients: 0, started_ms: 1 }], history: { "api-refactor": textOnly } } },
      },
    });
    const chatLive: WritableSignal<{ address: string; move?: (to: string) => Promise<unknown> } | null> = signal(null);
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive, chatHead: signal(null), openChanges: () => undefined } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryChatComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryConsentComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryTranscriptItemComponent, { remove: { imports: [OrrDiffComponent] }, add: { imports: [DiffStub] } });
    TestBed.overrideComponent(SessionChangesComponent, { remove: { imports: [OrrIconComponent, OrrFileTreeComponent] }, add: { imports: [IconStub, FileTreeStub] } });
    TestBed.overrideComponent(HarnessSessionPickerComponent, { remove: { imports: [OrrIconComponent, OrrDotComponent] }, add: { imports: [IconStub, DotStub] } });
    await TestBed.inject(CloudService).refresh();
    // As the deck opens it (Agent mode): the session it shows.
    await TestBed.inject(HarnessChatService).ensureLocal();
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "local", address: "api-refactor" });
    await render(f);
    const el = f.nativeElement as HTMLElement;
    expect(el.querySelector("orrery-chat")).not.toBeNull();

    // The deck's "Move to…" calls this: `session.handoff` on the session's connection.
    const move = chatLive()?.move;
    expect(move).toBeTypeOf("function");
    await move!("m-vps");
    expect(backend.sent).toContainEqual(expect.objectContaining({ t: "session.handoff", session: "api-refactor", to: "m-vps" }));

    // The node closes its clients with `orrery.moved`: the chat re-attaches on vps, same id.
    backend.push("api-refactor", [
      { type: "CUSTOM", name: "orrery.moved", value: { session: "api-refactor", machine: "m-vps", machine_name: "vps", epoch: 2, by: "orrery-chat", at: 0 } } as unknown as Frame,
    ]);
    await render(f);
    expect(backend.relayOpened).toContain("ws://relay.fixture/client/m-vps/api-refactor");
    expect(el.textContent).toContain("three crates: proto, provider and kernel.");
    f.destroy();
  });
});
