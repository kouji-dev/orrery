import { ChangeDetectionStrategy, Component, type OnInit, inject, input, signal } from "@angular/core";
import { KjInput } from "@kouji-ui/core";
import { OrrIconComponent, OrrLogoComponent, OrrSpinnerComponent } from "@getorrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import { type AskedMail, askedMail, rememberAsked, rememberNext } from "../state/auth";
import { normalizeCode } from "./add-machine.page";

/**
 * Sign in (decision 0008): GitHub first-class, or an email with a link and a
 * code. All end in the `orrery_session` cookie and the app. The code is for an
 * app installed on an iPhone: a link in Mail opens Safari, whose cookies the
 * Home Screen app does not share. Passkeys later.
 */
@Component({
  selector: "cw-sign-in-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSpinnerComponent, OrrIconComponent, OrrLogoComponent, KjInput],
  host: { class: "auth-page" },
  template: `
    <main class="auth-card cw-card" aria-labelledby="si-title">
      <div class="auth-brand"><orr-logo wordmark class="word big" /><span class="sub">Cloud</span></div>
      @if (sent()) {
        <h1 id="si-title">Check your inbox</h1>
        <p class="muted lh">We sent a link and a code to <b class="ink">{{ email() }}</b>. Open the link in this browser, or type the code here. Either works once, for 15 minutes.</p>
        <form class="auth-form" (submit)="$event.preventDefault(); enterCode()">
          <label class="o-label field-label" for="si-code">Code from the mail</label>
          <input kjInput id="si-code" class="o-input o-input--tap code-field code-field--block" type="text" inputmode="text" autocomplete="one-time-code" autocapitalize="characters" spellcheck="false" placeholder="ABCD-EFGH" [value]="code()" (input)="typeCode($any($event.target))" [attr.aria-invalid]="error() ? 'true' : null" [attr.aria-describedby]="error() ? 'si-code-error' : null" />
          <button type="submit" [disabled]="code().length !== 9 || busy()" [attr.aria-busy]="busy() || null" class="o-btn o-btn--default o-btn--tap o-btn--block">@if (busy()) { <orr-spinner size="sm" /> }Sign in</button>
        </form>
        @if (error(); as e) { <div class="err-line" id="si-code-error" role="alert" data-testid="code-error">{{ e }}</div> }
        <button type="button" class="o-btn o-btn--ghost o-btn--tap o-btn--block" (click)="again()">Send another mail</button>
      } @else {
        <h1 id="si-title">Sign in</h1>
        @if (closed()) {
          <p class="ok-line" role="status" data-testid="closed">Your account is closed: its instances are destroyed, billing has stopped and its data is deleted. Signing in again starts a new, empty account.</p>
        }
        @if (expired() !== undefined) {
          <p class="err-line" role="status" data-testid="signed-out">{{ expired() === "1" ? "Your session expired after 30 days. Sign in again to carry on." : "You were signed out (the session was revoked). Sign in again to carry on." }}</p>
        }
        <p class="muted lh">Your machines, sessions and instances, on every screen.</p>
        <button type="button" (click)="github()" class="o-btn o-btn--default o-btn--tap o-btn--block"><orr-icon name="github" size="md" />Continue with GitHub</button>
        <div class="auth-or"><span>or</span></div>
        <form class="auth-form" (submit)="$event.preventDefault(); magic()">
          <label class="o-label field-label" for="si-email">Email</label>
          <input kjInput id="si-email" class="o-input o-input--lg" type="email" autocomplete="email" placeholder="you@example.com" required [value]="email()" (input)="email.set($any($event.target).value)" />
          <button type="submit" [disabled]="!validEmail()" [attr.aria-busy]="busy() || null" class="o-btn o-btn--outline o-btn--tap o-btn--block">@if (busy()) { <orr-spinner size="sm" /> } @else { <orr-icon name="mail" size="md" /> }Email me a sign-in link</button>
        </form>
        @if (error(); as e) { <div class="err-line" role="alert" data-testid="sign-in-error">{{ e }}</div> }
        <p class="small faint">Passkeys are coming. A phone, the desktop app or a TUI signs in with a device code from here once you are in.</p>
      }
      <nav class="auth-legal legal-links small" aria-label="Legal"><a href="/legal/terms">Terms</a><a href="/legal/privacy">Privacy</a><a href="/legal/refunds">Refunds</a></nav>
    </main>
  `,
})
export class SignInPage implements OnInit {
  /** `?next=` — where to land after signing in. */
  readonly next = input<string | undefined>(undefined);
  /** `?expired=1`: the session ran out; `0`: it was revoked. Set by the store on a 401. */
  readonly expired = input<string | undefined>(undefined);
  /** `?closed=1`: the account was just closed (Settings → Close account). */
  readonly closed = input<string | undefined>(undefined);
  /** `?error=<code>`: the server's GitHub callback refused the sign-in. Only codes are read, never text. */
  readonly errorCode = input<string | undefined>(undefined, { alias: "error" });

  private readonly api = inject(CloudApi);
  /** Asked in the last 15 minutes: an iPhone may restart the installed app while the person reads the mail. */
  private readonly asked: AskedMail | null = askedMail();
  protected readonly email = signal(this.asked?.email ?? "");
  protected readonly sent = signal(this.asked !== null);
  protected readonly code = signal("");
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  ngOnInit(): void {
    // Shown on either screen: a link that was refused lands here while its code is still waited for.
    this.error.set(githubError(this.errorCode()));
  }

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
      rememberAsked(this.email().trim());
      this.code.set("");
      this.sent.set(true);
    } catch (e) {
      this.error.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }

  protected typeCode(field: HTMLInputElement): void {
    // Written back at once: a paste with spaces or in lower case shows as the code it is.
    field.value = normalizeCode(field.value);
    this.code.set(field.value);
    this.error.set(null);
  }

  async enterCode(): Promise<void> {
    if (this.code().length !== 9 || this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.magicCode(this.code());
      rememberAsked(null);
      // The inbox screen may be a restored one, reached from another link than the one that asked.
      rememberNext(this.next());
      // A full load, as the link does: nothing the last account left in memory is shown to this one.
      location.assign("/");
    } catch (e) {
      this.error.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }

  protected again(): void {
    rememberAsked(null);
    this.error.set(null);
    this.sent.set(false);
  }
}

/** What a `?error=` code from the GitHub callback means, and what to do. */
export function githubError(code: string | undefined): string | null {
  if (!code) return null;
  switch (code) {
    case "bad_state":
      return "That GitHub sign-in could not be checked: it was started in another browser or tab, took more than 10 minutes, or was already used. Continue with GitHub to start again.";
    case "github_denied":
      return "GitHub sign-in was cancelled. Continue with GitHub to try again, or use an email link.";
    case "github_failed":
      return "GitHub did not confirm who you are. Try again in a moment, or use an email link.";
    case "bad_callback":
      return "GitHub sent back an incomplete answer. Continue with GitHub to start again.";
    case "github_not_configured":
      return "GitHub sign-in is off on this server. Use an email link.";
    case "link_other_browser":
      return "Open this link in the browser you started from: a sign-in link only works in the browser that asked for it. If you asked from the installed app, type the code from the same mail there. Or enter your email below to sign in to this browser.";
    default:
      return "GitHub sign-in did not finish. Try again, or use an email link.";
  }
}
