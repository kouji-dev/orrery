/**
 * `/extensions` (element `extensions`, decision 0100 §1, decision 0101 §3) as
 * the chat draws it: the same states, keys and order as ratatui and Ink
 * (`cells-ts/src/el/extensions.ts`, fixture
 * `conformance/design/props/extensions.json`), laid out as a web page (boards
 * ADE-18 §01b, Phone-05 §03). The host formats every row; this draws them and
 * sends the intents back: `filter`, `search`, `retry`, `view`, `choose`,
 * `close` (Esc, through the chat's overlay). Read-only for now: no selection,
 * no acts (plan 43 W3).
 */

import { ChangeDetectionStrategy, Component, computed, effect, input, output, viewChild } from "@angular/core";
import {
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertIconComponent,
  KjButtonComponent,
  KjInputComponent,
  KjSpinnerComponent,
  KjTabComponent,
  KjTabListComponent,
  KjTabsComponent,
} from "@kouji-ui/components";
import type { el } from "@getorrery/cells";

type Row = el.extensions.ExtRowV;
/** The element's props, as cells-ts declares them (one type for every client). */
export type ExtensionsProps = el.extensions.ExtensionsView;

/** The mark in words, for a screen reader and a reader without colour. */
const MARK_WORD: Record<string, string> = { update: "update available", installed: "installed", available: "not installed" };

@Component({
  selector: "orrery-extensions",
  standalone: true,
  imports: [
    KjAlertComponent,
    KjAlertDescriptionComponent,
    KjAlertIconComponent,
    KjButtonComponent,
    KjInputComponent,
    KjSpinnerComponent,
    KjTabComponent,
    KjTabListComponent,
    KjTabsComponent,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "(keydown)": "key($event)", "[attr.data-view]": "shown()" },
  template: `
    @if (p().detail; as d) {
      <section class="ext" aria-label="Extension details">
        <div class="head"><b class="title">{{ d.title }}</b><kj-button kjVariant="ghost" kjSize="sm" kjAriaLabel="Back to the list (Esc)" (click)="send('close', null)">Back</kj-button></div>
        <dl class="facts">
          @for (l of d.lines; track $index) {
            <dt>{{ l[0] }}</dt><dd [class.muted]="l[2] === 'd'">{{ l[1] }}</dd>
          }
        </dl>
        @if (d.failed) {
          <div class="err fix"><span aria-hidden="true">✗</span> <code>orrery ext show {{ d.title }}</code></div>
        }
      </section>
    } @else if (shown() === "processes") {
      <section class="ext" aria-label="Processes">
        <div class="head">
          <b class="title">Processes <span class="muted">{{ procs().length }}</span></b>
          <kj-button kjVariant="ghost" kjSize="sm" kjAriaLabel="Show the extensions (p)" (click)="send('view', null)">Extensions</kj-button>
        </div>
        <div class="rows procs" role="listbox" aria-label="Processes">
          <div class="pr phead" aria-hidden="true"><span>PID</span><span>RUNTIME</span><span>MEM</span><span>CPU</span><span>UP</span><span>EXTENSIONS</span></div>
          @for (r of procs(); track r.pid; let i = $index) {
            <button type="button" role="option" class="row pr" [attr.aria-selected]="i === cursor()" (click)="send('choose', i)">
              <span>{{ r.pid }}</span><span>{{ r.runtime }}</span><span>{{ r.mem }}</span><span>{{ r.cpu }}</span><span>{{ r.up }}</span><span class="hosts">{{ r.hosts }}</span>
            </button>
          } @empty {
            <div class="muted pad">no processes</div>
          }
        </div>
        @if (p().totals) { <div class="totals muted">{{ p().totals }}</div> }
      </section>
    } @else {
      <section class="ext" aria-label="Extensions">
        <div class="head">
          <b class="title">Extensions</b>
          @if (headNote(); as h) { <span class="muted note">{{ h }}</span> }
          <kj-button kjVariant="ghost" kjSize="sm" kjAriaLabel="Show the processes (p)" (click)="send('view', null)">Processes</kj-button>
        </div>
        <div class="bar">
          <kj-tabs variant="pills" [value]="filter()" (valueChange)="send('filter', $event)">
            <kj-tab-list>
              @for (f of filters(); track f.key) {
                <kj-tab [value]="f.key">{{ f.name }} <span class="n">{{ f.n }}</span></kj-tab>
              }
            </kj-tab-list>
          </kj-tabs>
          @if (!searching()) {
            <kj-button kjVariant="ghost" kjSize="sm" kjAriaLabel="Search the list (/)" (click)="send('search', '')">Search</kj-button>
          }
        </div>
        @if (searching()) {
          <div class="search">
            <kj-input #box type="search" size="sm" [value]="p().query ?? ''" placeholder="names, descriptions, authors, tags, kinds" ariaLabel="Search extensions" (input)="typed($event)" />
            <span class="muted">{{ rows().length }} of {{ total() }}</span>
          </div>
        }
        @if (roles().length > 0) {
          <div class="roles" aria-label="Required roles">
            @for (r of roles(); track r.name) {
              @if (r.by !== null) {
                <span class="role"><span class="ok" aria-hidden="true">✓</span> <span class="muted">{{ r.name }}</span> {{ r.by }}</span>
              } @else {
                <span class="role err"><span aria-hidden="true">✗</span> {{ r.name }} none</span>
              }
            }
          </div>
        }
        @if (loading()) {
          <div class="state muted" role="status"><kj-spinner kjSize="sm" kjAriaLabel="Fetching the list" /> fetching the list from orrery-releases · the installed rows work meanwhile</div>
        } @else if (lost()) {
          <kj-alert kjVariant="warning" kjSize="sm" class="state">
            <kj-alert-icon>!</kj-alert-icon>
            <kj-alert-description>
              No list: {{ l().offline ? "offline" : l().failed }}, and no copy cached yet. <code>orrery install &lt;source&gt;</code> needs no list: a git URL, a folder or <code>npm:&lt;package&gt;</code>.
            </kj-alert-description>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Retry the list (r)" (click)="send('retry', null)">Retry</kj-button>
          </kj-alert>
        } @else if (l().offline) {
          <div class="state muted" role="status"><span aria-hidden="true">○</span> offline · showing the list from {{ l().age }} ago · installing and updating need the network</div>
        } @else if (l().failed != null) {
          <kj-alert kjVariant="warning" kjSize="sm" class="state">
            <kj-alert-icon>!</kj-alert-icon>
            <kj-alert-description>The list failed: {{ l().failed }} · showing the copy from {{ l().age }} ago.</kj-alert-description>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Retry the list (r)" (click)="send('retry', null)">Retry</kj-button>
          </kj-alert>
        }
        @for (m of missing(); track m.role) {
          <kj-alert kjVariant="destructive" kjSize="sm" class="state">
            <kj-alert-icon>✗</kj-alert-icon>
            <kj-alert-description>No {{ m.role }} is installed: {{ m.why }}. <code>/ {{ m.role }}</code> finds one; <code>orrery install &lt;id&gt;</code> adds it.</kj-alert-description>
          </kj-alert>
        }
        <div class="rows" role="listbox" aria-label="Extensions">
          @for (r of rows(); track r.id; let i = $index) {
            <button type="button" role="option" class="row" [class.dim]="dim(r)" [attr.aria-selected]="i === cursor()" [attr.data-mark]="r.mark" (click)="send('choose', i)">
              <span class="line">
                <span class="mk" [attr.data-mark]="markOf(r)" role="img" [attr.aria-label]="word(r)" [attr.title]="word(r)">{{ glyph(r) }}</span>
                <span class="name">{{ r.id }}</span>
                @if (r.update != null) { <span class="up">↑ {{ r.update }}</span> }
              </span>
              <span class="sub" [class.err]="r.failed === true">{{ r.subtitle ?? "" }}</span>
            </button>
          } @empty {
            <div class="empty pad">
              @if (searching()) {
                <div>Nothing matches "{{ p().query }}" in names, descriptions, authors, tags or kinds.</div>
                <div class="muted">Esc clears the search. Not in the list? <code>orrery install</code> takes a git URL, a folder or <code>npm:&lt;package&gt;</code>.</div>
              } @else if (filter() === "updates") {
                <div>No updates: every installed extension is on its listed version.</div>
                <div class="muted">Built-ins update with Orrery (<code>/update</code>).</div>
              } @else {
                <div>No extensions in <code>~/.orrery/extensions</code> or <code>.orrery/extensions</code></div>
                <div class="muted"><code>orrery install &lt;source&gt;</code></div>
              }
            </div>
          }
        </div>
        @if (p().totals) { <div class="totals muted">{{ p().totals }}</div> }
      </section>
    }
  `,
  styles: [
    `
      :host { display: block; font-size: 13px; }
      .ext { display: flex; flex-direction: column; gap: 8px; min-width: 0; container-type: inline-size; }
      .muted { color: var(--ink-3); }
      .err { color: var(--sem-del); }
      .ok { color: var(--sem-add); }
      code { font: 12px var(--font-mono); }
      .head { display: flex; align-items: center; gap: 8px; }
      .head .title { font-weight: 500; }
      .head .note { flex: 1 1 auto; font: 12px var(--font-mono); overflow-wrap: anywhere; }
      .head kj-button { margin-left: auto; }
      .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
      .bar .n { color: var(--ink-3); font: 12px var(--font-mono); }
      .search { display: flex; align-items: center; gap: 8px; }
      .search kj-input { flex: 1 1 auto; min-width: 0; }
      .search .muted { font: 12px var(--font-mono); white-space: nowrap; }
      .roles { display: flex; flex-wrap: wrap; gap: 4px 14px; font: 12px var(--font-mono); }
      .state { display: flex; align-items: center; gap: 8px; font-size: 12px; overflow-wrap: anywhere; }
      .rows { display: flex; flex-direction: column; border: 1px solid var(--hair); border-radius: var(--r-md); overflow: hidden; }
      .row { all: unset; box-sizing: border-box; display: flex; flex-direction: column; gap: 2px; padding: 7px 11px; cursor: pointer; border-bottom: 1px solid var(--hair); min-width: 0; }
      .row:last-child { border-bottom: 0; }
      .row:hover, .row:focus-visible, .row[aria-selected="true"] { background: color-mix(in oklch, var(--accent), transparent 88%); }
      .row:focus-visible { box-shadow: inset 0 0 0 2px var(--accent); }
      .line { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
      .mk { width: 12px; flex: none; text-align: center; color: var(--sem-add); }
      .mk[data-mark="available"] { color: var(--ink-4); }
      .mk[data-mark="update"], .up { color: var(--accent); }
      .name { font-weight: 500; overflow-wrap: anywhere; }
      .up { margin-left: auto; font: 12px var(--font-mono); white-space: nowrap; }
      .sub { padding-left: 20px; font-size: 12px; color: var(--ink-3); overflow-wrap: anywhere; }
      .row.dim .name, .row.dim .sub, .row.dim .mk { color: var(--ink-4); }
      .pr { display: grid; grid-template-columns: 6ch 8ch 9ch 6ch 8ch minmax(0, 1fr); gap: 8px; font: 12px var(--font-mono); }
      .phead { padding: 6px 11px; color: var(--ink-3); border-bottom: 1px solid var(--hair); background: var(--panel-2); }
      .hosts { overflow-wrap: anywhere; }
      .pad { padding: 8px 11px; }
      .empty { display: flex; flex-direction: column; gap: 4px; overflow-wrap: anywhere; }
      .totals { font: 12px var(--font-mono); }
      .facts { display: grid; grid-template-columns: 11ch minmax(0, 1fr); gap: 4px 8px; margin: 0; font: 12px var(--font-mono); }
      .facts dt { color: var(--ink-3); }
      .facts dd { margin: 0; overflow-wrap: anywhere; }
      /* Narrow: the processes keep PID and memory, as the terminal does under 60 columns. */
      @container (max-width: 420px) { .pr { grid-template-columns: 6ch minmax(0, 1fr); } .pr > :nth-child(2), .pr > :nth-child(4), .pr > :nth-child(5), .pr > :nth-child(6) { display: none; } }
      /* A phone (board Phone-05, as consent.component does): every target 44 px. */
      @container (max-width: 480px) { .row { min-height: 44px; justify-content: center; } ::ng-deep .kj-button, ::ng-deep .kj-tab { min-height: 44px; } }
      @media (pointer: coarse) { .row { min-height: 44px; justify-content: center; } ::ng-deep .kj-button, ::ng-deep .kj-tab { min-height: 44px; } }
    `,
  ],
})
export class OrreryExtensionsComponent {
  readonly props = input.required<Record<string, unknown>>();
  /** An intent on the element: the parent sends it as `ui.intent` on its node. */
  readonly act = output<{ action: string; value: unknown }>();

  protected readonly p = computed(() => this.props() as ExtensionsProps);
  protected readonly shown = computed(() => (this.p().detail ? "detail" : this.p().view === "processes" ? "processes" : "extensions"));
  protected readonly rows = computed(() => this.p().rows ?? []);
  protected readonly procs = computed(() => this.p().procs ?? []);
  protected readonly cursor = computed(() => this.p().cursor ?? this.p().selected ?? null);
  protected readonly filter = computed(() => this.p().filter || "all");
  protected readonly searching = computed(() => this.p().query != null);
  protected readonly l = computed(() => this.p().list ?? {});
  private readonly noList = computed(() => this.l().age == null);
  protected readonly loading = computed(() => this.noList() && this.l().refreshing === true);
  protected readonly lost = computed(() => this.noList() && this.l().refreshing !== true && (this.l().offline === true || this.l().failed != null));
  /** `r` retries only when the list is lost or failed online, as in the terminal. */
  private readonly canRetry = computed(() => this.lost() || (this.l().failed != null && this.l().offline !== true));
  protected readonly headNote = computed(() => {
    const l = this.l();
    if (this.lost()) return l.offline ? "offline" : "no list";
    if (!this.noList() && l.offline) return `offline · list from ${l.age} ago`;
    if (!this.noList() && l.failed != null) return `list from ${l.age} ago`;
    return null;
  });
  /** The filters; what the list does not know yet reads `—`. */
  protected readonly filters = computed(() => {
    const c = this.p().counts ?? {};
    const unknown = (n: number | undefined) => (this.noList() ? "—" : String(n ?? 0));
    return [
      { key: "all", name: "All", n: unknown(c.all) },
      { key: "installed", name: "Installed", n: String(c.installed ?? 0) },
      { key: "updates", name: "Updates", n: unknown(c.updates) },
    ];
  });
  protected readonly total = computed(() => {
    const c = this.p().counts ?? {};
    const f = this.filter();
    return f === "installed" ? (c.installed ?? 0) : f === "updates" ? (c.updates ?? 0) : (c.all ?? 0);
  });
  protected readonly roles = computed(() => {
    const r = this.p().roles;
    if (!r) return [];
    return ([["session store", r["session-store"]], ["provider", r.provider], ["client", r.client]] as const).map(([name, by]) => ({ name, by: by ?? null }));
  });
  protected readonly missing = computed(() =>
    this.roles()
      .filter((r) => r.by === null)
      .map((r) => ({
        role: r.name,
        why: r.name === "provider" ? "Orrery cannot answer until one is" : r.name === "client" ? "nothing draws Orrery until one is" : "sessions are not kept until one is",
      })),
  );

  private readonly box = viewChild<KjInputComponent>("box");

  constructor() {
    // `/` opened the search: the field takes the focus once the host shows it.
    let was = false;
    effect(() => {
      const now = this.searching();
      const box = this.box();
      if (now && !was && box) queueMicrotask(() => box.focus());
      was = now && !!box;
    });
  }

  protected send(action: string, value: unknown): void {
    this.act.emit({ action, value });
  }

  /** Each key sends the whole query, as the terminal clients do. */
  protected typed(e: Event): void {
    const t = e.target;
    if (t instanceof HTMLInputElement) this.send("search", t.value);
  }

  protected markOf(r: Row): string {
    return r.update != null ? "update" : r.installed ? "installed" : "available";
  }
  protected word(r: Row): string {
    const w = MARK_WORD[this.markOf(r)]!;
    return this.dim(r) ? `${w}, unloaded` : w;
  }
  protected glyph(r: Row): string {
    return r.update != null ? "↑" : r.installed ? "●" : "○";
  }
  protected dim(r: Row): boolean {
    return r.installed === true && r.loaded !== true;
  }

  /**
   * The list's keys, while the focus is in it: Tab the next filter (on a row;
   * elsewhere Tab moves the focus as on any page), `/` search, `p` the other
   * table, `r` retry, ↑↓ between rows. Enter is the row's own click; Esc is
   * the chat's (`close` on the overlay).
   */
  protected key(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("input, textarea")) return;
    const onRow = target?.getAttribute("role") === "option";
    const list = this.shown() === "extensions";
    if (e.key === "Tab" && !e.shiftKey && onRow && list) {
      e.preventDefault();
      this.send("filter", null);
    } else if (e.key === "/" && list) {
      e.preventDefault();
      this.send("search", "");
    } else if (e.key === "p" && this.shown() !== "detail") {
      e.preventDefault();
      this.send("view", null);
    } else if (e.key === "r" && list && this.canRetry()) {
      e.preventDefault();
      this.send("retry", null);
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const rows = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>("[role=option]")];
      if (rows.length === 0 || (target && !rows.includes(target) && target.closest("kj-tab-list"))) return;
      e.preventDefault();
      const at = rows.indexOf(document.activeElement as HTMLElement);
      rows[at < 0 ? 0 : (at + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length]!.focus();
    }
  }
}
