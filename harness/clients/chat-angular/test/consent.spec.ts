/**
 * The consent card (Tier 1 `consent`): it renders the command, why, the
 * three answers and their keys, and emits the answer — by click and by key,
 * never from a text field, once.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { type ConsentAnswer, OrreryConsentComponent, type TranscriptItem, transcript } from "../src/public-api";
import { storeAt } from "./fixtures";

type ConsentItem = Extract<TranscriptItem, { kind: "consent" }>;

function card(answering = false): ConsentItem {
  const items = transcript(storeAt("ui-consent", 6).state(), {
    toggled: new Set(),
    echoes: new Map(),
    answering: new Set(answering ? ["prompt-1"] : []),
  });
  return items.find((i) => i.kind === "consent") as ConsentItem;
}

@Component({
  standalone: true,
  imports: [OrreryConsentComponent],
  template: `<orrery-consent [item]="item()" [keys]="keys()" (answer)="answers.push($event)" />`,
})
class Host {
  readonly item = signal<ConsentItem>(card());
  readonly keys = signal(true);
  readonly answers: { prompt: string; answer: ConsentAnswer }[] = [];
}

function mount(item: ConsentItem, keys = true) {
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.item.set(item);
  fixture.componentInstance.keys.set(keys);
  fixture.detectChanges();
  const el = (fixture.nativeElement as HTMLElement).querySelector("orrery-consent") as HTMLElement;
  return { fixture, el, answers: fixture.componentInstance.answers };
}

function press(key: string, target: EventTarget = document.body): void {
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
}

afterEach(() => TestBed.resetTestingModule());

describe("orrery-consent", () => {
  it("renders the title, the command, why it asks, the queue and the keys", () => {
    const { el } = mount(card());
    expect(el.getAttribute("aria-label")).toBe("Permission request");
    expect(el.querySelector(".title")!.textContent).toBe("Allow write?");
    expect(el.querySelector(".cmd .line")!.textContent).toBe("docs/a.md");
    expect(el.querySelector(".detail")!.textContent).toBe("write(./docs/a.md) asks: rule write(./docs/**)");
    expect(el.querySelector(".queued")!.textContent).toBe("+1 queued");
    expect(el.querySelector(".left")!.textContent).toBe("60 s left");
    const buttons = [...el.querySelectorAll("button")].map((b) => b.textContent!.trim());
    expect(buttons).toEqual(["Allow once", "Always allow", "Deny"]);
    expect([...el.querySelectorAll("kbd")].map((k) => k.textContent!.trim())).toEqual(["Y", "A", "N"]);
  });

  it("emits the answer a click picks", () => {
    const { el, answers } = mount(card());
    const deny = [...el.querySelectorAll("button")].find((b) => b.textContent!.includes("Deny"))!;
    deny.click();
    expect(answers).toEqual([{ prompt: "prompt-1", answer: "deny" }]);
  });

  it("answers by key: y once, a always, n deny", () => {
    for (const [key, answer] of [["y", "allow-once"], ["A", "allow-always"], ["n", "deny"]] as const) {
      const { answers, fixture } = mount(card());
      press(key);
      expect(answers).toEqual([{ prompt: "prompt-1", answer }]);
      fixture.destroy();
    }
  });

  it("leaves keys typed in a text field alone, and keys off on a card that is not first", () => {
    const { answers, fixture } = mount(card());
    const ta = document.createElement("textarea");
    document.body.append(ta);
    press("y", ta);
    expect(answers).toEqual([]);
    ta.remove();
    fixture.destroy();
    const off = mount(card(), false);
    press("y");
    expect(off.answers).toEqual([]);
    expect(off.el.querySelector("kbd")).toBeNull();
  });

  it("once answered, waits for the session: buttons off, no second answer", () => {
    const { el, answers } = mount(card(true));
    expect(el.getAttribute("aria-busy")).toBe("true");
    expect(el.querySelector(".wait")!.textContent).toContain("waiting for the session");
    press("y");
    for (const b of el.querySelectorAll("button")) b.click();
    expect(answers).toEqual([]);
  });
});
