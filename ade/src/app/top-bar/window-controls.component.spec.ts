import { provideZonelessChangeDetection } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const invoke = vi.fn(() => Promise.resolve());
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => (invoke as (...x: unknown[]) => unknown)(...a) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    isMaximized: () => Promise.resolve(false),
    onResized: () => Promise.resolve(() => undefined),
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    close: vi.fn(),
  }),
}));

import { WindowControlsComponent } from "./window-controls.component";

beforeAll(() => {
  try {
    TestBed.initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by another spec in this worker
  }
});

afterEach(() => {
  TestBed.resetTestingModule();
  invoke.mockClear();
  delete (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"];
});

function mount() {
  TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection()] });
  const fixture = TestBed.createComponent(WindowControlsComponent);
  fixture.detectChanges();
  return fixture;
}

describe("WindowControls — Hide to tray", () => {
  it("is the FIRST cell, before Minimize / Maximize / Close", () => {
    const labels = Array.from(mount().nativeElement.querySelectorAll("button")).map((b) =>
      (b as HTMLElement).getAttribute("aria-label"),
    );
    expect(labels).toEqual(["Hide to tray", "Minimize", "Maximize", "Close"]);
  });

  it("calls the hide_to_tray command inside Tauri", () => {
    (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"] = {};
    const fixture = mount();
    (fixture.nativeElement.querySelector('[aria-label="Hide to tray"]') as HTMLElement).click();
    expect(invoke).toHaveBeenCalledWith("hide_to_tray");
  });

  it("does nothing outside Tauri (plain browser)", () => {
    const fixture = mount();
    (fixture.nativeElement.querySelector('[aria-label="Hide to tray"]') as HTMLElement).click();
    expect(invoke).not.toHaveBeenCalled();
  });
});
