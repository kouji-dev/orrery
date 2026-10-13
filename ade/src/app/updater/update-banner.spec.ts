/**
 * ADE-12: the installer banner walks preparing → installing → restarting, and
 * the app back on a new build digests every release skipped.
 */

import { Component, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { SettingsStore } from "../settings/settings.store";
import { IconComponent } from "../shared/icon.component";
import { ChangelogService } from "./changelog.service";
import { UpdateBannerComponent } from "./update-banner.component";
import { digestFrom } from "./update-digest.service";

@Component({ selector: "app-icon", template: "", inputs: ["name", "size", "px", "color"] })
class IconStub {}

describe("UpdateBannerComponent", () => {
  afterEach(() => TestBed.resetTestingModule());

  function mount() {
    const store = {
      installing: signal(false),
      installPhase: signal<string | null>(null),
      installProgress: signal(0),
      updateForCard: signal({ version: "0.9.4" }),
    };
    TestBed.configureTestingModule({ imports: [UpdateBannerComponent], providers: [provideZonelessChangeDetection(), { provide: SettingsStore, useValue: store }] });
    TestBed.overrideComponent(UpdateBannerComponent, { remove: { imports: [IconComponent] }, add: { imports: [IconStub] } });
    const f = TestBed.createComponent(UpdateBannerComponent);
    f.detectChanges();
    return { f, store, el: f.nativeElement as HTMLElement };
  }

  it("shows nothing until the install starts, then walks the three steps", () => {
    const { f, store, el } = mount();
    expect(el.querySelector("[data-testid=update-banner]")).toBeNull();
    store.installing.set(true);
    store.installPhase.set("downloading");
    store.installProgress.set(0.5);
    f.detectChanges();
    const on = () => el.querySelector("li.on")?.textContent?.trim();
    expect(el.textContent).toContain("Updating to v0.9.4");
    expect(on()).toContain("Preparing");
    expect(on()).toContain("50%");
    store.installPhase.set("installing");
    f.detectChanges();
    expect(on()).toContain("Installing");
    expect(el.querySelectorAll("li.past").length).toBe(1);
    store.installPhase.set("restarting");
    f.detectChanges();
    expect(on()).toContain("Restarting");
  });
});

describe("the digest after an update", () => {
  it("digests from the version last run, only when the new one is newer", () => {
    expect(digestFrom("0.9.2", "0.9.4")).toBe("0.9.2");
    expect(digestFrom("0.9.4", "0.9.4")).toBeNull();
    expect(digestFrom("1.0.0", "0.9.4")).toBeNull();
    expect(digestFrom(null, "0.9.4")).toBeNull();
  });

  it("lists every release skipped, newest first", () => {
    const c = new ChangelogService();
    c.releases.set([
      { tag: "v0.9.4", date: "", summary: "", commits: [] },
      { tag: "v0.9.3", date: "", summary: "", commits: [] },
      { tag: "v0.9.2", date: "", summary: "", commits: [] },
      { tag: "v0.9.0", date: "", summary: "", commits: [] },
    ] as never);
    expect(c.between("0.9.2", "0.9.4").map((r) => r.tag)).toEqual(["v0.9.4", "v0.9.3"]);
  });
});
