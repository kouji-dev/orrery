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
import { OrrDotComponent, OrrEmptyComponent, OrrIconComponent, OrrSegComponent, OrrSettingGroupComponent, OrrSettingRowComponent } from "@getorrery/ui";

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

/** Installing on iOS: no browser there offers it, so the steps are written out. */
const IOS_STEPS = "Tap Share, then Add to Home Screen. Open Orrery from the Home Screen, sign in there (type the code from the mail), then turn on Notifications.";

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
    OrrEmptyComponent,
    OrrSettingGroupComponent,
    OrrSettingRowComponent,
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
        <orr-set-group heading="This phone">
          <orr-row label="Notifications" [hint]="pushLine()">
            @if (pwa.push() === 'on') {
              <kj-button kjVariant="ghost" (click)="pwa.disable()">Turn off</kj-button>
            } @else if (pwa.push() === 'off' || pwa.push() === 'busy') {
              <kj-button kjVariant="default" [kjLoading]="pwa.push() === 'busy'" (click)="pwa.enable()">Turn on</kj-button>
            }
          </orr-row>
          @if (pwa.canInstall()) {
            <orr-row label="Install Orrery on this phone"><kj-button kjVariant="outline" (click)="install()">Install</kj-button></orr-row>
          } @else if (pwa.iosInstall()) {
            <orr-row label="Install Orrery on this phone" [hint]="IOS_STEPS" />
          }
        </orr-set-group>
        <orr-set-group heading="Notify me when">
          @for (n of notif(); track n.id) {
            <orr-row [label]="n.label" [config]="n.key">
              <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" />
            </orr-row>
          }
          <orr-row label="Quiet hours" [hint]="quietLine() + ' · Needs you still comes through'">
            <kj-toggle appearance="switch" size="sm" ariaLabel="Quiet hours" [pressed]="quiet()" (pressedChange)="setNotify(QUIET_KEY, $event)" />
          </orr-row>
          @if (quiet()) { <ng-container [ngTemplateOutlet]="quietTimes" /> }
        </orr-set-group>
        <orr-set-group heading="Theme">
          <div class="p-seg"><orr-seg label="Theme" block size="tap" [options]="themeOptions" [value]="theme.pref()" (valueChange)="theme.set($any($event))" /></div>
        </orr-set-group>
        <orr-set-group heading="Instances &amp; billing">
          @for (m of instances(); track m.id) {
            <orr-row [label]="m.name"><orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" /><span class="mono small ink2">{{ m.price }}</span></orr-row>
          }
          <orr-row [label]="nextInvoice()"><span class="mono ink">{{ monthlyLabel() }}</span></orr-row>
        </orr-set-group>
        <orr-set-group heading="This device">
          <orr-row label="Relay"><span class="mono small ink2 trunc">{{ relayHost() }}</span></orr-row>
          <orr-row label="Encryption"><span class="ink2">{{ secure() ? 'TLS to the relay' : 'no TLS (local)' }}</span></orr-row>
          <orr-row label="Signed in"><span class="ink2 trunc">{{ signedInAs() }}</span></orr-row>
          <div class="p-pad"><button type="button" (click)="signOut()" class="o-btn o-btn--destructive o-btn--tap o-btn--block">Sign out of this device</button></div>
        </orr-set-group>
        <orr-set-group heading="Account">
          <orr-row label="Legal"><span class="legal-links"><a href="/legal/terms">Terms</a><a href="/legal/privacy">Privacy</a><a href="/legal/refunds">Refunds</a></span></orr-row>
          <orr-row label="Close account" hint="Destroys your instances, stops billing, deletes your data">
            <kj-button kjVariant="destructive" (click)="openClose()">Close…</kj-button>
          </orr-row>
        </orr-set-group>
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
          <orr-set-group heading="Instances &amp; billing">
            @if (store.billing()?.status === 'past_due') {
              <div class="err-line" role="alert">The last invoice was not paid. Update your card so your instances keep running.</div>
            }
            @for (m of instances(); track m.id) {
              <orr-row [label]="m.name"><orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" /><span class="muted">{{ m.size }}</span><span class="mono ink2">{{ m.price }}</span></orr-row>
            } @empty {
              <orr-empty line>No instances. Your own computers are free.</orr-empty>
            }
            <orr-row label="Card on file" [hint]="cardLine()">
              @if (store.billing()?.card; as c) {
                <span class="muted small mono">exp {{ c.exp_month }}/{{ c.exp_year }}</span>
                <kj-button kjVariant="ghost" [kjLoading]="cardBusy()" (click)="addCard()">Replace</kj-button>
              } @else if (store.billing()?.provider !== 'mock' || cardRequired()) {
                <kj-button kjVariant="outline" [kjLoading]="cardBusy()" (click)="addCard()">Add a card</kj-button>
              }
            </orr-row>
            <orr-row label="Show prices in" [hint]="pricesNote()">
              <div class="currency-select">
                <kj-select aria-label="Display currency" [value]="store.displayCurrency()" (valueChange)="setCurrency($any($event))">
                  @for (c of currencies(); track c) { <kj-option [value]="c" [kjLabel]="c">{{ c }}</kj-option> }
                </kj-select>
              </div>
            </orr-row>
            <orr-row [label]="nextInvoice()">
              <span class="mono accent w500">{{ monthlyLabel() }}</span>
              <kj-button kjVariant="outline" (click)="go('/add')"><orr-icon name="plus" size="sm" />Create an instance</kj-button>
            </orr-row>
          </orr-set-group>
        </section>

        <section class="cw-card set-card" aria-label="Relay">
          <orr-set-group heading="Relay">
            <orr-row [label]="relayHost()">
              <span orrRowHint class="o-set-row__hint">The relay carries one thing: each session's live stream, so every screen you open sees the same session. Configuration and keys go straight to your machines, never through it. Machines join it with <code>orrery node join {{ relayHost() }}</code>.</span>
              <orr-dot [state]="dot(store.reachable() ? 'online' : 'offline')" [pulse]="pulses(store.reachable() ? 'online' : 'offline')" /><span class="mono small muted">{{ secure() ? 'TLS' : 'no TLS' }}@if (store.version(); as v) { · {{ v }}}</span>
            </orr-row>
          </orr-set-group>
        </section>

        <section class="cw-card set-card" id="notifications" aria-label="Notifications">
          <orr-set-group heading="Notifications · phone and browser">
            <orr-row label="This browser" [hint]="pushLine()">
              @if (pwa.push() === 'on') {
                <kj-button kjVariant="ghost" (click)="pwa.disable()">Turn off</kj-button>
              } @else if (pwa.push() === 'off' || pwa.push() === 'busy') {
                <kj-button kjVariant="default" [kjLoading]="pwa.push() === 'busy'" (click)="pwa.enable()"><orr-icon name="bell" size="sm" />Turn on</kj-button>
              }
            </orr-row>
            @if (pwa.canInstall()) {
              <orr-row label="Install the app" hint="Opens in its own window; on a phone, pushes reach the lock screen.">
                <kj-button kjVariant="outline" (click)="install()">Install</kj-button>
              </orr-row>
            } @else if (pwa.iosInstall()) {
              <orr-row label="Install the app" [hint]="IOS_STEPS" />
            }
            @for (n of notif(); track n.id) {
              <orr-row [label]="n.label" [config]="n.key">
                <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" />
              </orr-row>
            }
            <orr-row label="Quiet hours" [hint]="quietLine() + ' · “Needs you” still comes through'">
              <kj-toggle appearance="switch" size="sm" ariaLabel="Quiet hours" [pressed]="quiet()" (pressedChange)="setNotify(QUIET_KEY, $event)" />
            </orr-row>
            @if (quiet()) { <ng-container [ngTemplateOutlet]="quietTimes" /> }
          </orr-set-group>
        </section>

        <section class="cw-card set-card" id="sign-in" aria-label="Sign-in and paired screens">
          <orr-set-group heading="Sign-in &amp; paired screens">
            <orr-row [label]="signedInAs()"><orr-icon name="user" size="md" color="var(--ink-3)" /><span class="faint">magic link · passkeys soon</span></orr-row>
            @for (t of screens(); track t.id) {
              <orr-row [label]="t.title" [hint]="t.sub">
                <orr-icon [name]="t.icon" size="md" color="var(--ink-3)" />
                @if (t.current) {
                  <kj-button kjVariant="ghost" (click)="signOut()">Sign out</kj-button>
                } @else {
                  <kj-button kjVariant="ghost" (click)="revoke(t.id, t.title)">Revoke</kj-button>
                }
              </orr-row>
            }
          </orr-set-group>
        </section>

        <section class="cw-card set-card" id="ssh" aria-label="SSH keys">
          <orr-set-group heading="SSH keys · your instances">
            @for (k of store.sshKeys(); track k.id) {
              <orr-row [label]="k.name" [hint]="k.fingerprint">
                <orr-icon name="key" size="md" color="var(--ink-3)" />
                <kj-button kjVariant="ghost" (click)="removeKey(k.id, k.name)">Remove</kj-button>
              </orr-row>
            } @empty {
              <orr-empty line>No keys. Instances accept no SSH at all until you add one and pick it on the instance.</orr-empty>
            }
            <orr-row wide label="Add a public key" hint="Keys only, no passwords. Removing one takes it off every instance.">
              <div class="key-add">
                <kj-textarea id="ssh-new" aria-label="Add a public key" class="mono" [kjRows]="2" kjResize="none" kjPlaceholder="ssh-ed25519 AAAA… you@laptop" [kjValue]="newKey()" (input)="newKey.set($any($event.target).value)" />
                <div><kj-button kjVariant="outline" [kjDisabled]="!newKey().trim()" [kjLoading]="keyBusy()" (click)="addKey()"><orr-icon name="plus" size="sm" />Add key</kj-button></div>
              </div>
            </orr-row>
          </orr-set-group>
        </section>

        <section class="cw-card set-card set-wide" id="account" aria-label="Account">
          <orr-set-group heading="Account">
            <orr-row label="Legal">
              <orr-icon name="info" size="md" color="var(--ink-3)" />
              <span class="legal-links"><a href="/legal/terms">Terms of Service</a><a href="/legal/privacy">Privacy notice</a><a href="/legal/refunds">Refund policy</a></span>
            </orr-row>
            <orr-row label="Close account" hint="Destroys your instances, stops billing and deletes your account data. Code on your own computers is untouched.">
              <kj-button kjVariant="destructive" (click)="openClose()">Close account…</kj-button>
            </orr-row>
          </orr-set-group>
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
  protected readonly IOS_STEPS = IOS_STEPS;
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
  protected readonly cardLine = computed(() => {
    const c = this.store.billing()?.card;
    if (c) return `${c.brand} •••• ${c.last4}`;
    return this.cardRequired() ? "No card on file: add one before creating an instance" : "No card on file";
  });
  protected readonly pricesNote = computed(() => {
    const c = this.store.displayCurrency();
    return `Each instance is its provider's price plus the Orrery service, billed in EUR${c !== "EUR" ? "; " + c + " figures are estimates at a fixed rate" : ""}. Your own computers are free.`;
  });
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
        return this.pwa.iosInstall() ? "iPhone and iPad send pushes only to the installed app: install it first (iOS 16.4 or later)" : "This browser cannot receive pushes";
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
    // While still signed in: the next person on this phone must not get this account's pushes.
    await this.pwa.disable();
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
