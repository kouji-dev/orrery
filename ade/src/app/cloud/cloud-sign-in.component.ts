import { OrrIconComponent, OrrSpinnerComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { KjButtonComponent, KjFieldComponent, KjFieldLabelComponent, KjInputComponent, KjSpinnerComponent } from "@kouji-ui/components";

import { CloudService } from "./cloud.service";

/**
 * Sign in to Orrery Cloud (platform plan 05): the relay's address, then a
 * device code the person approves in the web app — the same flow as
 * `orrery login <relay>`. Shows the code and the link while it waits (the
 * browser is opened for them), says what to do when the code is denied or
 * expires, and when signed in shows where, with Sign out.
 *
 * Used by Settings → Cloud and by the chat's session picker.
 */
@Component({
  selector: "app-cloud-sign-in",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSpinnerComponent, OrrIconComponent, KjButtonComponent, KjFieldComponent, KjFieldLabelComponent, KjInputComponent, KjSpinnerComponent],
  host: { class: "cs", "data-testid": "cloud-sign-in" },
  template: `
    @let st = cloud.status();
    @let si = cloud.signIn();
    @if (st?.signedIn) {
      <div class="cs-row" data-testid="cloud-signed-in">
        <orr-icon name="check" size="sm" color="var(--st-done)" />
        <span>Signed in to Orrery Cloud through <code>{{ host(st?.relayUrl) }}</code></span>
        @if (showSignOut()) {
          <kj-button kjVariant="outline" kjSize="sm" class="cs-end" data-testid="cloud-sign-out" (click)="cloud.signOut()">Sign out</kj-button>
        }
      </div>
    } @else if (si.phase === 'waiting') {
      <div class="cs-wait" aria-live="polite" data-testid="cloud-code">
        <span class="cs-label">Approve this code in the web app</span>
        <code class="cs-code">{{ si.start.userCode }}</code>
        <span class="cs-sub">
          <orr-spinner size="sm" /> Waiting for approval at
          <a [href]="si.start.verificationUriComplete || si.start.verificationUri" target="_blank" rel="noreferrer">{{ si.start.verificationUri }}</a>
          · the code lasts {{ minutes(si.start.expiresIn) }} min
        </span>
        <kj-button kjVariant="ghost" kjSize="sm" (click)="cloud.cancelSignIn()">Cancel</kj-button>
      </div>
    } @else {
      <kj-field>
        <kj-field-label>Relay</kj-field-label>
        <kj-input data-testid="cloud-relay" [value]="cloud.relayDraft()" (input)="cloud.relayDraft.set($any($event.target).value)" (keydown.enter)="start()" placeholder="https://relay.example" />
      </kj-field>
      @if (si.phase === 'error') { <p class="cs-error" role="alert" data-testid="cloud-error">{{ si.message }}</p> }
      <div class="cs-row">
        <span class="cs-sub">Reach your other machines' sessions through the relay. You approve this ADE once in the web app; its token stays on this machine.</span>
        <kj-button class="cs-end" data-testid="cloud-sign-in-start" [kjDisabled]="!ready() || si.phase === 'starting'" (click)="start()">
          @if (si.phase === 'starting') { <kj-spinner kjSize="sm" /> } @else { <orr-icon name="globe" size="sm" /> }
          Sign in
        </kj-button>
      </div>
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; gap: var(--sp-5); min-width: 0; }
      .cs-row { display: flex; align-items: center; gap: var(--sp-4); flex-wrap: wrap; }
      .cs-end { margin-left: auto; }
      .cs-wait { display: flex; flex-direction: column; align-items: flex-start; gap: var(--sp-3); }
      .cs-label { color: var(--ink-3); }
      .cs-code { font-family: var(--font-mono); font-size: var(--fs-lg); letter-spacing: 0.12em; color: var(--ink); padding: var(--sp-2) var(--sp-5); border: 1px solid var(--hair-2); border-radius: var(--r-md); background: var(--panel-2); }
      .cs-sub { color: var(--ink-3); display: inline-flex; gap: var(--sp-2); align-items: center; flex-wrap: wrap; }
      .cs-error { margin: 0; color: var(--sem-del); overflow-wrap: anywhere; }
    `,
  ],
})
export class CloudSignInComponent {
  readonly cloud = inject(CloudService);
  /** Settings shows Sign out here; the picker does not. */
  readonly showSignOut = input(true);

  readonly ready = computed(() => this.cloud.relayDraft().trim().length > 0);

  start(): void {
    if (this.ready()) void this.cloud.startSignIn(this.cloud.relayDraft());
  }

  host(url: string | null | undefined): string {
    if (!url) return "the relay";
    try {
      return new URL(url).host || url;
    } catch {
      return url;
    }
  }

  minutes(seconds: number): number {
    return Math.max(1, Math.round(seconds / 60));
  }
}
