import { ChangeDetectionStrategy, Component, DestroyRef, ElementRef, Injector, Input, afterNextRender, computed, effect, inject, signal, untracked, viewChild } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { OrrDotComponent, OrrIconComponent } from "@getorrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import type { SessionLogLine, SessionMetrics } from "../api/types";
import { logTime, mergeLines, metricCells } from "../lib/activity";

/** How often the view asks again while the session runs, and while it does not. */
export const LIVE_POLL_MS = 3000;
export const QUIET_POLL_MS = 15000;

/**
 * The session's activity (platform plan 07: per-session logs and metrics):
 * a strip of what the node counted — turns, tokens, cost, how long, idle,
 * the container's CPU and memory — then the last error and the log tail
 * (node events, setup output, the serve's stderr). Refreshed every 3 s while
 * the session runs, every 15 s otherwise; the log stays where the person
 * scrolled it unless they were at the bottom.
 */
@Component({
  selector: "cw-session-activity",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDotComponent, OrrIconComponent, KjButtonComponent],
  host: { class: "act", role: "region", "aria-label": "Activity" },
  template: `
    <div class="act-head">
      <span class="eyebrow small">Activity</span>
      @if (isLive()) { <span class="act-live"><orr-dot state="running" pulse />live</span> }
      <kj-button class="kj-push" kjVariant="ghost" kjSize="sm" [kjAriaLabel]="open() ? 'Hide the log' : 'Show the log'" [attr.aria-expanded]="open()" (click)="open.set(!open())">
        Log{{ lines().length ? ' · ' + lines().length : '' }}<orr-icon [name]="open() ? 'chevron-up' : 'chevron-down'" size="sm" />
      </kj-button>
    </div>
    @if (cells().length) {
      <dl class="act-cells">
        @for (c of cells(); track c.label) {
          <div class="act-cell"><dt>{{ c.label }}</dt><dd class="mono" [attr.title]="c.title ?? null">{{ c.value }}</dd></div>
        }
      </dl>
    } @else if (loading()) {
      <p class="small faint">Reading what the node counted…</p>
    }
    @if (metrics()?.last_error; as err) {
      <p class="act-error small" role="alert"><span class="eyebrow small">Last error</span>{{ err }}</p>
    }
    @if (open()) {
      <div #log class="act-log mono" role="log" aria-label="Session log" tabindex="0" (scroll)="onScroll()">
        @for (l of lines(); track l.seq) {
          <div class="act-line" [attr.data-level]="l.level"><span class="t">{{ time(l.at) }}</span><span class="s">{{ l.source }}</span><span class="x">{{ l.text }}</span></div>
        } @empty {
          <p class="faint">{{ loading() ? 'Asking the node for its log…' : 'No log lines yet. They appear as the session runs.' }}</p>
        }
      </div>
      @if (problem(); as p) { <p class="small faint act-note">{{ p }}</p> }
    }
  `,
})
export class SessionActivityComponent {
  // Decorator inputs over signals: the specs run under JIT, which cannot see `input()`.
  @Input({ required: true }) set machine(v: string) {
    this.machineId.set(v);
  }
  @Input({ required: true }) set session(v: string) {
    this.sessionId.set(v);
  }
  /** Running or waiting: refresh every 3 s. */
  @Input() set live(v: boolean) {
    this.isLive.set(v);
  }

  private readonly machineId = signal("");
  private readonly sessionId = signal("");
  protected readonly isLive = signal(false);

  private readonly api = inject(CloudApi);
  private readonly injector = inject(Injector);
  private readonly logEl = viewChild<ElementRef<HTMLElement>>("log");

  protected readonly metrics = signal<SessionMetrics | null>(null);
  protected readonly lines = signal<SessionLogLine[]>([]);
  protected readonly loading = signal(true);
  protected readonly open = signal(true);
  protected readonly note = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly cells = computed(() => metricCells(this.metrics()));
  protected readonly problem = computed(() => (this.error() ? `${this.error()} · trying again` : this.note()));

  private timer: ReturnType<typeof setTimeout> | null = null;
  private generation = 0;
  private stick = true;
  private wasLive = false;

  constructor() {
    effect(() => {
      const m = this.machineId();
      const s = this.sessionId();
      if (m && s) untracked(() => this.restart(m, s));
    });
    // Back to live: ask now rather than at the end of a quiet wait.
    effect(() => {
      const live = this.isLive();
      untracked(() => {
        if (live && !this.wasLive && !this.loading()) this.restart(this.machineId(), this.sessionId(), false);
        this.wasLive = live;
      });
    });
    inject(DestroyRef).onDestroy(() => {
      this.generation += 1;
      if (this.timer) clearTimeout(this.timer);
    });
  }

  protected time(at: number): string {
    return logTime(at);
  }

  protected onScroll(): void {
    const el = this.logEl()?.nativeElement;
    if (el) this.stick = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
  }

  private restart(machine: string, session: string, reset = true): void {
    this.generation += 1;
    if (this.timer) clearTimeout(this.timer);
    if (reset) {
      this.metrics.set(null);
      this.lines.set([]);
      this.loading.set(true);
      this.note.set(null);
      this.error.set(null);
      this.stick = true;
    }
    void this.tick(machine, session, this.generation);
  }

  private async tick(machine: string, session: string, gen: number): Promise<void> {
    const since = this.lines().at(-1)?.seq ?? null;
    try {
      const [metrics, logs] = await Promise.all([this.api.sessionMetrics(machine, session), this.api.sessionLogs(machine, session, since)]);
      if (gen !== this.generation) return;
      this.metrics.set(metrics);
      this.lines.set(mergeLines(this.lines(), logs.lines));
      this.note.set(logs.note);
      this.error.set(null);
      // Still asking the node: the next look comes sooner.
      this.schedule(machine, session, gen, logs.refreshing && this.isLive() ? 1500 : undefined);
    } catch (e) {
      if (gen !== this.generation) return;
      this.error.set(errorText(e));
      this.schedule(machine, session, gen);
    } finally {
      if (gen === this.generation) {
        this.loading.set(false);
        this.follow();
      }
    }
  }

  private schedule(machine: string, session: string, gen: number, ms?: number): void {
    if (this.timer) clearTimeout(this.timer);
    const wait = ms ?? (this.isLive() ? LIVE_POLL_MS : QUIET_POLL_MS);
    this.timer = setTimeout(() => void this.tick(machine, session, gen), wait);
  }

  /** Keep the newest line in view, unless the person scrolled up to read. */
  private follow(): void {
    if (!this.stick) return;
    afterNextRender(
      () => {
        const el = this.logEl()?.nativeElement;
        if (el) el.scrollTop = el.scrollHeight;
      },
      { injector: this.injector },
    );
  }
}
