import { OrrEmptyActionDirective, OrrEmptyComponent, OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { KjProgressBarComponent } from "@kouji-ui/components";

import { HarnessInstallService, PHASE_LABEL } from "./harness-install.service";

/**
 * Agent mode's first run with no Orrery Harness on the machine (decision 0011
 * §7): says what Agent mode runs on and offers the install, with progress,
 * Cancel and an error that says what to do. On success the service checks again
 * and the missing flag clears, so the panel behind this carries on.
 */
@Component({
  selector: "app-harness-install",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrEmptyComponent, OrrEmptyActionDirective, OrrIconComponent, KjProgressBarComponent],
  host: { "data-testid": "harness-install" },
  template: `
    <orr-empty icon="bot" heading="Agent mode runs on Orrery Harness">
      Orrery Harness is the engine behind every Agent mode session. It installs to <code>~/.orrery/bin</code> and is checked against its published checksum.
      @if (svc.busy()) {
        <span class="hi-prog" data-testid="harness-install-progress" aria-live="polite">
          <span class="hi-phase">{{ label() }}@if (svc.pct() !== null) { <span class="tnum"> {{ svc.pct() }}%</span> }</span>
          <kj-progress-bar [kjValue]="svc.pct() ?? 0" kjAriaLabel="Install progress" />
        </span>
      }
      @if (svc.error(); as e) {
        <span class="hi-err" role="alert" data-testid="harness-install-error">{{ e }}</span>
      }
      @if (svc.cancelled()) {
        <span class="hi-note" data-testid="harness-install-cancelled">Install cancelled. Nothing was changed.</span>
      }
      @if (!svc.busy()) {
        <button orrEmptyAction type="button" class="o-btn o-btn--default o-btn--sm" data-testid="harness-install-go" (click)="svc.install()">
          <orr-icon name="download" size="sm" />{{ svc.error() ? "Try again" : "Install Orrery Harness" }}
        </button>
      } @else {
        <button orrEmptyAction type="button" class="o-btn o-btn--outline o-btn--sm" data-testid="harness-install-cancel" (click)="svc.cancel()">Cancel</button>
      }
    </orr-empty>
  `,
  styles: [
    `
      :host { display: block; margin: auto; max-width: round(calc(440px * var(--density)), 1px); }
      .hi-prog { display: flex; flex-direction: column; gap: var(--sp-2); margin-top: var(--sp-4); }
      .hi-phase { color: var(--ink-3); font-size: var(--fs-meta); }
      .hi-err { display: block; margin-top: var(--sp-4); color: var(--sem-del); }
      .hi-note { display: block; margin-top: var(--sp-4); color: var(--ink-3); }
    `,
  ],
})
export class HarnessInstallComponent {
  readonly svc = inject(HarnessInstallService);
  protected label(): string {
    return PHASE_LABEL[this.svc.phase()];
  }
}
