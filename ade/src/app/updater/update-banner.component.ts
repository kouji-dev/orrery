import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { KjProgressBarComponent, KjSpinnerComponent } from "@kouji-ui/components";

import { SettingsStore } from "../settings/settings.store";
import { IconComponent } from "../shared/icon.component";

const STEPS = [
  { id: "downloading", label: "Preparing" },
  { id: "installing", label: "Installing" },
  { id: "restarting", label: "Restarting" },
] as const;

/**
 * The installer banner (design ADE-12): accepting the update toast swaps it
 * for this full-width strip under the top bar, which walks preparing →
 * installing → restarting. It never blocks: the workspace stays usable until
 * the app restarts on the new build, which then opens the digest of every
 * release skipped (`UpdateDigestService`).
 */
@Component({
  selector: "app-update-banner",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [IconComponent, KjProgressBarComponent, KjSpinnerComponent],
  template: `
    @if (store.installing()) {
      <div class="ub" role="status" aria-live="polite" data-testid="update-banner">
        <app-icon name="rocket" size="sm" color="var(--ui-ink)" />
        <b>Updating to v{{ store.updateForCard()?.version ?? '…' }}</b>
        <ol class="ub-steps">
          @for (s of steps; track s.id; let i = $index) {
            <li [class.on]="i === at()" [class.past]="i < at()">
              @if (i === at()) { <kj-spinner kjSize="xs" /> } @else if (i < at()) { <app-icon name="check" size="sm" /> }
              {{ s.label }}@if (s.id === 'downloading' && i === at()) { <span class="tnum"> · {{ pct() }}%</span> }
            </li>
          }
        </ol>
        <kj-progress-bar class="ub-bar" [kjValue]="progress()" kjAriaLabel="Update progress" />
        <span class="ub-note">Keep working — Orrery restarts on its own and reopens your tabs.</span>
      </div>
    }
  `,
  styles: [
    `
      :host { display: contents; }
      .ub { position: fixed; left: 0; right: 0; top: var(--topbar-h); z-index: 83; display: flex; align-items: center; gap: var(--sp-6); padding: var(--sp-3) var(--sp-7); background: var(--panel); border-bottom: 1px solid var(--ui-line); box-shadow: var(--shadow); color: var(--ink-2); flex-wrap: wrap; animation: rise 320ms cubic-bezier(0.2, 0.7, 0.2, 1) both; }
      .ub b { color: var(--ink); font-weight: var(--fw-medium); }
      .ub-steps { display: flex; gap: var(--sp-6); margin: 0; padding: 0; list-style: none; }
      .ub-steps li { display: inline-flex; align-items: center; gap: var(--sp-2); color: var(--ink-4); }
      .ub-steps li.on { color: var(--ink); }
      .ub-steps li.past { color: var(--st-done); }
      .ub-bar { flex: 1 1 round(calc(120px * var(--density)), 1px); min-width: round(calc(80px * var(--density)), 1px); }
      .ub-note { color: var(--ink-4); font-size: var(--fs-meta); }
    `,
  ],
})
export class UpdateBannerComponent {
  readonly store = inject(SettingsStore);
  readonly steps = STEPS;

  readonly at = computed(() => Math.max(0, STEPS.findIndex((s) => s.id === (this.store.installPhase() ?? "downloading"))));
  readonly pct = computed(() => Math.round(this.store.installProgress() * 100));
  /** The whole walk as one bar: preparing fills the first two thirds. */
  readonly progress = computed(() => {
    const phase = this.store.installPhase();
    if (phase === "restarting") return 100;
    if (phase === "installing") return 80;
    return Math.round(this.store.installProgress() * 66);
  });
}
