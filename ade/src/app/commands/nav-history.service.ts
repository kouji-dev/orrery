import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";

import { DeckService } from "../deck/deck.service";
import { UiStore } from "../ui/ui.store";

/** Where the person was: the mode, and the workspace tab (IDE mode) or the selected card (Agent mode). */
export interface NavPlace {
  face: "deck" | "ide";
  tab: string;
  card: string | null;
}

const LIMIT = 50;

export function samePlace(a: NavPlace, b: NavPlace): boolean {
  return a.face === b.face && (a.face === "ide" ? a.tab === b.tab : a.card === b.card);
}

/**
 * Back / Forward (T00 top bar, Ctrl+[ / Ctrl+]): a browser-style history of
 * places. Every change of mode, tab or selected agent pushes one; going back
 * and forward moves the index first, so the replayed place is not pushed again.
 */
@Injectable({ providedIn: "root" })
export class NavHistoryService {
  private readonly ui = inject(UiStore);
  private readonly deck = inject(DeckService);

  private readonly stack = signal<NavPlace[]>([]);
  private readonly index = signal(-1);

  readonly canBack = computed(() => this.index() > 0);
  readonly canForward = computed(() => this.index() < this.stack().length - 1);

  constructor() {
    effect(() => {
      const here: NavPlace = { face: this.deck.face(), tab: this.ui.activeTab(), card: this.deck.selected() };
      untracked(() => this.record(here));
    });
  }

  /** Pushes `here` unless it is where the history already stands. */
  record(here: NavPlace): void {
    const s = this.stack();
    const i = this.index();
    if (i >= 0 && samePlace(s[i]!, here)) return;
    const next = [...s.slice(0, i + 1), here].slice(-LIMIT);
    this.stack.set(next);
    this.index.set(next.length - 1);
  }

  back(): void {
    this.go(-1);
  }

  forward(): void {
    this.go(1);
  }

  private go(step: 1 | -1): void {
    const j = this.index() + step;
    const place = this.stack()[j];
    if (!place) return;
    // the index moves first: when the effect then sees this place, record() finds it already current
    this.index.set(j);
    this.deck.setFace(place.face);
    if (place.face === "ide") this.ui.selectTab(place.tab);
    else if (place.card) this.deck.select(place.card);
  }
}
