/**
 * The chat draws on the shared design system (decision 0010): no palette of
 * its own, `inherit` takes the page's theme, a pinned theme is a `data-theme`
 * on the host, and code sits on `--well` in both themes.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { TOKENS_CSS, animTheme, hostTheme, pageTheme } from "../src/lib/theme";
import { OrrerySessionRailComponent } from "../src/lib/session-rail.component";
import type { ChatTheme } from "../src/lib/theme";

const LIB = join(__dirname, "../src/lib");

describe("chat theme", () => {
  it("pins a theme as data-theme on the host; inherit sets none", () => {
    expect(hostTheme("inherit")).toBeNull();
    expect(hostTheme("graphite")).toBe("graphite");
    expect(hostTheme("paper")).toBe("paper");
  });

  it("draws the mark in the pinned theme, else the page's, else the OS's", () => {
    expect(animTheme("paper", true)).toBe("paper");
    expect(animTheme("inherit", true, "paper")).toBe("paper");
    expect(animTheme("inherit", false, "orrery-light")).toBe("paper");
    expect(animTheme("inherit", false, "graphite")).toBe("graphite");
    expect(animTheme("inherit", true, null)).toBe("graphite");
    expect(animTheme("inherit", false)).toBe("paper");
  });

  it("finds the closest data-theme above an element", () => {
    const page = document.createElement("div");
    page.setAttribute("data-theme", "paper");
    const inner = document.createElement("section");
    page.appendChild(inner);
    expect(pageTheme(inner)).toBe("paper");
    expect(pageTheme(document.createElement("div"))).toBeNull();
  });

  it("defines no colour of its own: every style reads the shared variables", () => {
    expect(TOKENS_CSS).not.toMatch(/#[0-9a-f]{3,8}\b/i);
    for (const f of readdirSync(LIB).filter((n) => n.endsWith(".ts"))) {
      const src = readFileSync(join(LIB, f), "utf8");
      expect(src, f).not.toContain("--oc-");
    }
  });

  it("puts code on --well (diffs are orr-diff, whose .o-diff ground is --well), never a ground derived from black", () => {
    const item = readFileSync(join(LIB, "transcript-item.component.ts"), "utf8");
    expect(item).toContain("<orr-diff");
    expect(item).not.toMatch(/black \d+%/);
    const shared = readFileSync(join(LIB, "../../../../../ui/styles/components.css"), "utf8");
    expect(shared).toMatch(/\.o-diff \{[^}]*background: var\(--well\)/);
  });
});

@Component({
  imports: [OrrerySessionRailComponent],
  template: `<orrery-session-rail [theme]="theme()" [state]="null" />`,
})
class Host {
  readonly theme = signal<ChatTheme>("inherit");
}

afterEach(() => TestBed.resetTestingModule());

describe("rail host theme", () => {
  it("carries data-theme only when pinned", () => {
    const f = TestBed.createComponent(Host);
    f.detectChanges();
    const rail = (f.nativeElement as HTMLElement).querySelector("orrery-session-rail")!;
    expect(rail.hasAttribute("data-theme")).toBe(false);
    f.componentInstance.theme.set("paper");
    f.detectChanges();
    expect(rail.getAttribute("data-theme")).toBe("paper");
  });
});
