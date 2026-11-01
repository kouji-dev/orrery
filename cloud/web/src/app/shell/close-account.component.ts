import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { Router } from "@angular/router";
import { KjButtonComponent, KjDialogRef } from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrDialogFootDirective, OrrDialogShellComponent } from "@getorrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import { closeSummary, confirmMatches, confirmWord, failureLine } from "../lib/close-account";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";

/**
 * Close the account (Settings → Account): what goes, counted from what this
 * browser has loaded; the account's email typed to confirm; then
 * `DELETE /api/v1/account`, and sign-in says it is done. Opened by the
 * Settings page with `KjDialogService.open(…, { alert: true })`.
 */
@Component({
  selector: "cw-close-account-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent, KjInput],
  host: { role: "alertdialog", "aria-modal": "true", "aria-label": "Close your account", "aria-describedby": "ca-what" },
  template: `
    <orr-dialog-shell heading="Close your account" sub="This cannot be undone." icon="alert" tone="danger" size="sm" closeLabel="Cancel">
      <div id="ca-what" class="o-field">
        <span class="o-label">This deletes</span>
        <ul class="ca-list">
          @for (l of lines(); track l) { <li>{{ l }}</li> }
        </ul>
        <p class="ca-note">Code on your own computers is untouched. Database backups keep a copy for up to 14 days; invoices stay with Stripe as the law requires (<a href="/legal/privacy" target="_blank" rel="noopener">Privacy notice</a> §5).</p>
      </div>

      <div class="o-field">
        <label class="o-label" for="ca-confirm">Type <b class="mono word-confirm">{{ word() }}</b> to confirm</label>
        <input
          kjInput
          id="ca-confirm"
          class="o-input o-input--mono"
          autocomplete="off"
          spellcheck="false"
          autocapitalize="off"
          [attr.placeholder]="word()"
          [value]="typed()"
          (input)="typed.set($any($event.target).value)"
          (keydown.enter)="$event.preventDefault(); close()"
        />
      </div>

      @if (error(); as e) {
        <div class="o-banner o-banner--error ns-error" role="alert">{{ e }}</div>
      }

      <span orrDialogFoot class="meta">Instances and billing stop at once.</span>
      <kj-button orrDialogFoot kjVariant="outline" (click)="cancel()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="danger-soft" [kjDisabled]="!ok()" [kjLoading]="busy()" (click)="close()">Close account</kj-button>
    </orr-dialog-shell>
  `,
})
export class CloseAccountDialogComponent {
  private readonly store = inject(CloudStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  private readonly ref = inject(KjDialogRef, { optional: true });

  private readonly account = computed(() => this.store.me()?.account ?? null);
  protected readonly word = computed(() => confirmWord(this.account()));
  protected readonly typed = signal("");
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly ok = computed(() => confirmMatches(this.typed(), this.account()) && !this.busy());
  protected readonly lines = computed(() => {
    const ms = this.store.machines();
    return closeSummary({
      instances: ms.filter((m) => m.isInstance).length,
      computers: ms.filter((m) => !m.isInstance).length,
      sessions: this.store.sessionsRaw().length,
      screens: this.store.tokens().filter((t) => t.scope !== "node").length,
      sshKeys: this.store.sshKeys().length,
    });
  });

  protected cancel(): void {
    if (!this.busy()) this.ref?.close();
  }

  async close(): Promise<void> {
    if (!this.ok()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      const r = await this.api.closeAccount(this.typed().trim());
      const left = failureLine(r);
      if (left) this.toasts.error(left);
      this.store.stop();
      this.store.forget();
      this.store.me.set(null);
      this.ref?.close();
      await this.router.navigate(["/sign-in"], { queryParams: { closed: "1" } });
    } catch (e) {
      this.error.set(errorText(e));
      this.busy.set(false);
    }
  }
}
