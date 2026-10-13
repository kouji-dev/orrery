import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { KjPopoverContent, KjPopoverTrigger } from "@kouji-ui/core";

import { DeckService } from "../deck/deck.service";
import type { AgentStatus } from "../models";
import { IconComponent } from "../shared/icon.component";
import { StatusDotComponent } from "../shared/status-dot.component";
import { NEED_VERB, type NeedItem, NeedsYouService } from "./needs-you.service";

/** "now", "4m", "2h". */
export function age(ts: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - ts) / 1000));
  if (s < 60) return "now";
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${h}h` : `${Math.floor(h / 24)}d`;
}

/**
 * The Needs you pill and its list (design App-04). The pill says how many
 * prompts wait across every agent; the list names each one, oldest problem
 * first in the deck's order. A row jumps to the conversation that needs you
 * (the deck, that card selected); a permission can be answered right in the
 * row. Nothing renders at zero.
 */
@Component({
  selector: "app-needs-you-pill",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [IconComponent, StatusDotComponent, KjButtonComponent, KjPopoverTrigger, KjPopoverContent],
  template: `
    @if (needs.count()) {
      <kj-button
        kjVariant="outline"
        class="ny-pill"
        kjPopoverTrigger
        #ny="kjPopoverTrigger"
        data-testid="needs-you-pill"
        [kjAriaLabel]="needs.count() + ' need you'"
        title="Needs you · answer in the conversation"
      >
        <span class="ny-dot" aria-hidden="true"></span>
        <span class="tnum">{{ needs.count() }}</span>&nbsp;need you
      </kj-button>

      <kj-popover-content [kjFor]="ny" kjSide="bottom" [kjAlign]="align()" style="--kj-popover-padding-x:0;--kj-popover-padding-y:0">
        <div class="ny-panel" role="dialog" aria-label="Needs you" data-testid="needs-you-panel">
          <div class="ny-head">
            <app-icon name="bell" size="sm" color="var(--ui-ink)" />
            <span class="up">Needs you</span>
            <span class="chip chip-sm">{{ needs.count() }}</span>
            <span class="ny-hint">answer in the conversation</span>
            <kj-button kjSize="icon" kjVariant="ghost" kjAriaLabel="Close" title="Close · Esc" (click)="ny.controller.close()">
              <app-icon name="x" size="sm" />
            </kj-button>
          </div>
          <div class="ny-list scroll-y">
            @for (it of needs.items(); track it.key) {
              <div class="ny-row" data-testid="needs-you-row" [attr.data-source]="it.source">
                <button type="button" class="ny-open" (click)="ny.controller.close(); needs.open(it)" [title]="'Open ' + it.agentName + ' in the deck'">
                  <app-status-dot [status]="statusOf(it)" />
                  <span class="ny-text">
                    <span class="ny-who"><b>{{ it.agentName }}</b><span class="ny-verb"> {{ verb[it.kind] }}</span></span>
                    <span class="ny-what">{{ it.title }}</span>
                  </span>
                  <span class="ny-age tnum">{{ age(it.at) }}</span>
                </button>
                @if (it.kind === 'permission') {
                  <span class="ny-acts">
                    <kj-button kjSize="sm" kjVariant="default" data-testid="needs-you-allow" (click)="needs.answer(it, 'allow')">Allow</kj-button>
                    <kj-button kjSize="sm" kjVariant="outline" data-testid="needs-you-deny" (click)="needs.answer(it, 'deny')">Deny</kj-button>
                  </span>
                }
              </div>
            } @empty {
              <div class="pane-empty pad">Nothing needs you.</div>
            }
          </div>
        </div>
      </kj-popover-content>
    }
  `,
  styles: [
    `
      :host { display: contents; }
      .ny-pill { display: flex; flex: none; white-space: nowrap; --kj-button-radius: 999px; --kj-button-gap: var(--sp-3); }
      .ny-dot { width: var(--sp-3); height: var(--sp-3); border-radius: 50%; background: var(--st-blocked); animation: pulse 1.1s ease-in-out infinite; }
      .ny-panel { width: min(round(calc(560px * var(--density)), 1px), 92vw); max-height: 64vh; display: flex; flex-direction: column; background: var(--elev); border-radius: var(--r-lg); overflow: hidden; }
      .ny-head { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-4) var(--sp-6); border-bottom: 1px solid var(--hair); flex: none; color: var(--ink-3); }
      .ny-hint { margin-left: auto; color: var(--ink-4); font-size: var(--fs-badge); }
      .ny-list { flex: 1; min-height: 0; }
      .ny-row { display: flex; align-items: center; gap: var(--sp-3); border-bottom: 1px solid var(--hair); padding-right: var(--sp-6); }
      .ny-open { all: unset; box-sizing: border-box; flex: 1; min-width: 0; display: flex; align-items: center; gap: var(--sp-5); padding: var(--sp-4) var(--sp-6); cursor: pointer; }
      .ny-open { transition: background-color 120ms ease; }
      .ny-open:hover, .ny-open:focus-visible { background: var(--elev-hover); }
      .ny-open:focus-visible { outline: 2px solid var(--ui-focus); outline-offset: -2px; }
      .ny-text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
      .ny-who { color: var(--ink); font-size: var(--fs-meta); }
      .ny-who b { font-weight: var(--fw-medium); }
      .ny-verb { color: var(--ink-3); }
      .ny-what { color: var(--ink-4); font-size: var(--fs-badge); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .ny-age { color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-badge); flex: none; }
      .ny-acts { display: flex; gap: var(--sp-2); flex: none; }
    `,
  ],
})
export class NeedsYouPillComponent {
  readonly needs = inject(NeedsYouService);
  private readonly deck = inject(DeckService);
  /** Where the list hangs from the pill: `start` in the deck's crumb (left), `end` beside the face switch (right). */
  readonly align = input<"start" | "end">("end");

  readonly verb = NEED_VERB;
  readonly age = age;
  private readonly status = computed(() => new Map(this.deck.cards().map((c) => [c.id, c.status])));

  statusOf(it: NeedItem): AgentStatus {
    return this.status().get(it.cardId) ?? "blocked";
  }
}
