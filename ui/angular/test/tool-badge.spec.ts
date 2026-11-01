/** orr-tool-badge: Orrery is a known agent tool — its glyph, painted in --tool-orrery. */

import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { OrrToolBadgeComponent } from "../src/public-api";

describe("orr-tool-badge", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("draws Orrery with its brand mark, tinted with its own tool colour", () => {
    const fx = TestBed.createComponent(OrrToolBadgeComponent);
    fx.componentRef.setInput("tool", "orrery");
    fx.detectChanges();
    const el = fx.nativeElement as HTMLElement;
    expect(el.querySelector("orr-logo")).not.toBeNull();
    expect(el.textContent?.trim()).toBe("");
    expect(fx.componentInstance.accent()).toBe("var(--tool-orrery)");
  });

  it("an unknown tool shows its first letter in --ink-3", () => {
    const fx = TestBed.createComponent(OrrToolBadgeComponent);
    fx.componentRef.setInput("tool", "zed");
    fx.detectChanges();
    expect((fx.nativeElement as HTMLElement).textContent?.trim()).toBe("Z");
    expect(fx.componentInstance.accent()).toBe("var(--ink-3)");
  });
});
