import { provideZonelessChangeDetection } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { KjDialogRef } from "@kouji-ui/components";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { stubOrrUi } from "./orr-ui.testing";
import { UnsavedGuardDialogComponent, UnsavedGuardRequest } from "./unsaved-guard-dialog.component";

beforeAll(() => {
  try {
    TestBed.initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by another spec in this worker
  }
});

afterEach(() => TestBed.resetTestingModule());

function setup(paths = ["src/a.ts"], over: Partial<UnsavedGuardRequest> = {}) {
  const close = vi.fn();
  TestBed.configureTestingModule({
    providers: [provideZonelessChangeDetection(), { provide: KjDialogRef, useValue: { close } }],
  });
  stubOrrUi(UnsavedGuardDialogComponent);
  const fixture = TestBed.createComponent(UnsavedGuardDialogComponent);
  fixture.componentInstance.bind({
    paths,
    note: "Save before closing this tab?",
    discardLabel: "Discard",
    saveLabel: "Save",
    onSave: vi.fn(),
    onDiscard: vi.fn(),
    onCancel: vi.fn(),
    ...over,
  });
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { el, close };
}

const buttons = (el: HTMLElement) => Array.from(el.querySelectorAll("kj-button")) as HTMLElement[];

describe("UnsavedGuardDialog", () => {
  it("is an orr-dialog sm: Unsaved changes, the files, the question, Discard · Cancel · Save", () => {
    const { el } = setup(["src/a.ts", "src/b.ts"]);
    expect(el.querySelector(".o-dialog--sm")).toBeTruthy();
    expect(el.querySelector(".o-dialog__title")?.textContent).toContain("Unsaved changes");
    expect(Array.from(el.querySelectorAll(".ug-path")).map((p) => p.textContent?.trim())).toEqual(["src/a.ts", "src/b.ts"]);
    expect(el.querySelector(".o-dialog__body")?.textContent).toContain("Save before closing this tab?");
    expect(buttons(el).map((b) => b.textContent?.trim())).toEqual(["Discard", "Cancel", "Save"]);
  });

  it("lists six files and counts the rest", () => {
    const paths = Array.from({ length: 9 }, (_, i) => `f${i}.ts`);
    const { el } = setup(paths);
    const rows = Array.from(el.querySelectorAll(".ug-path")).map((p) => p.textContent?.trim());
    expect(rows).toHaveLength(7);
    expect(rows[6]).toBe("…and 3 more");
  });

  it("each button closes the dialog with its choice", () => {
    const { el, close } = setup();
    const [discard, cancel, save] = buttons(el);
    discard.click();
    cancel.click();
    save.click();
    expect(close.mock.calls.map((c) => c[0])).toEqual(["discard", "cancel", "save"]);
  });
});
