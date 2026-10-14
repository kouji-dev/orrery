import { BadgeTone, OrrBadgeComponent, OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, DestroyRef, effect, inject } from "@angular/core";
import { SettingsStore } from "../settings/settings.store";
import { VersionService } from "../shared/version.service";
import { ChangelogService, ChangelogCommit } from "../updater/changelog.service";
import { RELEASES_URL } from "../shared/links";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";

/**
 * In-app "What's new" digest. Shows EVERY release strictly newer than the user's
 * build (newest first) so they catch up on everything since their version — not
 * just the latest tag — sourced from the single-source landing/changelog.json
 * via {@link ChangelogService}. Opened from Settings ("Read release notes"), the
 * update toast, and the version chips in the top bar / status bar.
 *
 * "View full changelog" opens the GitHub releases page in the browser (window.open
 * is blocked inside the Tauri webview). Falls back to that link if the fetch fails.
 */
@Component({
  selector: "app-whats-new-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrBadgeComponent, OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent, KjSkeletonComponent],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "What's new" },
  template: `
    @if (store.whatsNewOpen()) {
      <orr-dialog-shell heading="What's new in Orrery" [sub]="sub()" icon="sparkle" size="md" (closed)="store.closeWhatsNew()">
        <div class="wn-verline">
          <span class="wn-ver tnum">{{ headTag() }}</span>
          <orr-badge tone="attn">{{ channel() }}</orr-badge>
          <span class="o-hint">from v{{ store.digestFrom() || version.version() || '—' }}{{ fromSuffix() }}</span>
        </div>

        @if (changelog.loading() && !releases().length) {
          <div class="wn-state" aria-label="Loading changelog"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="4" /></div>
        } @else if (!releases().length) {
          <div class="wn-state">
            Couldn't load the changelog{{ changelog.error() ? ' — check your connection' : '' }}.
            Open the full changelog for the complete release history.
          </div>
        } @else {
          @for (rel of releases(); track rel.tag) {
            <section class="wn-rel">
              <div class="wn-rel-head">
                <span class="wn-rel-tag tnum">{{ rel.tag }}</span>
                @if (rel.channel) { <orr-badge tone="attn">{{ rel.channel === 'beta' ? 'BETA' : rel.channel === 'stable' ? 'STABLE' : 'DEV' }}</orr-badge> }
                @if (rel.date) { <span class="wn-rel-date">{{ rel.date }}</span> }
              </div>
              @if (rel.summary) { <p class="wn-rel-sum">{{ rel.summary }}</p> }
              @for (c of sorted(rel.commits); track $index) {
                <div class="wn-commit">
                  <orr-badge class="wn-type" [tone]="typeTone(c.type)" square>{{ c.type }}</orr-badge>
                  <span class="wn-msg">
                    @if (c.scope) { <span class="scope">{{ c.scope }}: </span> }{{ c.msg }}
                    @if (c.by) { <span class="by">{{ c.by }}</span> }
                  </span>
                </div>
              }
            </section>
          }
        }

        <span orrDialogFoot class="wn-link">
          <kj-button kjVariant="ghost" kjSize="xs" (click)="openChangelog()">
            <orr-icon name="file" size="sm" />View full changelog<orr-icon name="ext" size="sm" />
          </kj-button>
        </span>
        <kj-button orrDialogFoot kjVariant="default" (click)="store.closeWhatsNew()"><orr-icon name="check" size="sm" />Continue</kj-button>
      </orr-dialog-shell>
    }
  `,
  styles: [
    `
      .wn-verline { display: flex; align-items: center; gap: var(--sp-3); flex-wrap: wrap; }
      .wn-ver { font-family: var(--font-disp); font-weight: var(--fw-medium); font-size: var(--fs-md); color: var(--ui-ink); }
      .wn-state { font-size: var(--fs-meta); color: var(--ink-4); line-height: 1.6; }
      .wn-rel + .wn-rel { border-top: 1px solid var(--hair); }
      .wn-rel-head {
        position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: var(--sp-3); flex-wrap: wrap;
        padding: var(--sp-5) 0 var(--sp-3); background: linear-gradient(var(--panel) 78%, transparent);
      }
      .wn-rel-tag { font: var(--fw-strong) var(--fs-md) / 1.2 var(--font-disp); color: var(--ink); }
      .wn-rel-date { color: var(--ink-4); margin-left: auto; font-size: var(--fs-meta); }
      .wn-rel-sum { margin: 0; line-height: 1.55; color: var(--ink-2); padding: 0 0 var(--sp-3); }
      .wn-commit {
        display: grid; grid-template-columns: auto 1fr; gap: var(--sp-4); align-items: baseline;
        padding: var(--sp-3) 0; border-bottom: 1px solid color-mix(in oklch, var(--hair), transparent 35%);
      }
      .wn-commit:last-child { border-bottom: none; }
      .wn-type { align-self: start; text-transform: uppercase; }
      .wn-msg { line-height: 1.5; color: var(--ink); }
      .wn-msg .scope { color: var(--ui-ink); }
      .wn-msg .by { color: var(--ink-4); margin-left: var(--sp-3); }
      .wn-link { margin-right: auto; }
    `,
  ],
})
export class WhatsNewModalComponent {
  readonly store = inject(SettingsStore);
  readonly version = inject(VersionService);
  readonly changelog = inject(ChangelogService);

  // features first within a release
  private static readonly ORDER: Record<string, number> = { feat: 0, fix: 1, perf: 2, refactor: 3, chore: 4 };
  private static readonly KNOWN = new Set(["feat", "fix", "perf", "refactor", "chore"]);

  /** Releases the user hasn't seen — everything newer than their build. */
  readonly releases = computed(() => {
    const from = this.store.digestFrom();
    return from ? this.changelog.between(from, this.version.version()) : this.changelog.since(this.version.version());
  });
  readonly headTag = computed(() => this.releases()[0]?.tag ?? `v${this.version.version() || "—"}`);
  readonly channel = computed(() => {
    const ch = this.releases()[0]?.channel ?? this.store.settings().channel;
    return ch === "beta" ? "BETA" : ch === "stable" ? "STABLE" : "DEV";
  });
  readonly fromSuffix = computed(() => {
    const n = this.releases().length;
    if (n > 1) return ` · ${n} releases`;
    const d = this.releases()[0]?.date;
    return d ? ` · ${d}` : "";
  });

  constructor() {
    // Esc / outside-click close the overlay, not the store — clear the flag on
    // teardown so the two can never drift.
    inject(DestroyRef).onDestroy(() => this.store.closeWhatsNew());
    // Load the changelog the first time the dialog opens (cached afterwards).
    effect(() => {
      if (this.store.whatsNewOpen()) void this.changelog.load();
    });
  }

  /** Features-first ordering within a release. */
  sorted(commits: ChangelogCommit[]): ChangelogCommit[] {
    return [...(commits ?? [])].sort(
      (a, b) => (WhatsNewModalComponent.ORDER[a.type] ?? 9) - (WhatsNewModalComponent.ORDER[b.type] ?? 9),
    );
  }

  /** Known conventional types get their own badge tone; anything else is neutral. */
  typeClass(type: string): string {
    return WhatsNewModalComponent.KNOWN.has(type) ? type : "";
  }
  typeTone(type: string): BadgeTone {
    return ({ feat: "change", fix: "add", perf: "live", refactor: "accent" } as Record<string, BadgeTone>)[type] ?? "neutral";
  }

  /** Head sub-title: what this digest is ("Updated" after a relaunch, "Update
   *  available" while one waits, plain "What's new" otherwise). */
  readonly sub = computed(() => (this.store.digestFrom() ? "Updated" : this.store.updateKnown() ? "Update available" : "Release notes"));

  /** Open the full changelog in the user's browser (window.open is blocked in
   *  the Tauri webview, so route through the opener plugin). */
  openChangelog(): void {
    import("@tauri-apps/plugin-opener")
      .then((m) => m.openUrl(RELEASES_URL))
      .catch(() => window.open(RELEASES_URL, "_blank"));
  }
}
