/** orr-select shows the selected option's label (a name), never its value (an id). */
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";
import { OrrSelectComponent } from "../src/public-api";

afterEach(() => TestBed.resetTestingModule());

const mount = (options: unknown[], value: string, searchable: boolean) => {
  const fx = TestBed.createComponent(OrrSelectComponent);
  fx.componentRef.setInput("options", options);
  fx.componentRef.setInput("value", value);
  fx.componentRef.setInput("searchable", searchable);
  fx.detectChanges();
  return (fx.nativeElement as HTMLElement).querySelector(".kj-select-trigger-label")?.textContent?.trim();
};

describe("orr-select trigger label", () => {
  const opts = [{ value: "id-1", label: "Alpha" }, { value: "id-2", label: "Beta" }];
  it("plain", () => expect(mount(opts, "id-2", false)).toBe("Beta"));
  it("searchable", () => expect(mount(opts, "id-2", true)).toBe("Beta"));
  it("in a group", () => expect(mount([{ label: "G", options: opts }], "id-2", false)).toBe("Beta"));
  it("in a group, searchable", () => expect(mount([{ label: "G", options: opts }], "id-2", true)).toBe("Beta"));

  it("a value no option has: displayWith names it, never the raw id", () => {
    const fx = TestBed.createComponent(OrrSelectComponent);
    fx.componentRef.setInput("options", opts);
    fx.componentRef.setInput("value", "id-9");
    fx.componentRef.setInput("displayWith", (v: unknown) => (v === "id-9" ? "Archived agent" : String(v)));
    fx.detectChanges();
    expect((fx.nativeElement as HTMLElement).querySelector(".kj-select-trigger-label")?.textContent?.trim()).toBe("Archived agent");
  });

  it("options that arrive after the value (async load) still give the label", async () => {
    const fx = TestBed.createComponent(OrrSelectComponent);
    fx.componentRef.setInput("value", "id-2");
    fx.componentRef.setInput("searchable", true);
    fx.detectChanges();
    fx.componentRef.setInput("options", [{ label: "G", options: opts }]);
    fx.detectChanges();
    await fx.whenStable();
    fx.detectChanges();
    expect((fx.nativeElement as HTMLElement).querySelector(".kj-select-trigger-label")?.textContent?.trim()).toBe("Beta");
  });

  it("the open list shows labels, not values", async () => {
    const fx = TestBed.createComponent(OrrSelectComponent);
    fx.componentRef.setInput("options", [{ label: "G", options: opts }]);
    fx.componentRef.setInput("value", "id-2");
    fx.componentRef.setInput("searchable", true);
    fx.detectChanges();
    (fx.nativeElement as HTMLElement).querySelector<HTMLElement>("button, [role=combobox]")!.click();
    fx.detectChanges();
    await fx.whenStable();
    const rows = [...document.querySelectorAll("[role=option]")].map((o) => o.textContent?.trim());
    expect(rows).toEqual(["Alpha", "Beta"]);
  });
});
