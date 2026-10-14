import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DeckService } from "../deck/deck.service";
import { UiStore } from "../ui/ui.store";
import { NavHistoryService, samePlace } from "./nav-history.service";

function setup() {
  const face = signal<"deck" | "ide">("ide");
  const tab = signal("orchestrator");
  const card = signal<string | null>(null);
  const ui = { activeTab: tab, selectTab: vi.fn((id: string) => tab.set(id)) };
  const deck = { face, selected: card, setFace: vi.fn((f: "deck" | "ide") => face.set(f)), select: vi.fn((id: string) => card.set(id)) };
  TestBed.configureTestingModule({
    providers: [provideZonelessChangeDetection(), { provide: UiStore, useValue: ui }, { provide: DeckService, useValue: deck }],
  });
  return { h: TestBed.inject(NavHistoryService), ui, deck };
}

describe("NavHistoryService (T00 Back / Forward)", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("a place is the mode plus the tab (IDE) or the card (Agent)", () => {
    expect(samePlace({ face: "ide", tab: "a", card: "x" }, { face: "ide", tab: "a", card: "y" })).toBe(true);
    expect(samePlace({ face: "deck", tab: "a", card: "x" }, { face: "deck", tab: "b", card: "x" })).toBe(true);
    expect(samePlace({ face: "deck", tab: "a", card: "x" }, { face: "ide", tab: "a", card: "x" })).toBe(false);
  });

  it("goes back and forward through recorded places, and a new place drops the forward branch", () => {
    const { h, ui, deck } = setup();
    h.record({ face: "ide", tab: "orchestrator", card: null });
    h.record({ face: "ide", tab: "t1", card: null });
    h.record({ face: "deck", tab: "t1", card: "c1" });
    expect(h.canBack()).toBe(true);
    expect(h.canForward()).toBe(false);

    h.back();
    expect(deck.setFace).toHaveBeenLastCalledWith("ide");
    expect(ui.selectTab).toHaveBeenLastCalledWith("t1");
    expect(h.canForward()).toBe(true);

    h.forward();
    expect(deck.setFace).toHaveBeenLastCalledWith("deck");
    expect(deck.select).toHaveBeenLastCalledWith("c1");

    h.back();
    h.back();
    expect(h.canBack()).toBe(false);
    h.record({ face: "ide", tab: "t2", card: null });
    expect(h.canForward()).toBe(false);
  });

  it("recording the place it stands on is a no-op", () => {
    const { h } = setup();
    h.record({ face: "ide", tab: "a", card: null });
    h.record({ face: "ide", tab: "a", card: null });
    expect(h.canBack()).toBe(false);
  });
});
