/**
 * A session read from Orrery Cloud while its machine is offline (platform
 * decision 0013 §7): the kept log drawn read-only with the chat's own items,
 * the "Node offline since … · n not synced" line, and "Move to cloud" asking
 * for `session.handoff` (decision 0014).
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { KeptEntry } from "@getorrery/client";

import { HANDOFF_REQUEST, OrreryKeptSessionComponent, keptItems } from "../src/public-api";
import { settle } from "./fixtures";

const turn = (seq: number, payload: unknown): KeptEntry => ({ epoch: 1, seq, kind: "turn", key: `turn:t${seq}`, hash: "h", at: seq, body: { id: `t${seq}`, payload } });
const LOG: KeptEntry[] = [
  turn(1, { t: "user", input: { text: "fix the build" } }),
  turn(2, { t: "assistant", content: [{ t: "text", text: "Found it: a missing import." }, { t: "tool-use", call: "c1", name: "edit", input: {} }], usage: {} }),
  turn(3, { t: "tool-result", call: "c1", ref: { ext: "core", name: "edit" }, outcome: { t: "denied", rule: "r", reason: "no" } }),
];

@Component({
  standalone: true,
  imports: [OrreryKeptSessionComponent],
  template: `<orrery-kept-session [entries]="entries()" machine="pc" [offlineSince]="since" [unsynced]="unsynced()" (handoff)="asked.push($event)" />`,
})
class Host {
  readonly entries = signal<KeptEntry[]>(LOG);
  readonly unsynced = signal<number | null>(3);
  readonly since = Math.floor(Date.now() / 1000) - 60;
  readonly asked: unknown[] = [];
}

const attached: HTMLElement[] = [];
afterEach(() => {
  for (const host of attached.splice(0)) host.remove();
  TestBed.resetTestingModule();
});

describe("a session kept in Orrery Cloud", () => {
  it("reads as the live transcript's items", () => {
    expect(keptItems(LOG).map((i) => i.kind)).toEqual(["user", "asst", "tools"]);
    const tools = keptItems(LOG)[2] as Extract<ReturnType<typeof keptItems>[number], { kind: "tools" }>;
    expect(tools.rows.map((r) => [r.label, r.tone])).toEqual([["edit", "err"]]);
  });

  it("says the node is offline, what is not synced, and asks for the handoff", async () => {
    const fixture = TestBed.createComponent(Host);
    document.body.appendChild(fixture.nativeElement as HTMLElement);
    attached.push(fixture.nativeElement as HTMLElement);
    fixture.detectChanges();
    await settle();
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const bar = el.querySelector(".kept-bar")!.textContent!;
    expect(bar).toMatch(/Node offline since \d/);
    expect(bar).toContain("3 not synced");
    expect(el.textContent).toContain("fix the build");
    expect(el.textContent).toContain("Found it: a missing import.");
    expect(el.querySelector("textarea, input")).toBeNull();
    (el.querySelector(".kept-move button, .kept-move") as HTMLElement).click();
    expect(fixture.componentInstance.asked).toEqual([{ request: HANDOFF_REQUEST, to: "cloud" }]);
    fixture.componentInstance.unsynced.set(null);
    fixture.detectChanges();
    expect(el.querySelector(".kept-bar")!.textContent).not.toContain("not synced");
  });
});
