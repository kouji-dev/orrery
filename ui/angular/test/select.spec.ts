/** orr-select: groups (foldable when asked) and the search field on long lists. */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { OrrSelectComponent, SELECT_SEARCH_FROM, type SelectGroup, type SelectOption, selectRuns } from "../src/public-api";

afterEach(() => TestBed.resetTestingModule());

@Component({
  standalone: true,
  imports: [OrrSelectComponent],
  template: `<orr-select [(value)]="value" [options]="options()" [searchable]="searchable()" />`,
})
class Host {
  readonly value = signal("");
  readonly options = signal<(string | SelectOption | SelectGroup)[]>([]);
  readonly searchable = signal<boolean | "auto">("auto");
}

const mount = (options: (string | SelectOption | SelectGroup)[], searchable: boolean | "auto" = "auto") => {
  const fx = TestBed.createComponent(Host);
  fx.componentInstance.options.set(options);
  fx.componentInstance.searchable.set(searchable);
  fx.detectChanges();
  return fx.debugElement.children[0]!.componentInstance as OrrSelectComponent & { search: () => boolean };
};

describe("selectRuns", () => {
  it("carries a group's fold flags; collapsed needs collapsible", () => {
    const runs = selectRuns([
      { label: "Local", options: ["main"], collapsible: true },
      { label: "Remote", options: ["origin/main"], collapsed: true },
    ]);
    expect(runs.map((r) => [r.label, r.collapsible, r.collapsed])).toEqual([
      ["Local", true, false],
      ["Remote", false, false],
    ]);
  });
});

describe("orr-select search", () => {
  const many = Array.from({ length: SELECT_SEARCH_FROM }, (_, i) => `p${i}`);

  it("auto: a short list has no search field, a long one does (groups count their options)", () => {
    expect(mount(many.slice(1)).search()).toBe(false);
    expect(mount(many).search()).toBe(true);
    expect(mount([{ label: "Local", options: many.slice(0, 4) }, { label: "Remote", options: many.slice(4) }]).search()).toBe(true);
  });

  it("the no-match text is the host's, shown when the search finds nothing", async () => {
    const fx = TestBed.createComponent(OrrSelectComponent);
    fx.componentRef.setInput("options", ["alpha", "beta"]);
    fx.componentRef.setInput("searchable", true);
    fx.componentRef.setInput("searchEmpty", "No matching projects");
    fx.detectChanges();
    (fx.nativeElement as HTMLElement).querySelector<HTMLElement>("[role=combobox], button")!.click();
    fx.detectChanges();
    await fx.whenStable();
    const field = document.querySelector<HTMLInputElement>(".kj-select-search input, input.kj-select-search");
    expect(field).not.toBeNull();
    field!.value = "zzz";
    field!.dispatchEvent(new Event("input"));
    fx.detectChanges();
    await fx.whenStable();
    expect(document.body.textContent).toContain("No matching projects");
  });

  it("true / false force it either way", () => {
    expect(mount(["a"], true).search()).toBe(true);
    expect(mount(many, false).search()).toBe(false);
  });
});
