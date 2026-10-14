import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  TemplateRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
  viewChild,
  type AfterViewInit,
} from "@angular/core";
import { NgTemplateOutlet } from "@angular/common";
import { toSignal } from "@angular/core/rxjs-interop";
import { NavigationEnd, Router, RouterLink, RouterOutlet } from "@angular/router";
import { KjButtonComponent, KjToastComponent, KjToastViewportComponent } from "@kouji-ui/components";
import { OrrAvatarComponent, OrrBadgeComponent, OrrDotComponent, OrrIconComponent, OrrMarkComponent, OrrPillComponent, OrrSearchPillComponent } from "@orrery/ui";
import { filter, map } from "rxjs";

import { type DotState, dotPulses, orrDot } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { Connectivity } from "../state/connectivity";
import { LayoutService } from "../state/layout";
import { type ToastData, Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { NewSessionComponent } from "./new-session.component";
import { PaletteComponent } from "./palette.component";

type NavId = "machines" | "sessions" | "extensions" | "settings";

/**
 * The ADE shell in a browser (design/Cloud-03): a 44 px top bar (brand cell,
 * breadcrumb, Ctrl K search, the needs-you pill, the action pills, the
 * account), the 252 px sidebar (nav, Machines with presence, Sessions by repo,
 * Add a machine) and the 24 px status bar (relay, machines online, instances
 * and their monthly total, version).
 */
@Component({
  selector: "cw-shell",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    NgTemplateOutlet,
    RouterOutlet,
    RouterLink,
    KjButtonComponent,
    KjToastViewportComponent,
    KjToastComponent,
    OrrAvatarComponent,
    OrrBadgeComponent,
    OrrDotComponent,
    OrrIconComponent,
    OrrMarkComponent,
    OrrPillComponent,
    OrrSearchPillComponent,
    PaletteComponent,
    NewSessionComponent,
  ],
  host: {
    class: "app",
    "[class.phone]": "layout.phone()",
    "[class.o-app]": "!layout.phone()",
    "(document:keydown)": "onKey($event)",
  },
  template: `
    <ng-template #offlineTpl>
      @if (net.notice(); as n) {
        <div class="o-banner o-banner--attn offline-note" role="status" aria-live="polite">
          <orr-icon name="alert" size="sm" />
          <div class="o-banner__body">
            <b>{{ n.title }}</b>
            <span>
              @if (n.asOf) { Showing your sessions as of {{ n.asOf }}. } @else { Your sessions show once Orrery Cloud answers. }
              Sending messages and answering consent prompts need a connection. This reconnects on its own.
            </span>
          </div>
        </div>
      }
    </ng-template>
    @if (layout.phone()) {
      @if (booting()) {
        <button type="button" class="boot" aria-label="Skip" (click)="skipBoot()">
          <orr-mark [size]="132" />
          <div class="boot-word"><span class="o">O</span>rrery</div>
          <div class="boot-bar" role="progressbar" aria-label="Loading" aria-valuemin="0" aria-valuemax="100" [attr.aria-valuenow]="bootPercent()"><span [style.width.%]="bootPercent()"></span></div>
          <div class="boot-stage">{{ bootStage() }}</div>
          <div class="boot-skip">Tap to skip</div>
        </button>
      }
      <header class="p-head">
        @if (phoneHead().back; as back) {
          <a class="p-icon" [routerLink]="back" aria-label="Back"><orr-icon name="chevron-left" size="lg" /></a>
        } @else {
          <span class="p-mark"><orr-mark [size]="26" plate /></span>
        }
        <div class="p-title"><h1>{{ phoneHead().title }}</h1><span>{{ phoneHead().sub }}</span></div>
        @if (phoneHead().state; as st) {
          <span class="p-state" [attr.data-state]="st"><orr-dot [state]="dot(st)" [pulse]="pulses(st)" />{{ phoneHead().label }}</span>
        }
        @if (phoneHead().info) {
          <button type="button" class="p-icon" aria-label="Session details" (click)="ui.sessionInfo.set(true)"><orr-icon name="layers" size="lg" /></button>
        } @else if (!phoneHead().back) {
          <a class="p-icon" routerLink="/settings" [attr.aria-label]="'Account: ' + accountName()"><orr-avatar [name]="avatarName()" [tone]="1" size="lg" /></a>
        }
      </header>
      <main class="app-main phone-main" id="main"><ng-container [ngTemplateOutlet]="offlineTpl" /><router-outlet /></main>
      @if (!phoneHead().info) {
        <nav class="o-tabbar tabbar" aria-label="Sections">
          <a class="o-tabbar__item" routerLink="/sessions" [attr.aria-selected]="nav() === 'sessions'" [attr.aria-current]="nav() === 'sessions' ? 'page' : null"><span class="o-tabbar__ico"><orr-icon name="menu" size="lg" /></span><span class="o-tabbar__label">Sessions</span></a>
          <a class="o-tabbar__item" routerLink="/machines" [attr.aria-selected]="nav() === 'machines'" [attr.aria-current]="nav() === 'machines' ? 'page' : null"><span class="o-tabbar__ico"><orr-icon name="monitor" size="lg" /></span><span class="o-tabbar__label">Machines</span></a>
          <a class="o-tabbar__item" routerLink="/settings" [attr.aria-selected]="nav() === 'settings'" [attr.aria-current]="nav() === 'settings' ? 'page' : null"><span class="o-tabbar__ico"><orr-icon name="settings" size="lg" /></span><span class="o-tabbar__label">Settings</span></a>
        </nav>
      }
      @if (push(); as p) {
        <div class="push-banner" role="status">
          <a class="pb-main" [routerLink]="['/sessions', p.machine, p.id]" [queryParams]="{ review: 1 }" (click)="push.set(null)">
            <orr-mark [size]="34" plate />
            <span class="pb-text"><span class="pb-top"><b>Orrery</b><span class="push">now</span></span><span>{{ p.id }} needs you</span><span class="pb-sub">Tap to review</span></span>
          </a>
          <kj-button kjVariant="ghost" kjSize="icon" class="kj-icon" kjAriaLabel="Dismiss" (click)="push.set(null)"><orr-icon name="x" size="sm" /></kj-button>
        </div>
      }
    } @else {
    <header class="o-topbar cw-top">
      <div class="brand">
        <orr-mark [size]="24" plate />
        <span class="word"><span class="o">O</span>rrery</span>
        <span class="sub">Cloud</span>
      </div>
      <nav class="crumbs" aria-label="Breadcrumb">
        <ol>
          @for (c of crumbs(); track $index; let last = $last, first = $first) {
            @if (!first) { <li class="sep" aria-hidden="true">/</li> }
            <li [class.here]="last" [attr.aria-current]="last ? 'page' : null">{{ c }}</li>
          }
        </ol>
      </nav>
      <div class="top-actions">
        <orr-search-pill class="search-pill" label="Search repos, sessions, machines" keys="Ctrl K" (activate)="ui.openPalette()" />
        @if (store.needs().length > 0) {
          <button type="button" class="needs-pill" (click)="openNeeds()"><orr-pill state="waiting">Needs you · {{ store.needs().length }}</orr-pill></button>
        }
        <div class="top-btns" role="group" aria-label="Actions">
          <kj-button kjVariant="outline" (click)="ui.openNewSession()"><orr-icon name="plus" size="sm" /><span class="pill-text">New session</span></kj-button>
          <kj-button kjVariant="ghost" kjSize="icon" class="kj-icon" kjAriaLabel="Notifications" routerLink="/settings" fragment="notifications"><orr-icon name="bell" size="sm" /></kj-button>
          <kj-button kjVariant="ghost" kjSize="icon" class="kj-icon" kjAriaLabel="Settings" routerLink="/settings"><orr-icon name="settings" size="sm" /></kj-button>
        </div>
        <a class="avatar-link" [attr.aria-label]="'Account: ' + accountName()" routerLink="/settings" fragment="sign-in"><orr-avatar [name]="avatarName()" [tone]="1" /></a>
      </div>
    </header>

    <aside class="o-sidebar cw-side" aria-label="Navigation">
        <a class="o-item" routerLink="/machines" [attr.aria-current]="nav() === 'machines' ? 'page' : null"><orr-icon name="monitor" size="sm" /><span class="o-item__text"><span class="o-item__title">Machines</span></span></a>
        <a class="o-item" [routerLink]="sessionsLink()" [attr.aria-current]="nav() === 'sessions' ? 'page' : null"><orr-icon name="menu" size="sm" /><span class="o-item__text"><span class="o-item__title">Sessions</span></span></a>
        <a class="o-item" routerLink="/extensions" [attr.aria-current]="nav() === 'extensions' ? 'page' : null"><orr-icon name="layers" size="sm" /><span class="o-item__text"><span class="o-item__title">Extensions &amp; agents</span></span></a>
        <a class="o-item" routerLink="/settings" [attr.aria-current]="nav() === 'settings' ? 'page' : null"><orr-icon name="settings" size="sm" /><span class="o-item__text"><span class="o-item__title">Settings</span></span></a>

        <div class="side-head"><span class="eyebrow">Machines</span></div>
        @for (m of store.machines(); track m.id) {
          <a class="o-item side-machine" [routerLink]="['/machines', m.id]">
            <orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" />
            <span class="o-item__text"><span class="o-item__title">{{ m.name }}</span></span>
            @if (m.isInstance) { <span class="price">{{ m.price }}</span> }
            @if (m.sessions > 0) { <orr-badge>{{ m.sessions }}</orr-badge> }
            @if (m.presence === 'offline') { <span class="off">offline</span> }
          </a>
        } @empty {
          @if (store.load() === 'ready') { <span class="side-empty">No machines yet.</span> }
        }

        <div class="side-head">
          <span class="eyebrow">Sessions · by repo</span>
          <kj-button class="kj-push" kjVariant="ghost" kjSize="icon" kjAriaLabel="New session" (click)="ui.openNewSession()"><orr-icon name="plus" size="sm" /></kj-button>
        </div>
        @for (r of store.repos(); track r.repo) {
          <div class="repo-head"><orr-icon name="repo" size="xs" />{{ r.repo }}</div>
          @for (x of r.sessions; track x.key) {
            <a class="o-item side-session" [routerLink]="['/sessions', x.machine, x.id]" [attr.aria-current]="activeSession() === x.key ? 'page' : null">
              <orr-dot [state]="dot(x.state)" [pulse]="pulses(x.state)" />
              <span class="o-item__text"><span class="o-item__title">{{ x.id }}</span><span class="o-item__sub">{{ x.machineName }} · {{ x.label }}</span></span>
            </a>
          }
        } @empty {
          @if (store.load() === 'ready') { <span class="side-empty">No sessions yet.</span> }
        }

        <a class="o-item side-add-machine" routerLink="/add"><orr-icon name="plus" size="sm" /><span class="o-item__text"><span class="o-item__title">Add a machine</span></span></a>
    </aside>
    <main class="o-main app-main" id="main">
      <ng-container [ngTemplateOutlet]="offlineTpl" />
      <router-outlet />
    </main>

    <footer class="o-status statusbar">
      <span class="relay"><orr-dot [state]="store.reachable() ? 'online' : 'waiting'" [pulse]="!store.reachable()" />{{ store.reachable() ? 'relay connected' : 'relay unreachable · retrying' }}</span>
      <span class="sep">·</span>
      <span class="mono tnum">{{ store.onlineLabel() }}</span>
      <span class="right">
        <span class="mono">{{ store.instancesLabel() }}</span><span class="sep">·</span> billed monthly
        @if (store.version(); as v) { <span class="sep">·</span> <span class="mono">orrery {{ v }}</span> }
      </span>
    </footer>
    }

    <cw-palette />
    <cw-new-session />

    <ng-template #toastTpl let-ctx>
      <kj-toast [variant]="ctx.variant" [id]="ctx.id">
        <span class="cw-toast" role="status" [attr.data-tone]="toneOf(ctx.data)">
          <orr-icon [name]="toneOf(ctx.data) === 'error' ? 'x-circle' : 'check-circle'" size="sm" [color]="toneOf(ctx.data) === 'error' ? 'var(--sem-del)' : 'var(--sem-add)'" />{{ ctx.message }}
        </span>
      </kj-toast>
    </ng-template>
    <kj-toast-viewport />
  `,
})
export class ShellComponent implements AfterViewInit {
  protected readonly store = inject(CloudStore);
  protected readonly net = inject(Connectivity);
  protected readonly ui = inject(UiStore);
  protected readonly layout = inject(LayoutService);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  private readonly toastTpl = viewChild.required<TemplateRef<unknown>>("toastTpl");

  private readonly url = toSignal(
    this.router.events.pipe(
      filter((e): e is NavigationEnd => e instanceof NavigationEnd),
      map((e) => e.urlAfterRedirects),
    ),
    { initialValue: this.router.url },
  );

  protected readonly nav = computed<NavId>(() => {
    const u = this.url();
    if (u.startsWith("/sessions")) return "sessions";
    if (u.startsWith("/extensions")) return "extensions";
    if (u.startsWith("/settings")) return "settings";
    return "machines";
  });

  protected readonly activeSession = computed(() => {
    const m = /^\/sessions\/([^/?#]+)\/([^/?#]+)/.exec(this.url());
    return m ? `${decodeURIComponent(m[1]!)}/${decodeURIComponent(m[2]!)}` : null;
  });

  protected readonly sessionsLink = computed(() => {
    const first = this.store.sessions()[0];
    return first ? ["/sessions", first.machine, first.id] : ["/sessions"];
  });

  protected readonly crumbs = computed(() => {
    const c = this.ui.crumbs();
    return c.length > 0 ? c : ["Machines"];
  });

  protected readonly accountName = computed(() => {
    const a = this.store.me()?.account;
    return a?.name ?? a?.github_login ?? a?.email ?? "you";
  });

  protected readonly initials = computed(() => initialsOf(this.accountName()));
  /** `orr-avatar` draws the first letters of a name's first two words: the account's initials, spaced. */
  protected readonly avatarName = computed(() => this.initials().split("").join(" "));
  protected readonly dot = orrDot;
  protected readonly pulses = dotPulses;

  // ── phone ────────────────────────────────────────────────────────────
  private readonly skipped = signal(false);
  private readonly bootMin = signal(true);
  /** The boot screen (design/PhoneApp-01): until the first load lands, at least 1.2 s; a tap skips it. */
  protected readonly booting = computed(() => !this.skipped() && (this.bootMin() || this.store.load() === "idle" || this.store.load() === "loading"));
  protected readonly bootIndex = computed(() => {
    if (this.store.load() === "ready" || this.store.load() === "failed") return this.bootMin() ? 3 : 4;
    if (this.store.me()) return 2;
    return 0;
  });
  protected readonly bootStage = computed(
    () => ["Connecting to the relay", "Verifying this device", "Opening the session stream", `Loading ${this.store.sessions().length} sessions`, "Ready"][this.bootIndex()]!,
  );
  protected readonly bootPercent = computed(() => Math.round(((this.bootIndex() + 1) / 5) * 100));
  /** The in-app push banner (design/PhoneApp-03): a session started needing you. */
  protected readonly push = signal<{ machine: string; id: string } | null>(null);

  protected readonly phoneHead = computed<{ title: string; sub: string; back?: string[]; state?: DotState; label?: string; info?: boolean }>(() => {
    const u = this.url().split("?")[0]!;
    const s = this.ui.phoneSession();
    if (u.startsWith("/sessions/") && s) return { title: s.id, sub: s.sub, back: ["/sessions"], state: s.state, label: s.label, info: true };
    const m = /^\/machines\/([^/]+)/.exec(u);
    if (m) {
      const id = decodeURIComponent(m[1]!);
      const mv = this.store.machines().find((x) => x.id === id);
      return { title: mv?.name ?? id, sub: mv ? `${mv.os} · ${mv.where}` : "", back: ["/machines"], state: mv?.presence, label: mv?.stateLabel };
    }
    if (u.startsWith("/machines")) return { title: "Machines", sub: this.store.onlineLabel() };
    if (u.startsWith("/settings")) return { title: "Settings", sub: this.accountName() };
    if (u.startsWith("/sessions")) return { title: "Sessions", sub: this.store.onlineLabel() };
    const c = this.crumbs();
    return { title: c[c.length - 1] ?? "Orrery", sub: c.length > 1 ? c[0]! : "", back: ["/sessions"] };
  });

  protected skipBoot(): void {
    this.skipped.set(true);
  }

  constructor() {
    setTimeout(() => this.bootMin.set(false), 1200);
    let seen: Set<string> | null = null;
    effect(() => {
      const needs = this.store.needs();
      const ready = this.store.load() === "ready";
      untracked(() => {
        if (!ready) return;
        if (seen && this.layout.phone()) {
          const fresh = needs.find((n) => !seen!.has(n.key));
          if (fresh && this.activeSession() !== fresh.key) this.push.set({ machine: fresh.machine, id: fresh.id });
        }
        seen = new Set(needs.map((n) => n.key));
      });
    });
    void this.store.start(inject(DestroyRef));
  }

  ngAfterViewInit(): void {
    this.toasts.register(this.toastTpl());
  }

  protected toneOf(data: unknown): string {
    return (data as ToastData | undefined)?.tone ?? "ok";
  }

  protected openNeeds(): void {
    const s = this.store.needs()[0];
    if (s) void this.router.navigate(["/sessions", s.machine, s.id]);
  }

  protected onKey(e: KeyboardEvent): void {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (this.ui.paletteOpen()) this.ui.closePalette();
      else this.ui.openPalette();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "n") {
      // Chrome keeps Ctrl N for a new window; where the browser lets it through, it opens the dialog.
      e.preventDefault();
      this.ui.openNewSession();
    }
  }
}

export function initialsOf(name: string): string {
  const parts = name
    .replace(/@.*/, "")
    .split(/[\s._-]+/)
    .filter(Boolean);
  const letters = parts.length >= 2 ? parts[0]![0]! + parts[1]![0]! : (parts[0] ?? "?").slice(0, 2);
  return letters.toUpperCase();
}
