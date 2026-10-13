import { ChangeDetectionStrategy, Component, inject, input, signal } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { KjIconDirective, KjInput } from "@kouji-ui/core";

import { CloudApi, errorText } from "../api/cloud-api";
import { rememberNext } from "../state/auth";
import { MarkComponent } from "../ui/mark.component";

/**
 * Sign in (decision 0008): GitHub first-class, or an email magic link. Both
 * end in the `orrery_session` cookie and a redirect to the app. Passkeys later.
 */
@Component({
  selector: "cw-sign-in-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, KjIconDirective, KjInput, MarkComponent],
  host: { class: "auth-page" },
  template: `
    <main class="auth-card cw-card" aria-labelledby="si-title">
      <div class="auth-brand"><cw-mark [size]="32" /><span class="word big"><span class="o">O</span>rrery</span><span class="sub">Cloud</span></div>
      @if (sent()) {
        <h1 id="si-title">Check your inbox</h1>
        <p class="muted lh">We sent a sign-in link to <b class="ink">{{ email() }}</b>. It works once and expires in 15 minutes. You can close this tab.</p>
        <kj-button kjVariant="ghost" (click)="sent.set(false)">Use another address</kj-button>
      } @else {
        <h1 id="si-title">Sign in</h1>
        @if (closed()) {
          <p class="ok-line" role="status" data-testid="closed">Your account is closed: its instances are destroyed, billing has stopped and its data is deleted. Signing in again starts a new, empty account.</p>
        }
        @if (expired() !== undefined) {
          <p class="err-line" role="status" data-testid="signed-out">{{ expired() === "1" ? "Your session expired after 30 days. Sign in again to carry on." : "You were signed out (the session was revoked). Sign in again to carry on." }}</p>
        }
        <p class="muted lh">Your machines, sessions and instances, on every screen.</p>
        <kj-button kjVariant="default" class="full big" (click)="github()"><i kjIcon="github" class="ico-15"></i>Continue with GitHub</kj-button>
        <div class="auth-or"><span>or</span></div>
        <form class="auth-form" (submit)="$event.preventDefault(); magic()">
          <label class="field-label" for="si-email">Email</label>
          <input kjInput id="si-email" class="cw-field" type="email" autocomplete="email" placeholder="you@example.com" required [value]="email()" (input)="email.set($any($event.target).value)" />
          <kj-button kjVariant="outline" kjType="submit" class="full big" [kjDisabled]="!validEmail()" [kjLoading]="busy()"><i kjIcon="mail" class="ico-15"></i>Email me a sign-in link</kj-button>
        </form>
        @if (error(); as e) { <div class="err-line" role="alert">{{ e }}</div> }
        <p class="small faint">Passkeys are coming. A phone, the ADE or a TUI signs in with a device code from here once you are in.</p>
      }
      <nav class="auth-legal legal-links small" aria-label="Legal"><a href="/legal/terms">Terms</a><a href="/legal/privacy">Privacy</a><a href="/legal/refunds">Refunds</a></nav>
    </main>
  `,
})
export class SignInPage {
  /** `?next=` — where to land after signing in. */
  readonly next = input<string | undefined>(undefined);
  /** `?expired=1`: the session ran out; `0`: it was revoked. Set by the store on a 401. */
  readonly expired = input<string | undefined>(undefined);
  /** `?closed=1`: the account was just closed (Settings → Close account). */
  readonly closed = input<string | undefined>(undefined);

  private readonly api = inject(CloudApi);
  protected readonly email = signal("");
  protected readonly sent = signal(false);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected validEmail(): boolean {
    return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(this.email().trim());
  }

  protected async github(): Promise<void> {
    this.error.set(null);
    const off = await this.api.githubReady();
    if (off) {
      this.error.set(off);
      return;
    }
    rememberNext(this.next());
    location.assign(this.api.githubStartUrl());
  }

  async magic(): Promise<void> {
    if (!this.validEmail()) return;
    this.busy.set(true);
    this.error.set(null);
    rememberNext(this.next());
    try {
      await this.api.magicStart(this.email().trim());
      this.sent.set(true);
    } catch (e) {
      this.error.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }
}
