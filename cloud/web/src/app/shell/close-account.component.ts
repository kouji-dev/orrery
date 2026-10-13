import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { Router } from "@angular/router";
import { KjButtonComponent, KjDialogComponent, KjDialogRef } from "@kouji-ui/components";
import { KjIconDirective, KjInput } from "@kouji-ui/core";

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
  imports: [KjDialogComponent, KjButtonComponent, KjIconDirective, KjInput],
  host: { role: "alertdialog", "aria-modal": "true", "aria-labelledby": "ca-title", "aria-describedby": "ca-what" },
  template: `
    <kj-dialog-shell>
      <form class="kj-dialog close-account" (submit)="$event.preventDefault(); close()">
        <div class="ns-head">
          <span class="ns-ico danger"><i kjIcon="alert-triangle" class="ico-15"></i></span>
          <div class="ns-title">
            <b id="ca-title">Close your account</b>
            <span>This cannot be undone.</span>
          </div>
          <kj-button class="ns-close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Cancel" (click)="cancel()"><i kjIcon="x" class="ico-14"></i></kj-button>
        </div>

        <div id="ca-what" class="ca-what">
          <span class="field-label">This deletes</span>
          <ul class="ca-list">
            @for (l of lines(); track l) { <li>{{ l }}</li> }
          </ul>
          <p class="small muted lh">Code on your own computers is untouched. Database backups keep a copy for up to 14 days; invoices stay with Stripe as the law requires (<a href="/legal/privacy" target="_blank" rel="noopener">Privacy notice</a> §5).</p>
        </div>

        <div>
          <label class="field-label" for="ca-confirm">Type <b class="ink mono">{{ word() }}</b> to confirm</label>
          <input
            kjInput
            id="ca-confirm"
            class="cw-field mono"
            autocomplete="off"
            spellcheck="false"
            autocapitalize="off"
            [attr.placeholder]="word()"
            [value]="typed()"
            (input)="typed.set($any($event.target).value)"
          />
        </div>

        @if (error(); as e) {
          <div class="ns-error" role="alert">{{ e }}</div>
        }

        <div class="ns-foot">
          <span class="ns-hint">Instances and billing stop at once.</span>
          <kj-button kjVariant="ghost" (click)="cancel()">Cancel</kj-button>
          <kj-button kjVariant="danger-soft" kjType="submit" [kjDisabled]="!ok()" [kjLoading]="busy()">Close account</kj-button>
        </div>
      </form>
    </kj-dialog-shell>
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
