/**
 * Orrery Harness install / update in Agent mode (plan 09 F): the install offer,
 * its progress / cancel / error states, and the version banner, against a fake
 * backend: no download, no binary, no Tauri.
 */

import { Component, input, provideZonelessChangeDetection } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { OrrEmptyActionDirective, OrrEmptyComponent, OrrIconComponent } from "@orrery/ui";
import { KjProgressBarComponent } from "@kouji-ui/components";
import { afterEach, describe, expect, it } from "vitest";

import { OrrEmptyStub } from "../modals/orr-ui.testing";
import { HarnessInstallComponent } from "./harness-install.component";
import {
  HARNESS_INSTALL_BACKEND,
  HarnessInstallService,
  type HarnessInstallBackend,
  type HarnessVersionCheck,
  type InstallEvent,
} from "./harness-install.service";
import { HarnessMissingService } from "./harness-missing";
import { HarnessVersionBannerComponent } from "./harness-version-banner.component";

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string | number>("");
}

@Component({ selector: "kj-progress-bar", template: `<i class="bar" [attr.data-value]="kjValue()"></i>` })
class BarStub {
  readonly kjValue = input<number | null>(null);
  readonly kjAriaLabel = input<string>("");
}

const check = (verdict: HarnessVersionCheck["verdict"], version: string | null = null): HarnessVersionCheck => ({
  installed: verdict !== "missing",
  version,
  supported: ">=0.2.0, <0.4.0",
  min: "0.2.0",
  verdict,
});

/** A backend whose install the test steps through by hand. */
class FakeBackend implements HarnessInstallBackend {
  next: HarnessVersionCheck = check("missing");
  /** What `versionCheck` answers after a successful install. */
  afterInstall: HarnessVersionCheck = check("ok", "0.3.0");
  installed = 0;
  cancels = 0;
  private release!: (r: "ok" | Error | string) => void;
  private emit!: (e: InstallEvent) => void;

  async versionCheck(): Promise<HarnessVersionCheck> {
    return this.next;
  }
  install(_v: string | null, onEvent: (e: InstallEvent) => void): Promise<{ version: string; path: string }> {
    this.installed += 1;
    this.emit = onEvent;
    return new Promise((resolve, reject) => {
      this.release = (r) => {
        if (r === "ok") {
          this.next = this.afterInstall;
          resolve({ version: "0.3.0", path: "~/.orrery/bin/orrery" });
        } else reject(r);
      };
    });
  }
  async cancel(): Promise<void> {
    this.cancels += 1;
    this.release("cancelled");
  }
  send(e: InstallEvent): void {
    this.emit(e);
  }
  finish(r: "ok" | string): void {
    this.release(r);
  }
}

async function settle(): Promise<void> {
  for (let i = 0; i < 6; i += 1) await new Promise((r) => setTimeout(r, 0));
}

function setup() {
  const backend = new FakeBackend();
  TestBed.configureTestingModule({
    providers: [provideZonelessChangeDetection(), { provide: HARNESS_INSTALL_BACKEND, useValue: backend }],
  });
  for (const c of [HarnessInstallComponent, HarnessVersionBannerComponent]) {
    TestBed.overrideComponent(c, {
      remove: { imports: [OrrEmptyComponent, OrrEmptyActionDirective, OrrIconComponent, KjProgressBarComponent] },
      add: { imports: [OrrEmptyStub, IconStub, BarStub] },
    });
  }
  return { backend, svc: TestBed.inject(HarnessInstallService), missing: TestBed.inject(HarnessMissingService) };
}

async function mount<T>(type: new () => T) {
  const f = TestBed.createComponent(type);
  f.detectChanges();
  await settle();
  f.detectChanges();
  const el = f.nativeElement as HTMLElement;
  return { f, el, q: (id: string) => el.querySelector<HTMLElement>(`[data-testid="${id}"]`), render: async () => { await settle(); f.detectChanges(); } };
}

describe("install offer", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("offers Install; progress, then success clears the missing flag", async () => {
    const { backend, svc, missing } = setup();
    missing.harnessMissing("harness_missing: no harness `orrery` found");
    const { el, q, render } = await mount(HarnessInstallComponent);
    expect(el.textContent).toContain("Agent mode runs on Orrery Harness");
    expect(q("harness-install-go")?.textContent).toContain("Install Orrery Harness");
    expect(q("harness-install-progress")).toBeNull();

    q("harness-install-go")!.click();
    await render();
    expect(svc.busy()).toBe(true);
    expect(q("harness-install-go")).toBeNull();
    expect(q("harness-install-cancel")).not.toBeNull();

    backend.send({ t: "phase", phase: "downloading" });
    backend.send({ t: "progress", done: 25, total: 100 });
    await render();
    expect(q("harness-install-progress")?.textContent).toContain("Downloading");
    expect(q("harness-install-progress")?.textContent).toContain("25%");
    expect(el.querySelector(".bar")?.getAttribute("data-value")).toBe("25");

    backend.finish("ok");
    await render();
    expect(svc.busy()).toBe(false);
    expect(missing.missing()).toBeNull(); // re-checked: found
    expect(svc.check()?.verdict).toBe("ok");
    expect(svc.error()).toBeNull();
  });

  it("Cancel stops the install and says nothing was changed", async () => {
    const { backend, svc } = setup();
    const { q, render } = await mount(HarnessInstallComponent);
    q("harness-install-go")!.click();
    await render();
    q("harness-install-cancel")!.click();
    await render();
    expect(backend.cancels).toBe(1);
    expect(svc.busy()).toBe(false);
    expect(q("harness-install-cancelled")).not.toBeNull();
    expect(q("harness-install-error")).toBeNull();
    expect(q("harness-install-go")?.textContent).toContain("Install Orrery Harness");
  });

  it("an error says what to do and offers Try again", async () => {
    const { backend } = setup();
    const { q, render } = await mount(HarnessInstallComponent);
    q("harness-install-go")!.click();
    await render();
    backend.finish("Could not read the release list (offline). Check your connection, or install with: irm https://orrery.kouji.dev/install.ps1 | iex");
    await render();
    expect(q("harness-install-error")?.textContent).toContain("Check your connection, or install with: irm");
    expect(q("harness-install-go")?.textContent).toContain("Try again");
    q("harness-install-go")!.click();
    await render();
    expect(backend.installed).toBe(2);
    expect(q("harness-install-error")).toBeNull();
  });

  it("a checksum refusal is shown as is", async () => {
    const { backend } = setup();
    const { q, render } = await mount(HarnessInstallComponent);
    q("harness-install-go")!.click();
    await render();
    backend.finish("The download of orrery.zip does not match its checksum. Nothing was installed.");
    await render();
    expect(q("harness-install-error")?.textContent).toContain("Nothing was installed");
  });
});

describe("version banner", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("raises the install offer when the check says missing", async () => {
    const { missing } = setup();
    await mount(HarnessVersionBannerComponent);
    expect(missing.missing()).not.toBeNull();
  });

  it("ok shows nothing", async () => {
    const { backend } = setup();
    backend.next = check("ok", "0.3.0");
    const { q } = await mount(HarnessVersionBannerComponent);
    expect(q("harness-version-banner")).toBeNull();
  });

  it("update: non-blocking banner with the versions; Update installs and the banner goes", async () => {
    const { backend, svc } = setup();
    backend.next = check("update", "0.1.0");
    const { q, render } = await mount(HarnessVersionBannerComponent);
    expect(q("harness-version-banner")?.textContent).toContain("Update Orrery Harness (0.1.0 → 0.2.0)");
    q("harness-update")!.click();
    await render();
    expect(svc.busy()).toBe(true);
    backend.finish("ok");
    await render();
    expect(q("harness-version-banner")).toBeNull();
  });

  it("ade_too_old: says to update Orrery, no Update button; dismissable", async () => {
    const { backend } = setup();
    backend.next = check("ade_too_old", "0.9.0");
    const { q, render } = await mount(HarnessVersionBannerComponent);
    expect(q("harness-version-banner")?.textContent).toContain("This ADE is too old for Orrery Harness 0.9.0; update Orrery");
    expect(q("harness-update")).toBeNull();
    q("harness-banner-dismiss")!.click();
    await render();
    expect(q("harness-version-banner")).toBeNull();
  });
});
