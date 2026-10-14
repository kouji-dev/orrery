import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { OrrDotComponent, OrrIconComponent } from "@orrery/ui";

import { DeckService } from "../deck/deck.service";
import type { AgentStatus } from "../models";
import { DismissDirective } from "../shared/dismiss.directive";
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
 * Needs you (design App-04, T00 "Work the queue"): one ghost bell in the top
 * bar's right cluster, in both modes, with a red dot while anything waits; the
 * bell (or N) opens the list: every prompt across every agent, in the rail's
 * order. A row jumps to the conversation that needs you; a permission can be
 * answered right in the row. At zero the bell stays (title "Needs you · 0").
 */
@Component({
  selector: "app-needs-you-pill",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrDotComponent, KjButtonComponent, DismissDirective],
  template: `
    <button
      type="button"
      class="o-btn o-btn--ghost ny-bell"
      data-testid="needs-you-pill"
      data-dismiss-ignore
      aria-label="Work the queue"
      [attr.aria-expanded]="needs.panelOpen()"
      [title]="'Needs you · ' + needs.count() + ' pending · ' + key"
      (click)="needs.togglePanel()"
    >
      <orr-icon name="bell" [size]="15" />
      @if (needs.count()) { <span class="ny-badge" aria-hidden="true"></span><span class="sr-only">{{ needs.count() }} need you</span> }
    </button>

    @if (needs.panelOpen()) {
      <div class="ny-scrim" aria-hidden="true"></div>
      <div class="o-menu ny-panel" role="dialog" aria-label="Needs you" data-testid="needs-you-panel" (appDismiss)="needs.panelOpen.set(false)">
        <div class="ny-head">
          <orr-icon name="bell" size="sm" color="var(--ink-3)" />
          <span class="ny-title">Needs you</span>
          <span class="o-badge o-badge--neutral tnum">{{ needs.count() }}</span>
          <span class="ny-hint">answer in the conversation</span>
          <button type="button" class="o-btn o-btn--ghost o-btn--sm o-btn--icon" aria-label="Close" title="Close · Esc" (click)="needs.panelOpen.set(false)">
            <orr-icon name="x" size="sm" />
          </button>
        </div>
        <div class="o-list ny-list">
          @for (it of needs.items(); track it.key) {
            <div class="ny-row" data-testid="needs-you-row" [attr.data-source]="it.source">
              <button type="button" class="o-item ny-open" (click)="needs.panelOpen.set(false); needs.open(it)" [title]="'Open ' + it.agentName + ' in Agent mode'">
                <orr-dot [state]="statusOf(it)" [pulse]="statusOf(it) === 'running'" />
                <span class="o-item__text">
                  <span class="o-item__title">{{ it.agentName }} <span class="ny-verb">{{ verb[it.kind] }}</span></span>
                  <span class="o-item__sub">{{ it.title }}</span>
                </span>
                <span class="o-item__meta tnum">{{ age(it.at) }}</span>
                @if (it.kind !== 'permission') { <orr-icon name="chevron-right" size="sm" /> }
              </button>
              @if (it.kind === 'permission') {
                <span class="ny-acts">
                  <kj-button kjSize="xs" kjVariant="default" data-testid="needs-you-allow" (click)="needs.answer(it, 'allow')">Allow</kj-button>
                  <kj-button kjSize="xs" kjVariant="outline" data-testid="needs-you-deny" (click)="needs.answer(it, 'deny')">Deny</kj-button>
                </span>
              }
            </div>
          } @empty {
            <div class="o-empty o-empty--line" role="status"><span class="o-empty__body">Nothing needs you.</span></div>
          }
        </div>
      </div>
    }
  `,
  styles: [
    `
      :host { display: contents; }
      .ny-bell { position: relative; width: round(calc(27px * var(--density)), 1px); height: round(calc(27px * var(--density)), 1px); padding: 0; flex: none; }
      .ny-badge { position: absolute; top: 3px; right: 3px; width: round(calc(7px * var(--density)), 1px); height: round(calc(7px * var(--density)), 1px); border-radius: 50%; background: var(--sem-del); border: 2px solid var(--panel); box-sizing: content-box; }
      .ny-scrim { position: fixed; inset: 0; z-index: 80; background: var(--scrim); }
      .ny-panel { position: fixed; top: 84px; left: 50%; transform: translateX(-50%); width: min(560px, calc(100vw - 32px)); max-height: min(630px, calc(100vh - 120px)); z-index: 81; display: flex; flex-direction: column; overflow: hidden; padding: 0; }
      .ny-head { display: flex; align-items: center; gap: round(calc(9px * var(--density)), 1px); padding: round(calc(10px * var(--density)), 1px) round(calc(14px * var(--density)), 1px); border-bottom: 1px solid var(--hair); flex: none; }
      .ny-title { color: var(--ink-3); font-size: var(--fs-badge); letter-spacing: 0.12em; text-transform: uppercase; }
      .ny-hint { margin-left: auto; color: var(--ink-4); font-size: var(--fs-badge); }
      .ny-list { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; }
      .ny-row { display: flex; align-items: center; gap: var(--sp-3); }
      .ny-open { flex: 1; min-width: 0; min-height: round(calc(48px * var(--density)), 1px); }
      .ny-verb { color: var(--ink-3); }
      .ny-acts { display: flex; gap: var(--sp-2); flex: none; padding-right: var(--sp-6); }
    `,
  ],
})
export class NeedsYouPillComponent {
  readonly needs = inject(NeedsYouService);
  private readonly deck = inject(DeckService);
  /** The shortcut that also opens the panel. */
  readonly key = "N";

  readonly verb = NEED_VERB;
  readonly age = age;
  private readonly status = computed(() => new Map(this.deck.cards().map((c) => [c.id, c.status])));

  statusOf(it: NeedItem): AgentStatus {
    return this.status().get(it.cardId) ?? "blocked";
  }
}
