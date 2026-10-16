/** orr-pane-resizer: a right-hand column grows as the pointer moves left; keys and clamping. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { OrrPaneResizerComponent } from "../src/public-api";

afterEach(() => TestBed.resetTestingModule());

@Component({
  standalone: true,
  imports: [OrrPaneResizerComponent],
  template: `<orr-pane-resizer [side]="side()" [width]="w()" (widthChange)="w.set($event)" (reset)="w.set(300)" />`,
})
class Host {
  readonly side = signal<"left" | "right">("right");
  readonly w = signal(300);
}

function mount() {
  const fixture = TestBed.createComponent(Host);
  fixture.detectChanges();
  const handle = fixture.nativeElement.querySelector("orr-pane-resizer") as HTMLElement;
  return { fixture, handle, host: fixture.componentInstance };
}

const pointer = (type: string, x: number) => new PointerEvent(type, { clientX: x, button: 0, bubbles: true, pointerId: 1 });

describe("orr-pane-resizer", () => {
  it("a right-hand column widens as the pointer moves left, clamped to its max", () => {
    const { fixture, handle, host } = mount();
    handle.dispatchEvent(pointer("pointerdown", 900));
    window.dispatchEvent(pointer("pointermove", 780));
    expect(host.w()).toBe(420);
    window.dispatchEvent(pointer("pointermove", 0));
    expect(host.w()).toBe(640);
    window.dispatchEvent(pointer("pointerup", 0));
    window.dispatchEvent(pointer("pointermove", 900));
    expect(host.w()).toBe(640);
    fixture.detectChanges();
    expect(handle.getAttribute("aria-valuenow")).toBe("640");
  });

  it("keys move the edge, a left column the other way; double-click resets", () => {
    const { fixture, handle, host } = mount();
    handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    expect(host.w()).toBe(316);
    host.side.set("left");
    fixture.detectChanges();
    handle.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    expect(host.w()).toBe(300);
    host.w.set(500);
    handle.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(host.w()).toBe(300);
  });
});
