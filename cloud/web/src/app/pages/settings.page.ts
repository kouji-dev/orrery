import { NgTemplateOutlet } from "@angular/common";
import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { Router } from "@angular/router";
import {
  KjButtonComponent,
  KjDialogService,
  KjOptionComponent,
  KjSelectComponent,
  KjTextareaComponent,
  KjToggleComponent,
} from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrDotComponent, OrrIconComponent, OrrSegComponent } from "@orrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import type { Token } from "../api/types";
import { NOTIFY, QUIET } from "../lib/catalog";
import { boolKey, keyMap } from "../lib/config";
import { ago, shortDate, shownMonthly } from "../lib/format";
import { totalMonthly, dotPulses, orrDot } from "../lib/views";
import { CloseAccountDialogComponent } from "../shell/close-account.component";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { Pwa } from "../state/pwa";
import { type ThemePref, ThemeService } from "../state/theme";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";

/** The quiet-hours key the phone's toggle writes (design/PhoneApp-14). */
export const QUIET_KEY = QUIET.key;

/** A token row of "Sign-in & paired screens". */
export function screenRow(t: Token, machineName: (id: string) => string, now = Date.now() / 1000): { title: string; sub: string; icon: string } {
  const where = t.machine_id ? machineName(t.machine_id) : null;
  const used = t.last_used_at ? (ago(t.last_used_at, now) === "now" ? "now" : `last used ${ago(t.last_used_at, now)} ago`) : "never used";
  if (t.current) return { title: "This browser", sub: browserName(), icon: "search" };
  if (t.scope === "web") return { title: t.label ?? "Browser", sub: used, icon: "search" };
  const label = t.label ?? "Client";
  const icon = /phone|pwa|iphone|android/i.test(label) ? "phone" : "terminal";
  return { title: label, sub: where ? `${where} · ${used}` : used, icon };
}

function browserName(): string {
  if (typeof navigator === "undefined") return "";
  const ua = navigator.userAgent;
  const b = /Edg\//.test(ua) ? "Edge" : /Firefox\//.test(ua) ? "Firefox" : /Chrome\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "Browser";
  const os = /Windows/.test(ua) ? "Windows" : /Mac OS/.test(ua) ? "macOS" : /Android/.test(ua) ? "Android" : /iPhone|iPad/.test(ua) ? "iOS" : /Linux/.test(ua) ? "Linux" : "";
  return os ? `${b} on ${os}` : b;
}

/** The browser's offset from UTC in minutes, as `notify.utcOffset` wants it (east positive). */
export function utcOffsetMinutes(d = new Date()): number {
  return -d.getTimezoneOffset();
}

/** `22:00`-shaped, as the server checks it. */
export function validTime(t: string): boolean {
  return /^([01]\d|2[0-3]):[0-5]\d$/.test(t);
}

/**
 * Settings (design/CloudApp-13; on the phone, design/PhoneApp-14): instances
 * and billing with the card on file, the display currency, the relay,
 * notifications and quiet hours (`notify.*`, saved in one batch), this
 * device's push and install, SSH keys, the screens signed in, and the
 * account: the legal texts (`/legal/*`, served by cloud/server) and closing it.
 */
@Component({
  selector: "cw-settings-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSegComponent, 
    OrrIconComponent,
    OrrDotComponent,
    NgTemplateOutlet,
    KjButtonComponent,
    KjToggleComponent,
    KjInput,
    KjSelectComponent,
    KjOptionComponent,
    KjTextareaComponent,
  ],
  host: { class: "page" },
  template: `
    <ng-template #quietTimes>
      <div class="quiet-times">
        <label class="small muted" for="q-start">From</label>
        <input kjInput id="q-start" class="o-input o-input--mono time-field" type="time" [value]="quietStart()" (change)="quietStart.set($any($event.target).value)" />
        <label class="small muted" for="q-end">to</label>
        <input kjInput id="q-end" class="o-input o-input--mono time-field" type="time" [value]="quietEnd()" (change)="quietEnd.set($any($event.target).value)" />
        <kj-button kjVariant="outline" [kjDisabled]="!quietDirty() || !validTime(quietStart()) || !validTime(quietEnd())" [kjLoading]="savingQuiet()" (click)="saveQuiet()">Save hours</kj-button>
      </div>
    </ng-template>

    @if (layout.phone()) {
      <div class="cw-scroll phone-list">
        <div class="p-eyebrow">This phone</div>
        <div class="o-item o-item--tap p-row tall"><span class="grow col"><span>Notifications</span><span class="p-sub">{{ pushLine() }}</span></span>
          @if (pwa.push() === 'on') {
            <kj-button kjVariant="ghost" (click)="pwa.disable()">Turn off</kj-button>
          } @else if (pwa.push() === 'off' || pwa.push() === 'busy') {
            <kj-button kjVariant="default" [kjLoading]="pwa.push() === 'busy'" (click)="pwa.enable()">Turn on</kj-button>
          }
        </div>
        @if (pwa.canInstall()) {
          <div class="o-item o-item--tap p-row"><span class="grow">Install Orrery on this phone</span><kj-button kjVariant="outline" (click)="install()">Install</kj-button></div>
        }
        <div class="p-eyebrow">Notify me when</div>
        @for (n of notif(); track n.id) {
          <div class="o-item o-item--tap p-row toggle"><span class="grow">{{ n.label }}</span>
            <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" /></div>
        }
        <div class="o-item o-item--tap p-row toggle"><span class="grow col"><span>Quiet hours</span><span class="p-sub">{{ quietLine() }} · Needs you still comes through</span></span>
          <kj-toggle appearance="switch" size="sm" ariaLabel="Quiet hours" [pressed]="quiet()" (pressedChange)="setNotify(QUIET_KEY, $event)" /></div>
        @if (quiet()) { <div class="p-pad"><ng-container [ngTemplateOutlet]="quietTimes" /></div> }
        <div class="p-eyebrow">Theme</div>
        <div class="p-seg"><orr-seg label="Theme" block size="tap" [options]="themeOptions" [value]="theme.pref()" (valueChange)="theme.set($any($event))" /></div>
        <div class="p-eyebrow">Instances &amp; billing</div>
        @for (m of instances(); track m.id) {
          <div class="o-item o-item--tap p-row inst"><orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" /><span class="w500">{{ m.name }}</span><span class="push price-tag">{{ m.price }}</span></div>
        }
        <div class="o-item o-item--tap p-row small muted"><span>{{ nextInvoice() }}</span><span class="push mono ink">{{ monthlyLabel() }}</span></div>
        <div class="p-eyebrow">This device</div>
        <div class="o-item o-item--tap p-row"><span class="muted">Relay</span><span class="push mono small ink2 trunc">{{ relayHost() }}</span></div>
        <div class="o-item o-item--tap p-row"><span class="muted">Encryption</span><span class="push ink2">{{ secure() ? 'TLS to the relay' : 'no TLS (local)' }}</span></div>
        <div class="o-item o-item--tap p-row"><span class="muted">Signed in</span><span class="push ink2 trunc">{{ signedInAs() }}</span></div>
        <div class="p-pad"><button type="button" (click)="signOut()" class="o-btn o-btn--destructive o-btn--tap o-btn--block">Sign out of this device</button></div>
        <div class="p-eyebrow">Account</div>
        <div class="o-item o-item--tap p-row legal-links"><a href="/legal/terms">Terms</a><a href="/legal/privacy">Privacy</a><a href="/legal/refunds">Refunds</a></div>
        <div class="o-item o-item--tap p-row tall"><span class="grow col"><span>Close account</span><span class="p-sub">Destroys your instances, stops billing, deletes your data</span></span>
          <kj-button kjVariant="destructive" (click)="openClose()">Close…</kj-button></div>
      </div>
    } @else {
      <div class="page-head">
        <div class="head-text">
          <h1>Settings</h1>
          <p>Your account, your instances and where Orrery may reach you.</p>
        </div>
      </div>
      <div class="cw-scroll settings-grid">
        <section class="cw-card set-card" aria-label="Instances and billing">
          <div class="set-head"><span class="eyebrow small">Instances &amp; billing</span><span class="push mono accent w500">{{ monthlyLabel() }}</span></div>
          @if (store.billing()?.status === 'past_due') {
            <div class="err-line" role="alert">The last invoice was not paid. Update your card so your instances keep running.</div>
          }
          @for (m of instances(); track m.id) {
            <div class="set-row"><orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" /><span class="w500">{{ m.name }}</span><span class="muted">{{ m.size }}</span><span class="push mono ink2">{{ m.price }}</span></div>
          } @empty {
            <div class="set-row muted">No instances. Your own computers are free.</div>
          }
          <div class="set-row" aria-label="Card on file">
            <orr-icon name="key" size="md" color="var(--ink-3)" />
            @if (store.billing()?.card; as c) {
              <span class="grow">{{ c.brand }} •••• {{ c.last4 }}</span><span class="muted small mono">exp {{ c.exp_month }}/{{ c.exp_year }}</span>
              <kj-button kjVariant="ghost" [kjLoading]="cardBusy()" (click)="addCard()">Replace</kj-button>
            } @else {
              <span class="grow muted">{{ cardRequired() ? 'No card on file: add one before creating an instance' : 'No card on file' }}</span>
              @if (store.billing()?.provider !== 'mock' || cardRequired()) {
                <kj-button kjVariant="outline" [kjLoading]="cardBusy()" (click)="addCard()">Add a card</kj-button>
              }
            }
          </div>
          <div class="set-row">
            <span class="grow">Show prices in</span>
            <div class="currency-select">
              <kj-select aria-label="Display currency" [value]="store.displayCurrency()" (valueChange)="setCurrency($any($event))">
                @for (c of currencies(); track c) { <kj-option [value]="c" [kjLabel]="c">{{ c }}</kj-option> }
              </kj-select>
            </div>
          </div>
          <div class="set-line muted">
            <span>{{ nextInvoice() }}</span>
            <kj-button kjVariant="outline" class="kj-push" (click)="go('/add')"><orr-icon name="plus" size="sm" />Create an instance</kj-button>
          </div>
          <span class="small faint">Each instance is its provider's price plus the Orrery service, billed in EUR{{ store.displayCurrency() !== 'EUR' ? '; ' + store.displayCurrency() + ' figures are estimates at a fixed rate' : '' }}. Your own computers are free.</span>
        </section>

        <section class="cw-card set-card relay-card" aria-label="Relay">
          <span class="eyebrow small">Relay</span>
          <div class="set-relay"><orr-dot [state]="dot(store.reachable() ? 'online' : 'offline')" [pulse]="pulses(store.reachable() ? 'online' : 'offline')" /><b class="w500 trunc">{{ relayHost() }}</b><span class="push mono small muted">{{ secure() ? 'TLS' : 'no TLS' }}@if (store.version(); as v) { · {{ v }}}</span></div>
          <p class="muted lh">The relay carries one thing: each session's live stream, so every screen you open sees the same session. Configuration and keys go straight to your machines, never through it. Machines join it with <code>orrery node join {{ relayHost() }}</code>.</p>
        </section>

        <section class="cw-card set-card tight" id="notifications" aria-label="Notifications">
          <span class="eyebrow small">Notifications · phone and browser</span>
          <div class="set-row tall">
            <div class="col grow"><span>This browser</span><span class="small muted">{{ pushLine() }}</span></div>
            @if (pwa.push() === 'on') {
              <kj-button kjVariant="ghost" (click)="pwa.disable()">Turn off</kj-button>
            } @else if (pwa.push() === 'off' || pwa.push() === 'busy') {
              <kj-button kjVariant="default" [kjLoading]="pwa.push() === 'busy'" (click)="pwa.enable()"><orr-icon name="bell" size="sm" />Turn on</kj-button>
            }
          </div>
          @if (pwa.canInstall()) {
            <div class="set-row tall"><div class="col grow"><span>Install the app</span><span class="small muted">Opens in its own window; on a phone, pushes reach the lock screen.</span></div>
              <kj-button kjVariant="outline" (click)="install()">Install</kj-button></div>
          }
          @for (n of notif(); track n.id) {
            <div class="set-row tall">
              <div class="col grow"><span>{{ n.label }}</span><span class="mono small faint">{{ n.key }}</span></div>
              <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" />
            </div>
          }
          <div class="set-row tall">
            <div class="col grow"><span>Quiet hours</span><span class="small muted">{{ quietLine() }} · “Needs you” still comes through</span></div>
            <kj-toggle appearance="switch" size="sm" ariaLabel="Quiet hours" [pressed]="quiet()" (pressedChange)="setNotify(QUIET_KEY, $event)" />
          </div>
          @if (quiet()) { <ng-container [ngTemplateOutlet]="quietTimes" /> }
        </section>

        <section class="cw-card set-card tight" id="sign-in" aria-label="Sign-in and paired screens">
          <span class="eyebrow small">Sign-in &amp; paired screens</span>
          <div class="set-row"><orr-icon name="user" size="md" color="var(--ink-3)" /><span>{{ signedInAs() }}</span><span class="push faint">magic link · passkeys soon</span></div>
          @for (t of screens(); track t.id) {
            <div class="set-row tall">
              <orr-icon [name]="t.icon" size="md" color="var(--ink-3)" />
              <div class="col grow"><span>{{ t.title }}</span><span class="small muted">{{ t.sub }}</span></div>
              @if (t.current) {
                <kj-button kjVariant="ghost" (click)="signOut()">Sign out</kj-button>
              } @else {
                <kj-button kjVariant="ghost" (click)="revoke(t.id, t.title)">Revoke</kj-button>
              }
            </div>
          }
        </section>

        <section class="cw-card set-card tight" id="ssh" aria-label="SSH keys">
          <span class="eyebrow small">SSH keys · your instances</span>
          @for (k of store.sshKeys(); track k.id) {
            <div class="set-row tall">
              <orr-icon name="key" size="md" color="var(--ink-3)" />
              <div class="col grow"><span>{{ k.name }}</span><span class="mono small faint trunc">{{ k.fingerprint }}</span></div>
              <kj-button kjVariant="ghost" (click)="removeKey(k.id, k.name)">Remove</kj-button>
            </div>
          } @empty {
            <div class="set-row muted">No keys. Instances accept no SSH at all until you add one and pick it on the instance.</div>
          }
          <label class="o-label field-label" for="ssh-new">Add a public key</label>
          <kj-textarea id="ssh-new" class="mono" [kjRows]="2" kjResize="none" kjPlaceholder="ssh-ed25519 AAAA… you@laptop" [kjValue]="newKey()" (input)="newKey.set($any($event.target).value)" />
          <div class="row-gap">
            <kj-button kjVariant="outline" [kjDisabled]="!newKey().trim()" [kjLoading]="keyBusy()" (click)="addKey()"><orr-icon name="plus" size="sm" />Add key</kj-button>
            <span class="small faint">Keys only, no passwords. Removing one takes it off every instance.</span>
          </div>
        </section>

        <section class="cw-card set-card tight set-wide" id="account" aria-label="Account">
          <span class="eyebrow small">Account</span>
          <div class="set-row legal-links">
            <orr-icon name="info" size="md" color="var(--ink-3)" />
            <a href="/legal/terms">Terms of Service</a><a href="/legal/privacy">Privacy notice</a><a href="/legal/refunds">Refund policy</a>
          </div>
          <div class="set-row tall">
            <div class="col grow"><span>Close account</span><span class="small muted">Destroys your instances, stops billing and deletes your account data. Code on your own computers is untouched.</span></div>
            <kj-button kjVariant="destructive" (click)="openClose()">Close account…</kj-button>
          </div>
        </section>
      </div>
    }
  `,
})
export class SettingsPage {
  protected readonly dot = orrDot;
  protected readonly pulses = dotPulses;
  /** `?card=added`: back from Stripe's page. */
  readonly card = input<string | undefined>(undefined);

  protected readonly store = inject(CloudStore);
  protected readonly layout = inject(LayoutService);
  protected readonly theme = inject(ThemeService);
  protected readonly pwa = inject(Pwa);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  private readonly dialog = inject(KjDialogService);
  protected readonly QUIET_KEY = QUIET_KEY;
  protected readonly validTime = validTime;
  protected readonly themeOptions: { value: ThemePref; label: string }[] = [
    { value: "graphite", label: "Graphite" },
    { value: "paper", label: "Paper" },
    { value: "system", label: "System" },
  ];
  /** The relay this account's machines join (`/me` → `relay.url`), else this origin. */
  protected readonly relayHost = computed(() => {
    const u = this.store.relayUrl();
    if (u) return u.replace(/^(wss?|https?):\/\//, "").replace(/\/+$/, "");
    return typeof location === "undefined" ? "" : location.host;
  });
  protected readonly secure = computed(() => {
    const u = this.store.relayUrl();
    if (u) return /^(wss|https):/.test(u);
    return typeof location !== "undefined" && location.protocol === "https:";
  });

  /** Optimistic values while a write is in flight. */
  private readonly overrides = signal<Record<string, boolean>>({});
  private readonly user = computed(() => keyMap(this.store.userConfig()));
  protected readonly notif = computed(() =>
    NOTIFY.map((n) => ({ ...n, on: this.overrides()[n.key] ?? boolKey(this.user(), n.key, n.fallback) })),
  );
  protected readonly quiet = computed(() => this.overrides()[QUIET_KEY] ?? boolKey(this.user(), QUIET_KEY, false));
  private readonly savedStart = computed(() => strKey(this.user(), QUIET.start) ?? QUIET.defaultStart);
  private readonly savedEnd = computed(() => strKey(this.user(), QUIET.end) ?? QUIET.defaultEnd);
  protected readonly quietStart = signal<string>(QUIET.defaultStart);
  protected readonly quietEnd = signal<string>(QUIET.defaultEnd);
  protected readonly quietDirty = computed(() => this.quietStart() !== this.savedStart() || this.quietEnd() !== this.savedEnd());
  protected readonly quietLine = computed(() => `${this.savedStart()} – ${this.savedEnd()}`);
  protected readonly savingQuiet = signal(false);

  protected readonly instances = computed(() => this.store.machines().filter((m) => m.isInstance));
  protected readonly monthlyLabel = computed(() => {
    const b = this.store.billing();
    if (b) return shownMonthly(b.display, b.total_cents, b.currency);
    return totalMonthly(this.instances());
  });
  protected readonly nextInvoice = computed(() => {
    const d = this.store.billing()?.next_invoice_date;
    return d ? `Next invoice ${shortDate(d)}` : "Next invoice on the 1st";
  });
  protected readonly cardRequired = computed(() => this.store.billing()?.card_required ?? this.store.me()?.billing?.card_required ?? false);
  protected readonly cardBusy = signal(false);
  protected readonly currencies = computed(() => this.store.me()?.currencies ?? this.store.sizes()?.display_currencies ?? ["EUR"]);
  protected readonly signedInAs = computed(() => {
    const a = this.store.me()?.account;
    if (!a) return "";
    return a.github_login ? `Signed in with GitHub · ${a.github_login}` : `Signed in with email · ${a.email ?? ""}`;
  });
  protected readonly screens = computed(() => {
    const name = (id: string) => this.store.machines().find((m) => m.id === id)?.name ?? id;
    return this.store
      .tokens()
      .filter((t) => t.scope !== "node")
      .map((t) => ({ id: t.id, current: !!t.current, ...screenRow(t, name) }));
  });
  protected readonly pushLine = computed(() => {
    switch (this.pwa.push()) {
      case "on":
        return "On · pushes when a session needs you, finishes or fails";
      case "blocked":
        return "Blocked in the browser's site settings: allow notifications there, then reload";
      case "server-off":
        return this.pwa.pushError() ?? "Web Push is off on this server";
      case "unsupported":
        return "This browser cannot receive pushes (on iOS, install the app first)";
      case "busy":
        return "Asking the browser…";
      default:
        return this.pwa.pushError() ?? "Off · turn on to get a push when a session needs you";
    }
  });

  protected readonly newKey = signal("");
  protected readonly keyBusy = signal(false);

  constructor() {
    inject(UiStore).crumbs.set(["Settings"]);
    void this.store.refreshBilling().catch(() => undefined);
    void this.store.refreshTokens().catch(() => undefined);
    void this.store.refreshSshKeys().catch(() => undefined);
    // The time fields follow the saved hours until edited.
    effect(() => {
      const s = this.savedStart();
      const e = this.savedEnd();
      untracked(() => {
        this.quietStart.set(s);
        this.quietEnd.set(e);
      });
    });
    effect(() => {
      if (this.card() === "added")
        untracked(() => {
          this.toasts.ok("Card added · you can create instances");
          void this.store.refreshBilling().catch(() => undefined);
          void this.router.navigate([], { queryParams: { card: null }, queryParamsHandling: "merge", replaceUrl: true });
        });
    });
  }

  protected go(path: string): void {
    void this.router.navigateByUrl(path);
  }

  async setNotify(key: string, on: boolean): Promise<void> {
    this.overrides.update((o) => ({ ...o, [key]: on }));
    try {
      const keys: { key: string; value: unknown }[] = [{ key, value: on }];
      // Turning quiet hours on writes the window and this browser's offset with it, in one batch.
      if (key === QUIET_KEY && on) {
        keys.push({ key: QUIET.start, value: this.quietStart() }, { key: QUIET.end, value: this.quietEnd() }, { key: QUIET.offset, value: utcOffsetMinutes() });
      }
      this.store.setUserConfig(await this.api.putUserKeys(keys));
      this.toasts.ok(`${key} = ${on} saved · synced to your screens`);
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.overrides.update((o) => {
        const { [key]: _, ...rest } = o;
        return rest;
      });
    }
  }

  async saveQuiet(): Promise<void> {
    this.savingQuiet.set(true);
    try {
      this.store.setUserConfig(
        await this.api.putUserKeys([
          { key: QUIET.start, value: this.quietStart() },
          { key: QUIET.end, value: this.quietEnd() },
          { key: QUIET.offset, value: utcOffsetMinutes() },
        ]),
      );
      this.toasts.ok(`Quiet hours ${this.quietStart()} – ${this.quietEnd()} saved`);
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.savingQuiet.set(false);
    }
  }

  async setCurrency(code: string): Promise<void> {
    if (!code || code === this.store.displayCurrency()) return;
    try {
      this.store.me.set(await this.api.updateMe({ display_currency: code }));
      await this.store.refreshPrices();
      this.toasts.ok(`Prices shown in ${code}${code === "EUR" ? "" : " · estimates; billing stays in EUR"}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  async addCard(): Promise<void> {
    this.cardBusy.set(true);
    try {
      location.assign(await this.api.cardSetupUrl());
    } catch (e) {
      this.toasts.error(errorText(e));
      this.cardBusy.set(false);
    }
  }

  async addKey(): Promise<void> {
    const line = this.newKey().trim();
    if (!line) return;
    this.keyBusy.set(true);
    try {
      const k = await this.api.addSshKey(line);
      this.newKey.set("");
      await this.store.refreshSshKeys();
      this.toasts.ok(`${k.name} added · ${k.fingerprint}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.keyBusy.set(false);
    }
  }

  async removeKey(id: string, name: string): Promise<void> {
    try {
      await this.api.removeSshKey(id);
      await this.store.refreshSshKeys();
      this.toasts.ok(`${name} removed from every instance`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  async install(): Promise<void> {
    if (await this.pwa.install()) this.toasts.ok("Orrery installed");
  }

  async revoke(id: string, title: string): Promise<void> {
    try {
      await this.api.revokeToken(id);
      await this.store.refreshTokens();
      this.toasts.ok(`${title} signed out`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  /** The close-account dialog; it signs out and goes to sign-in itself. */
  protected openClose(): void {
    this.dialog.open(CloseAccountDialogComponent, { alert: true });
  }

  async signOut(): Promise<void> {
    try {
      await this.api.logout();
    } catch {
      /* the cookie may already be gone */
    }
    this.store.stop();
    this.store.forget();
    this.store.me.set(null);
    await this.router.navigateByUrl("/sign-in");
  }
}

function strKey(keys: ReturnType<typeof keyMap>, key: string): string | null {
  const v = keys.get(key)?.value;
  return typeof v === "string" ? v : null;
}
