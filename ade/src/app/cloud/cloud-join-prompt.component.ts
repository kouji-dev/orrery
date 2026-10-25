import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { KjButtonComponent, KjSpinnerComponent } from "@kouji-ui/components";

import { SettingsStore } from "../settings/settings.store";
import { CloudJoinService } from "./cloud-join.service";

/**
 * The one question after the Cloud sign-in (platform decision 0023 §1): use
 * this computer as a machine in Cloud. Asked once; the answer is the
 * `cloudUseThisComputer` setting, which Settings → Orrery Cloud changes later.
 * While the join runs it says so; a failure says why and offers Retry.
 */
@Component({
  selector: "app-cloud-join-prompt",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, KjButtonComponent, KjSpinnerComponent],
  host: { "[class.cj-float]": "floating()" },
  template: `
    @if (shown()) {
      <div class="o-banner o-banner--accent cj" role="group" aria-labelledby="cj-title" data-testid="cloud-join-prompt">
        <orr-icon name="cpu" />
        <div class="o-banner__body">
          <b id="cj-title">Use this computer as a machine in Cloud</b>
          <span class="cj-sub">Its sessions show in Cloud and on your other screens, and sessions started elsewhere can run here.</span>
        </div>
        <kj-button kjSize="sm" data-testid="cloud-join-yes" (click)="join.choose(true)">Use this computer</kj-button>
        <kj-button kjVariant="ghost" kjSize="sm" data-testid="cloud-join-no" (click)="join.choose(false)">Not now</kj-button>
      </div>
    } @else if (join.joining() && !floating()) {
      <p class="cj-line" aria-live="polite" data-testid="cloud-joining"><kj-spinner kjSize="sm" /> Joining this computer to Orrery Cloud and restarting its node…</p>
    } @else if (!floating() && join.error(); as e) {
      <div class="o-banner o-banner--error cj" role="alert" data-testid="cloud-join-error">
        <orr-icon name="cpu" />
        <span class="o-banner__body">This computer did not join Orrery Cloud: {{ e }}</span>
        <kj-button kjVariant="outline" kjSize="sm" (click)="join.join()">Retry</kj-button>
      </div>
    }
  `,
  styles: [
    `
      :host { display: contents; }
      /* the shell's copy: above the status bar, bottom right, until answered */
      :host(.cj-float) { display: block; position: fixed; right: var(--sp-8); bottom: calc(var(--statusbar-h, 28px) + var(--sp-5)); z-index: 82; max-width: min(round(calc(560px * var(--density)), 1px), calc(100vw - 2 * var(--sp-8))); }
      :host(.cj-float) .cj { background: var(--panel); box-shadow: var(--shadow); animation: rise 320ms cubic-bezier(0.2, 0.7, 0.2, 1) both; }
      .cj { flex-wrap: wrap; }
      .cj b { display: block; }
      .cj-sub { color: var(--ink-3); }
      .cj-line { margin: 0; color: var(--ink-3); display: flex; gap: var(--sp-3); align-items: center; }
    `,
  ],
})
export class CloudJoinPromptComponent {
  readonly join = inject(CloudJoinService);
  private readonly settings = inject(SettingsStore);
  /** The shell's floating copy; Settings → Orrery Cloud draws it inline. */
  readonly floating = input(false);
  /** The floating one steps aside while Settings is open (it asks there). */
  protected readonly shown = computed(() => this.join.ask() && !(this.floating() && this.settings.open()));
}
