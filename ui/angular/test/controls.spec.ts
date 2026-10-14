/** orr-choices / orr-choice (choice cards) and orr-seg's block / tap forms. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { OrrChoiceComponent, OrrChoicesComponent, OrrSegComponent } from "../src/public-api";

afterEach(() => TestBed.resetTestingModule());

@Component({
  standalone: true,
  imports: [OrrChoicesComponent, OrrChoiceComponent],
  template: `
    <orr-choices id="where" label="Run on" [(value)]="where">
      <orr-choice value="desk"><span class="o-choice__title">desk</span></orr-choice>
      <orr-choice value="box" [disabled]="true">box</orr-choice>
      <orr-choice value="cloud">cloud</orr-choice>
    </orr-choices>
    <orr-choices id="size" card columns="3" [(value)]="size">
      <orr-choice value="s">Small</orr-choice>
      <orr-choice value="m">Medium</orr-choice>
    </orr-choices>
  `,
})
class ChoiceHost {
  readonly where = signal<string | null>(null);
  readonly size = signal<string | null>("m");
}

describe("orr-choices", () => {
  function mount() {
    const f = TestBed.createComponent(ChoiceHost);
    f.detectChanges();
    const el = f.nativeElement as HTMLElement;
    const cards = (id: string) => [...el.querySelectorAll<HTMLElement>(`#${id} orr-choice`)];
    return { f, el, cards };
  }

  it("draws a radiogroup of .o-choice radios, the stacked card form and the column count", () => {
    const { el, cards } = mount();
    const g = el.querySelector<HTMLElement>("#where")!;
    expect(g.getAttribute("role")).toBe("radiogroup");
    expect(g.getAttribute("aria-label")).toBe("Run on");
    expect(g.classList.contains("o-choices")).toBe(true);
    expect(cards("where").map((c) => c.getAttribute("role"))).toEqual(["radio", "radio", "radio"]);
    expect(cards("where").map((c) => c.getAttribute("aria-checked"))).toEqual(["false", "false", "false"]);
    expect(cards("where")[1]!.getAttribute("aria-disabled")).toBe("true");
    // nothing chosen: the first enabled card holds the tab stop
    expect(cards("where").map((c) => c.getAttribute("tabindex"))).toEqual(["0", "-1", "-1"]);
    const size = el.querySelector<HTMLElement>("#size")!;
    expect(size.classList.contains("o-choices--card")).toBe(true);
    expect(size.style.getPropertyValue("--n")).toBe("3");
    expect(cards("size").every((c) => c.classList.contains("o-choice--card"))).toBe(true);
    expect(cards("size").map((c) => c.getAttribute("aria-checked"))).toEqual(["false", "true"]);
    expect(cards("size").map((c) => c.getAttribute("tabindex"))).toEqual(["-1", "0"]);
  });

  it("a click or Space picks a card; a disabled card is skipped", () => {
    const { f, cards } = mount();
    cards("where")[1]!.click();
    f.detectChanges();
    expect(f.componentInstance.where()).toBe(null);
    cards("where")[2]!.click();
    f.detectChanges();
    expect(f.componentInstance.where()).toBe("cloud");
    expect(cards("where")[2]!.getAttribute("aria-checked")).toBe("true");
    cards("where")[0]!.dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true }));
    f.detectChanges();
    expect(f.componentInstance.where()).toBe("desk");
  });

  it("arrows move the focus and the choice, past disabled cards, wrapping", () => {
    const { f, cards } = mount();
    const [desk, , cloud] = cards("where");
    desk!.focus();
    desk!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    f.detectChanges();
    expect(f.componentInstance.where()).toBe("cloud");
    expect(document.activeElement).toBe(cloud);
    cloud!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    f.detectChanges();
    expect(f.componentInstance.where()).toBe("desk");
    desk!.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    f.detectChanges();
    expect(f.componentInstance.where()).toBe("cloud");
  });
});

@Component({
  standalone: true,
  imports: [OrrSegComponent],
  template: `
    <orr-seg id="plain" label="Mode" [options]="opts" value="a" />
    <orr-seg id="tap" label="Theme" block size="tap" [options]="opts" value="a" />
  `,
})
class SegHost {
  readonly opts = [
    { value: "a", label: "A" },
    { value: "b", label: "B" },
  ];
}

describe("orr-seg", () => {
  it("block fills the row (.seg-block), tap is the 36 px form (.seg-tap)", () => {
    const f = TestBed.createComponent(SegHost);
    f.detectChanges();
    const el = f.nativeElement as HTMLElement;
    const plain = el.querySelector<HTMLElement>("#plain")!;
    const tap = el.querySelector<HTMLElement>("#tap")!;
    expect(plain.style.display).toBe("inline-flex");
    expect(plain.querySelector(".kj-tabs")!.classList.contains("seg-block")).toBe(false);
    expect(tap.style.display).toBe("flex");
    const tabs = tap.querySelector<HTMLElement>(".kj-tabs")!;
    expect(tabs.classList.contains("seg-block")).toBe(true);
    expect(tabs.classList.contains("seg-tap")).toBe(true);
  });
});
