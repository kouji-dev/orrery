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
import {
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertTitleComponent,
  KjAvatarComponent,
  KjBreadcrumbComponent,
  KjBreadcrumbCurrentComponent,
  KjBreadcrumbItemComponent,
  KjBreadcrumbListComponent,
  KjButtonComponent,
  KjProgressBarComponent,
  KjKbdComponent,
  KjToastComponent,
  KjToastViewportComponent,
} from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";
import { filter, map } from "rxjs";

import type { DotState } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { Connectivity } from "../state/connectivity";
import { LayoutService } from "../state/layout";
import { type ToastData, Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { DotComponent } from "../ui/dot.component";
import { MarkComponent } from "../ui/mark.component";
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
    KjAlertComponent,
    KjAlertTitleComponent,
    KjAlertDescriptionComponent,
    KjAvatarComponent,
    KjBreadcrumbComponent,
    KjBreadcrumbListComponent,
    KjBreadcrumbItemComponent,
    KjBreadcrumbCurrentComponent,
    KjButtonComponent,
    KjProgressBarComponent,
    KjKbdComponent,
    KjIconDirective,
    KjToastViewportComponent,
    KjToastComponent,
    DotComponent,
    MarkComponent,
    PaletteComponent,
    NewSessionComponent,
  ],
  host: {
    class: "app",
    "[class.phone]": "layout.phone()",
    "(document:keydown)": "onKey($event)",
  },
  template: `
    <ng-template #offlineTpl>
      @if (net.notice(); as n) {
        <kj-alert class="offline-note" kjVariant="warning" kjAlertMode="polite" kjSize="sm">
          <kj-alert-title>{{ n.title }}</kj-alert-title>
          <kj-alert-description>
            @if (n.asOf) { Showing your sessions as of {{ n.asOf }}. } @else { Your sessions show once Orrery Cloud answers. }
            Sending messages and answering consent prompts need a connection. This reconnects on its own.
          </kj-alert-description>
        </kj-alert>
      }
    </ng-template>
    @if (layout.phone()) {
      @if (booting()) {
        <button type="button" class="boot" aria-label="Skip" (click)="skipBoot()">
          <cw-mark [size]="132" [draw]="true" />
          <div class="boot-word"><span class="o">O</span>rrery</div>
          <kj-progress-bar class="boot-bar" [kjValue]="bootPercent()" kjAriaLabel="Loading" />
          <div class="boot-stage">{{ bootStage() }}</div>
          <div class="boot-skip">Tap to skip</div>
        </button>
      }
      <header class="p-head">
        @if (phoneHead().back; as back) {
          <a class="p-icon" [routerLink]="back" aria-label="Back"><i kjIcon="chevron-left" class="ico-20"></i></a>
        } @else {
          <span class="p-mark"><cw-mark [size]="26" /></span>
        }
        <div class="p-title"><h1>{{ phoneHead().title }}</h1><span>{{ phoneHead().sub }}</span></div>
        @if (phoneHead().state; as st) {
          <span class="p-state" [attr.data-state]="st"><cw-dot [state]="st" />{{ phoneHead().label }}</span>
        }
        @if (phoneHead().info) {
          <button type="button" class="p-icon" aria-label="Session details" (click)="ui.sessionInfo.set(true)"><i kjIcon="layers" class="ico-20"></i></button>
        } @else if (!phoneHead().back) {
          <a class="p-icon" routerLink="/settings" [attr.aria-label]="'Account: ' + accountName()"><kj-avatar class="p-avatar" [content]="initials()" /></a>
        }
      </header>
      <main class="app-main phone-main" id="main"><ng-container [ngTemplateOutlet]="offlineTpl" /><router-outlet /></main>
      @if (!phoneHead().info) {
        <nav class="tabbar" aria-label="Sections">
          <a routerLink="/sessions" [class.active]="nav() === 'sessions'" [attr.aria-current]="nav() === 'sessions' ? 'page' : null"><span class="tb-ind"></span><i kjIcon="list" class="ico-20"></i>Sessions</a>
          <a routerLink="/machines" [class.active]="nav() === 'machines'" [attr.aria-current]="nav() === 'machines' ? 'page' : null"><span class="tb-ind"></span><i kjIcon="monitor" class="ico-20"></i>Machines</a>
          <a routerLink="/settings" [class.active]="nav() === 'settings'" [attr.aria-current]="nav() === 'settings' ? 'page' : null"><span class="tb-ind"></span><i kjIcon="gear" class="ico-20"></i>Settings</a>
        </nav>
      }
      @if (push(); as p) {
        <div class="push-banner" role="status">
          <a class="pb-main" [routerLink]="['/sessions', p.machine, p.id]" [queryParams]="{ review: 1 }" (click)="push.set(null)">
            <cw-mark [size]="34" />
            <span class="pb-text"><span class="pb-top"><b>Orrery</b><span class="push">now</span></span><span>{{ p.id }} needs you</span><span class="small muted">Tap to review</span></span>
          </a>
          <button type="button" class="p-icon sm" aria-label="Dismiss" (click)="push.set(null)"><i kjIcon="x" class="ico-15"></i></button>
        </div>
      }
    } @else {
    <header class="topbar">
      <div class="brand">
        <cw-mark [size]="24" />
        <span class="word"><span class="o">O</span>rrery</span>
        <span class="sub">Cloud</span>
      </div>
      <nav kj-breadcrumb class="crumbs" kjAriaLabel="Breadcrumb">
        <ol kj-breadcrumb-list>
          @for (c of crumbs(); track $index; let last = $last) {
            <li kj-breadcrumb-item>@if (last) { <span kj-breadcrumb-current>{{ c }}</span> } @else { <span class="dim">{{ c }}</span> }</li>
          }
        </ol>
      </nav>
      <div class="top-actions">
        <kj-button class="search-pill" kjVariant="field" (click)="ui.openPalette()" kjAriaLabel="Search repos, sessions, machines (Ctrl K)">
          <i kjIcon="search" class="ico-13"></i><span class="search-text">Search repos, sessions, machines</span><kj-kbd kjSize="xs">Ctrl K</kj-kbd>
        </kj-button>
        @if (store.needs().length > 0) {
          <kj-button class="needs-pill" kjVariant="attn" (click)="openNeeds()">
            <span class="attn-dot"></span>Needs you · {{ store.needs().length }}
          </kj-button>
        }
        <div class="action-pill" role="group" aria-label="Actions">
          <kj-button kjVariant="pill" (click)="ui.openNewSession()"><i kjIcon="plus" class="ico-15"></i><span class="pill-text">New session</span></kj-button>
          <kj-button kjVariant="pill" kjAriaLabel="Notifications" routerLink="/settings" fragment="notifications"><i kjIcon="bell" class="ico-15"></i></kj-button>
          <kj-button kjVariant="pill" kjAriaLabel="Settings" routerLink="/settings"><i kjIcon="gear" class="ico-15"></i></kj-button>
        </div>
        <a class="avatar-link" [attr.aria-label]="'Account: ' + accountName()" routerLink="/settings" fragment="sign-in"><kj-avatar class="avatar" [content]="initials()" /></a>
      </div>
    </header>

    <div class="frame">
      <aside class="sidebar" aria-label="Navigation">
        <a class="nav-row" routerLink="/machines" [class.active]="nav() === 'machines'" [attr.aria-current]="nav() === 'machines' ? 'page' : null">
          <span class="ind"></span><i kjIcon="monitor" class="ico-15"></i>Machines
        </a>
        <a class="nav-row" [routerLink]="sessionsLink()" [class.active]="nav() === 'sessions'" [attr.aria-current]="nav() === 'sessions' ? 'page' : null">
          <span class="ind"></span><i kjIcon="list" class="ico-15"></i>Sessions
        </a>
        <a class="nav-row" routerLink="/extensions" [class.active]="nav() === 'extensions'" [attr.aria-current]="nav() === 'extensions' ? 'page' : null">
          <span class="ind"></span><i kjIcon="layers" class="ico-15"></i>Extensions &amp; agents
        </a>
        <a class="nav-row" routerLink="/settings" [class.active]="nav() === 'settings'" [attr.aria-current]="nav() === 'settings' ? 'page' : null">
          <span class="ind"></span><i kjIcon="gear" class="ico-15"></i>Settings
        </a>

        <div class="side-head"><span class="eyebrow">Machines</span></div>
        @for (m of store.machines(); track m.id) {
          <a class="side-machine" [routerLink]="['/machines', m.id]" [class.offline]="m.presence === 'offline'">
            <cw-dot [state]="m.presence" />
            <span class="name trunc">{{ m.name }}</span>
            @if (m.isInstance) { <span class="price mono">{{ m.price }}</span> }
            @if (m.sessions > 0) { <span class="cw-count mono">{{ m.sessions }}</span> }
            @if (m.presence === 'offline') { <span class="off">offline</span> }
          </a>
        } @empty {
          @if (store.load() === 'ready') { <span class="side-empty">No machines yet.</span> }
        }

        <div class="side-head">
          <span class="eyebrow">Sessions · by repo</span>
          <kj-button class="side-add" kjVariant="ghost" kjSize="icon" kjAriaLabel="New session" (click)="ui.openNewSession()"><i kjIcon="plus" class="ico-13"></i></kj-button>
        </div>
        @for (r of store.repos(); track r.repo) {
          <div class="repo-head mono"><i kjIcon="repo" class="ico-12"></i>{{ r.repo }}</div>
          @for (x of r.sessions; track x.key) {
            <a class="side-session" [routerLink]="['/sessions', x.machine, x.id]" [class.active]="activeSession() === x.key">
              <span class="row1"><cw-dot [state]="x.state" />{{ x.id }}</span>
              <span class="row2 mono">{{ x.machineName }} · {{ x.label }}</span>
            </a>
          }
        } @empty {
          @if (store.load() === 'ready') { <span class="side-empty">No sessions yet.</span> }
        }

        <a class="side-add-machine" routerLink="/add"><i kjIcon="plus" class="ico-15"></i>Add a machine</a>
      </aside>
      <main class="app-main" id="main">
        <ng-container [ngTemplateOutlet]="offlineTpl" />
        <router-outlet />
      </main>
    </div>

    <footer class="statusbar">
      <span class="relay" [class.down]="!store.reachable()"><i class="sdot"></i>{{ store.reachable() ? 'relay connected' : 'relay unreachable · retrying' }}</span>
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
          <i [kjIcon]="toneOf(ctx.data) === 'error' ? 'x' : 'check'" class="ico-15 toast-ico"></i>{{ ctx.message }}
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
