import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { Router } from "@angular/router";
import { KjButtonComponent, KjTabComponent, KjTabListComponent, KjTabsComponent, KjToggleComponent } from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";

import { CloudApi, errorText } from "../api/cloud-api";
import type { Token } from "../api/types";
import { NOTIFY } from "../lib/catalog";
import { boolKey, keyMap } from "../lib/config";
import { ago, monthly, shortDate } from "../lib/format";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { type ThemePref, ThemeService } from "../state/theme";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { DotComponent } from "../ui/dot.component";

/** The quiet-hours key the phone's toggle writes (design/PhoneApp-14). */
export const QUIET_KEY = "notify.quiet";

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

/**
 * Settings (design/CloudApp-13; on the phone, design/PhoneApp-14): instances
 * and billing, the relay, notifications, and the screens signed in.
 */
@Component({
  selector: "cw-settings-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, KjToggleComponent, KjTabsComponent, KjTabListComponent, KjTabComponent, KjIconDirective, DotComponent],
  host: { class: "page" },
  template: `
    @if (layout.phone()) {
      <div class="cw-scroll phone-list">
        <div class="p-eyebrow">Notify me when</div>
        @for (n of notif(); track n.id) {
          <div class="p-row"><span class="grow">{{ n.label }}</span>
            <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" /></div>
        }
        <div class="p-row tall"><span class="grow col"><span>Quiet hours</span><span class="p-sub">22:00 – 08:00 · Needs you still comes through</span></span>
          <kj-toggle appearance="switch" size="sm" ariaLabel="Quiet hours" [pressed]="quiet()" (pressedChange)="setNotify(QUIET, $event)" /></div>
        <div class="p-eyebrow">Theme</div>
        <kj-tabs variant="pills" class="seg p-seg" [value]="theme.pref()" (valueChange)="theme.set($any($event))">
          <kj-tab-list aria-label="Theme">
            @for (t of themes; track t.id) { <kj-tab [value]="t.id">{{ t.label }}</kj-tab> }
          </kj-tab-list>
        </kj-tabs>
        <div class="p-eyebrow">Instances &amp; billing</div>
        @for (m of instances(); track m.id) {
          <div class="p-row"><cw-dot [state]="m.presence" /><span class="w500">{{ m.name }}</span><span class="push mono accent small">{{ m.price }}</span></div>
        }
        <div class="p-row small muted"><span>{{ nextInvoice() }}</span><span class="push mono ink">{{ monthlyLabel() }}</span></div>
        <div class="p-eyebrow">This device</div>
        <div class="p-row"><span class="muted">Relay</span><span class="push mono small ink2">{{ relayHost }}</span></div>
        <div class="p-row"><span class="muted">Encryption</span><span class="push ink2">TLS to the relay</span></div>
        <div class="p-row"><span class="muted">Signed in</span><span class="push ink2">{{ signedInAs() }}</span></div>
        <div class="p-pad"><kj-button kjVariant="danger-soft" class="full big" (click)="signOut()">Sign out of this device</kj-button></div>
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
          @for (m of instances(); track m.id) {
            <div class="set-row"><cw-dot [state]="m.presence" /><span class="w500">{{ m.name }}</span><span class="muted">{{ m.size }}</span><span class="push mono ink2">{{ m.price }}</span></div>
          } @empty {
            <div class="set-row muted">No instances. Your own computers are free.</div>
          }
          <div class="set-line muted">
            <span>{{ nextInvoice() }}</span>
            <kj-button kjVariant="outline" class="push" (click)="go('/add')"><i kjIcon="plus" class="ico-13"></i>Create an instance</kj-button>
          </div>
          <span class="small faint">Each instance is its provider's price plus the Orrery service. Your own computers are free.</span>
        </section>

        <section class="cw-card set-card" aria-label="Relay">
          <span class="eyebrow small">Relay</span>
          <div class="set-relay"><span class="sdot" [class.down]="!store.reachable()"></span><b class="w500">{{ relayHost }}</b><span class="push mono small muted">{{ secure ? 'TLS' : 'no TLS' }}@if (store.version(); as v) { · {{ v }}}</span></div>
          <p class="muted lh">The relay carries one thing: each session's live stream, so every screen you open sees the same session. Configuration and keys go straight to your machines, never through it.</p>
        </section>

        <section class="cw-card set-card tight" id="notifications" aria-label="Notifications">
          <span class="eyebrow small">Notifications · phone and browser</span>
          @for (n of notif(); track n.id) {
            <div class="set-row tall">
              <div class="col grow"><span>{{ n.label }}</span><span class="mono small faint">{{ n.key }}</span></div>
              <kj-toggle appearance="switch" size="sm" [ariaLabel]="n.label" [pressed]="n.on" (pressedChange)="setNotify(n.key, $event)" />
            </div>
          }
        </section>

        <section class="cw-card set-card tight" id="sign-in" aria-label="Sign-in and paired screens">
          <span class="eyebrow small">Sign-in &amp; paired screens</span>
          <div class="set-row"><i kjIcon="user" class="ico-15 muted"></i><span>{{ signedInAs() }}</span><span class="push faint">magic link · passkeys soon</span></div>
          @for (t of screens(); track t.id) {
            <div class="set-row">
              <i [kjIcon]="t.icon" class="ico-15 muted"></i>
              <div class="col grow"><span>{{ t.title }}</span><span class="small muted">{{ t.sub }}</span></div>
              @if (t.current) {
                <kj-button kjVariant="quiet" (click)="signOut()">Sign out</kj-button>
              } @else {
                <kj-button kjVariant="quiet" (click)="revoke(t.id, t.title)">Revoke</kj-button>
              }
            </div>
          }
        </section>
      </div>
    }
  `,
})
export class SettingsPage {
  protected readonly store = inject(CloudStore);
  protected readonly layout = inject(LayoutService);
  protected readonly theme = inject(ThemeService);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  protected readonly QUIET = QUIET_KEY;
  protected readonly themes: { id: ThemePref; label: string }[] = [
    { id: "graphite", label: "Graphite" },
    { id: "paper", label: "Paper" },
    { id: "system", label: "System" },
  ];
  protected readonly relayHost = typeof location === "undefined" ? "" : location.host;
  protected readonly secure = typeof location !== "undefined" && location.protocol === "https:";

  /** Optimistic values while a write is in flight. */
  private readonly overrides = signal<Record<string, boolean>>({});
  private readonly user = computed(() => keyMap(this.store.userConfig()));
  protected readonly notif = computed(() =>
    NOTIFY.map((n) => ({ ...n, on: this.overrides()[n.key] ?? boolKey(this.user(), n.key, n.fallback) })),
  );
  protected readonly quiet = computed(() => this.overrides()[QUIET_KEY] ?? boolKey(this.user(), QUIET_KEY, false));
  protected readonly instances = computed(() => this.store.machines().filter((m) => m.isInstance));
  protected readonly monthlyLabel = computed(() => {
    const b = this.store.billing();
    if (b) return monthly(b.total_cents, b.currency);
    const inst = this.instances();
    return monthly(inst.reduce((n, m) => n + m.monthlyCents, 0), inst[0]?.currency ?? "EUR");
  });
  protected readonly nextInvoice = computed(() => {
    const d = this.store.billing()?.next_invoice_date;
    return d ? `Next invoice ${shortDate(d)}` : "Next invoice on the 1st";
  });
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

  constructor() {
    inject(UiStore).crumbs.set(["Settings"]);
    void this.store.refreshBilling().catch(() => undefined);
    void this.store.refreshTokens().catch(() => undefined);
  }

  protected go(path: string): void {
    void this.router.navigateByUrl(path);
  }

  async setNotify(key: string, on: boolean): Promise<void> {
    this.overrides.update((o) => ({ ...o, [key]: on }));
    try {
      this.store.setUserConfig(await this.api.putUserKey(key, on));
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

  async revoke(id: string, title: string): Promise<void> {
    try {
      await this.api.revokeToken(id);
      await this.store.refreshTokens();
      this.toasts.ok(`${title} signed out`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  async signOut(): Promise<void> {
    try {
      await this.api.logout();
    } catch {
      /* the cookie may already be gone */
    }
    this.store.stop();
    this.store.me.set(null);
    await this.router.navigateByUrl("/sign-in");
  }
}
