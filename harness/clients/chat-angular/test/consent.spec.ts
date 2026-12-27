/**
 * The consent card (Tier 1 `consent`): it renders the command, why, the
 * three answers and their keys, and emits the answer — by click and by key,
 * never from a text field, once.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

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
  template: `<orrery-consent [item]="item()" [keys]="keys()" [flat]="flat()" (answer)="answers.push($event)" />`,
})
class Host {
  readonly item = signal<ConsentItem>(card());
  readonly keys = signal(true);
  readonly flat = signal(false);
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

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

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

  it("shows a command of three lines whole, in the flat card and the full one", () => {
    const item: ConsentItem = { ...card(), cmd: "first\nsecond\nthird", detail: "first\nsecond\nthird asks: rule" };
    const full = mount(item);
    expect(full.el.querySelector(".cmd .line")!.textContent).toContain("third");
    expect(full.el.querySelector(".detail")!.textContent).toContain("third asks");
    full.fixture.destroy();
    const fixture = TestBed.createComponent(Host);
    fixture.componentInstance.item.set(item);
    fixture.componentInstance.flat.set(true);
    fixture.detectChanges();
    const flat = (fixture.nativeElement as HTMLElement).querySelector("orrery-consent") as HTMLElement;
    expect(flat.querySelector(".o-consent__cmd")!.textContent).toContain("third");
    expect(flat.querySelector(".detail")!.textContent).toContain("third asks");
    fixture.destroy();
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
      vi.advanceTimersByTime(499);
      press(key);
      expect(answers, "a key already on its way").toEqual([]);
      vi.advanceTimersByTime(500);
      press(key);
      expect(answers).toEqual([{ prompt: "prompt-1", answer }]);
      fixture.destroy();
    }
  });

  it("leaves keys typed in a text field alone, and keys off on a card that is not first", () => {
    const { answers, fixture } = mount(card());
    vi.advanceTimersByTime(500);
    const ta = document.createElement("textarea");
    document.body.append(ta);
    press("y", ta);
    expect(answers).toEqual([]);
    ta.remove();
    fixture.destroy();
    const off = mount(card(), false);
    vi.advanceTimersByTime(500);
    press("y");
    expect(off.answers).toEqual([]);
    expect(off.el.querySelector("kbd")).toBeNull();
  });

  it("a card that waited behind another starts its half second when its turn comes", () => {
    const { answers, fixture } = mount(card(), false);
    vi.advanceTimersByTime(20_000);
    fixture.componentInstance.keys.set(true);
    fixture.detectChanges();
    press("y");
    expect(answers).toEqual([]);
    vi.advanceTimersByTime(500);
    press("y");
    expect(answers).toHaveLength(1);
  });

  it("a key typed elsewhere starts the half second again, and a held key answers nothing", () => {
    const { answers } = mount(card());
    const ta = document.createElement("textarea");
    document.body.append(ta);
    vi.advanceTimersByTime(450);
    press("x", ta);
    vi.advanceTimersByTime(100);
    press("a");
    expect(answers).toEqual([]);
    vi.advanceTimersByTime(500);
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "y", bubbles: true, repeat: true }));
    expect(answers).toEqual([]);
    // A word begun at the card: its other letters answer nothing.
    for (const k of "the any") press(k);
    expect(answers).toEqual([]);
    ta.remove();
  });

  it("once answered, waits for the session: buttons off, no second answer", () => {
    const { el, answers } = mount(card(true));
    vi.advanceTimersByTime(500);
    expect(el.getAttribute("aria-busy")).toBe("true");
    expect(el.querySelector(".wait")!.textContent).toContain("waiting for the session");
    press("y");
    for (const b of el.querySelectorAll("button")) b.click();
    expect(answers).toEqual([]);
  });
});
