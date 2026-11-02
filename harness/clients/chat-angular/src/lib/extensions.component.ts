/**
 * `/extensions` (element `extensions`, decision 0100 §1, decision 0101 §3) as
 * the chat draws it: the same states, keys and order as ratatui and Ink
 * (`cells-ts/src/el/extensions.ts`, fixture
 * `conformance/design/props/extensions.json`), laid out as a web page (boards
 * ADE-18 §01b, Phone-05 §03). Decision 0107: the search box always on top, the
 * filters as tabs, two-line rows, Space marks, i/u/x/l act on the marks (else
 * the focused row), a batch in flight under the list. Focus (search, filters,
 * list) and marks are this component's; the host sends `filter`, `search`,
 * `retry`, `view`, `choose`, `act` and `close` (Esc, through the chat's overlay).
 */

import { ChangeDetectionStrategy, Component, ElementRef, computed, effect, inject, input, output, signal } from "@angular/core";
import {
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertIconComponent,
  KjButtonComponent,
  KjCheckboxComponent,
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
/** Where the keys are (decision 0107 §3). */
type Place = "search" | "filters" | "list";
const FILTERS = ["all", "installed", "updates"] as const;
const ACTS = { i: "install", u: "update", x: "remove", l: "load" } as const;

const MARK_WORD: Record<string, string> = { update: "update available", installed: "installed", available: "not installed" };

@Component({
  selector: "orrery-extensions",
  standalone: true,
  imports: [
    KjAlertComponent,
    KjAlertDescriptionComponent,
    KjAlertIconComponent,
    KjButtonComponent,
    KjCheckboxComponent,
    KjInputComponent,
    KjSpinnerComponent,
    KjTabComponent,
    KjTabListComponent,
    KjTabsComponent,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "(focusin)": "focused($event)", "[attr.data-view]": "shown()", "[attr.data-focus]": "focus()" },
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
        <div class="search">
          <kj-input type="search" size="sm" [value]="q()" placeholder="Search extensions…  ( / )" ariaLabel="Search extensions" (input)="typed($event)" />
          @if (searching()) { <span class="muted">{{ rows().length }} of {{ total() }}</span> }
        </div>
        <div class="bar">
          <kj-tabs variant="pills" [value]="filter()" (valueChange)="send('filter', $event)">
            <kj-tab-list>
              @for (f of filters(); track f.key) {
                <kj-tab [value]="f.key">{{ f.name }} <span class="n">{{ f.n }}</span></kj-tab>
              }
            </kj-tab-list>
          </kj-tabs>
        </div>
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
        <div class="rows" role="listbox" aria-label="Extensions" aria-multiselectable="true">
          @for (r of rows(); track r.id; let i = $index) {
            <div role="option" tabindex="0" class="row" [class.dim]="dim(r)" [attr.aria-selected]="i === cursor()" [attr.data-mark]="r.mark" [attr.data-id]="r.id" [attr.data-marked]="isMarked(r.id)" (click)="send('choose', i)">
              <span class="pick" (click)="$event.stopPropagation()">
                <kj-checkbox size="sm" [tabindex]="-1" [checked]="isMarked(r.id)" (checkedChange)="toggle(r.id)"><span class="sr-only">Select {{ r.name || r.id }}</span></kj-checkbox>
              </span>
              <span class="mk" [attr.data-mark]="markOf(r)" role="img" [attr.aria-label]="word(r)" [attr.title]="word(r)">{{ glyph(r) }}</span>
              <span class="main">
                <span class="line">
                  <span class="name">{{ r.name || r.id }}</span>
                  @if (r.version) { <span class="ver">({{ r.version }}{{ dim(r) ? " · unloaded" : "" }})</span> }
                  @if (r.update != null) { <span class="up">↑ {{ r.update }}</span> }
                </span>
                <span class="sub" [class.err]="r.failed === true">{{ sub(r).head }}@if (sub(r).desc) {<span class="desc">{{ " · " + sub(r).desc }}</span>}</span>
              </span>
            </div>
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
        @if (p().batch; as b) {
          <ul class="batch" aria-label="Progress" aria-live="polite">
            @for (it of b.items ?? []; track it.id) {
              <li [attr.data-state]="it.state">
                @if (it.state === "done") { <span class="ok" role="img" aria-label="done">✓</span> }
                @else if (it.state === "failed") { <span class="err" role="img" aria-label="failed">✗</span> }
                @else { <kj-spinner kjSize="sm" kjAriaLabel="running" /> }
                <b>{{ it.id }}</b> <span class="muted">· {{ it.step }}</span>
                @if (it.state === "failed" && it.fix) { <div class="err fix">{{ it.fix }}</div> }
              </li>
            }
          </ul>
          @if (b.summary) { <div class="summary muted">{{ b.summary }}</div> }
        }
        @if (p().totals) { <div class="totals muted">{{ p().totals }}</div> }
        @if (rows().length > 0) {
          <div class="acts">
            <span class="sel muted">@if (marked().length > 0) { <b>{{ marked().length }} selected</b> · Esc clears } @else { Space selects }</span>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Install (i)" (click)="actOn('install')">Install</kj-button>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Update (u)" (click)="actOn('update')">Update</kj-button>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Remove (x)" (click)="actOn('remove')">Remove</kj-button>
            <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Load or unload (l)" (click)="actOn('load')">Load</kj-button>
          </div>
        }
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
      .row { all: unset; box-sizing: border-box; display: flex; align-items: flex-start; gap: 8px; padding: 7px 11px; cursor: pointer; border-bottom: 1px solid var(--hair); min-width: 0; }
      .row:last-child { border-bottom: 0; }
      .row:hover, .row:focus-visible, .row[aria-selected="true"] { background: color-mix(in oklch, var(--accent), transparent 88%); }
      .row:focus-visible { box-shadow: inset 0 0 0 2px var(--accent); }
      .row[data-marked="true"] { background: color-mix(in oklch, var(--accent), transparent 92%); }
      .pick { flex: none; display: inline-flex; padding-top: 1px; }
      .main { display: flex; flex-direction: column; gap: 2px; flex: 1 1 auto; min-width: 0; }
      .line { display: flex; align-items: baseline; gap: 6px; min-width: 0; }
      .mk { width: 12px; flex: none; text-align: center; color: var(--sem-add); }
      .mk[data-mark="available"] { color: var(--ink-4); }
      .mk[data-mark="update"], .up { color: var(--accent); }
      .name { font-weight: 500; overflow-wrap: anywhere; }
      .ver { color: var(--ink-3); font: 12px var(--font-mono); }
      .up { margin-left: auto; font: 12px var(--font-mono); white-space: nowrap; }
      .sub { font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .row.dim .name, .row.dim .ver, .row.dim .sub, .row.dim .mk { color: var(--ink-4); }
      .batch { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; font-size: 12px; }
      .batch li { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
      .batch .fix { flex-basis: 100%; padding-left: 20px; overflow-wrap: anywhere; }
      .summary { font: 12px var(--font-mono); }
      .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
      .acts .sel { flex: 1 1 auto; font-size: 12px; }
      .pr { display: grid; grid-template-columns: 6ch 8ch 9ch 6ch 8ch minmax(0, 1fr); gap: 8px; font: 12px var(--font-mono); }
      .phead { padding: 6px 11px; color: var(--ink-3); border-bottom: 1px solid var(--hair); background: var(--panel-2); }
      .hosts { overflow-wrap: anywhere; }
      .pad { padding: 8px 11px; }
      .empty { display: flex; flex-direction: column; gap: 4px; overflow-wrap: anywhere; }
      .totals { font: 12px var(--font-mono); }
      .facts { display: grid; grid-template-columns: 11ch minmax(0, 1fr); gap: 4px 8px; margin: 0; font: 12px var(--font-mono); }
      .facts dt { color: var(--ink-3); }
      .facts dd { margin: 0; overflow-wrap: anywhere; }
      /* Narrow: the processes keep PID and memory, the rows drop the description, as the terminal does under 60 columns. */
      @container (max-width: 420px) { .desc { display: none; } .pr { grid-template-columns: 6ch minmax(0, 1fr); } .pr > :nth-child(2), .pr > :nth-child(4), .pr > :nth-child(5), .pr > :nth-child(6) { display: none; } }
      /* A phone (board Phone-05, as consent.component does): every target 44 px. */
      @container (max-width: 480px) { .row { min-height: 44px; align-items: center; } ::ng-deep .kj-button, ::ng-deep .kj-tab { min-height: 44px; } }
      @media (pointer: coarse) { .row { min-height: 44px; align-items: center; } ::ng-deep .kj-button, ::ng-deep .kj-tab { min-height: 44px; } }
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
  protected readonly cursor = computed(() => {
    const id = this.curId();
    const at = id == null ? -1 : this.rows().findIndex((r) => r.id === id);
    return at >= 0 ? at : (this.p().cursor ?? this.p().selected ?? null);
  });
  protected readonly filter = computed(() => this.p().filter || "all");
  protected readonly q = computed(() => this.p().query ?? "");
  protected readonly searching = computed(() => this.q() !== "");
  /** Where the keys are; follows the DOM focus (`focused`), or the host's `focus` prop. */
  protected readonly focus = signal<Place>("list");
  /** The ids marked with Space: the client's, spent by an act. */
  protected readonly marked = signal<string[]>([]);
  /** The row last focused, by id, so a re-sent list does not move the cursor. */
  private readonly curId = signal<string | null>(null);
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

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  constructor() {
    // Capture, so the arrows and Tab on a tab reach us before the tab list's own roving.
    this.host.nativeElement.addEventListener("keydown", (e) => this.key(e), true);
    effect(() => {
      const f = this.p().focus;
      if (f === "search" || f === "filters" || f === "list") queueMicrotask(() => this.go(f));
    });
    effect(() => {
      const m = this.p().marked;
      if (m) this.marked.set([...m]);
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
  /** Line 2 (decision 0107 §1): kinds · by author · description; the description is cut by width in CSS. A failed or bare row shows the host's subtitle. */
  protected sub(r: Row): { head: string; desc: string } {
    if (r.failed || (!r.author && !r.description)) return { head: r.subtitle ?? "", desc: "" };
    const head = [(r.kinds ?? []).join(", "), r.author ? `by ${r.author}` : r.builtin ? "comes with Orrery" : ""].filter(Boolean).join(" · ");
    return { head, desc: r.description ?? "" };
  }

  protected isMarked(id: string): boolean {
    return this.marked().includes(id);
  }
  protected toggle(id: string): void {
    this.marked.update((m) => (m.includes(id) ? m.filter((x) => x !== id) : [...m, id]));
  }
  /** Install, update, remove or load the marks, else the focused row (decision 0107 §3); the marks are spent. */
  protected actOn(what: "install" | "update" | "remove" | "load"): void {
    const row = this.rows()[this.cursor() ?? 0];
    const ids = this.marked().length > 0 ? [...this.marked()] : row ? [row.id] : [];
    if (ids.length === 0) return;
    this.marked.set([]);
    this.send("act", { do: what, ids });
  }

  protected focused(e: FocusEvent): void {
    const t = e.target as HTMLElement | null;
    const at = this.place(t);
    if (at) this.focus.set(at);
    const id = at === "list" ? t?.closest<HTMLElement>("[role=option]")?.dataset["id"] : null;
    if (id) this.curId.set(id);
  }

  private place(t: HTMLElement | null): Place | null {
    return !t ? null : t.closest("input") ? "search" : t.closest("kj-tab-list") ? "filters" : t.closest("[role=option]") ? "list" : null;
  }

  private options(): HTMLElement[] {
    return [...this.host.nativeElement.querySelectorAll<HTMLElement>("[role=option]")];
  }

  /** Move the keys to a place and the DOM focus with them. */
  private go(to: Place): void {
    const h = this.host.nativeElement;
    this.focus.set(to);
    const el =
      to === "search" ? h.querySelector("input") : to === "filters" ? h.querySelector("kj-tab [role=tab][aria-selected=true]") : (h.querySelector(".row[aria-selected=true]") ?? h.querySelector(".row"));
    (el as HTMLElement | null)?.focus();
  }

  /** The previous or next filter, by name. On a tab the focus moves and the tab selects itself (kj-tabs, automatic). */
  private filterBy(step: number, onTab: boolean): void {
    const tabs = [...this.host.nativeElement.querySelectorAll<HTMLElement>("kj-tab [role=tab]")];
    // On a tab the focused one is the current filter, before the host has echoed it.
    const held = tabs.indexOf(document.activeElement as HTMLElement);
    const at = onTab && held >= 0 ? held : Math.max(0, FILTERS.indexOf(this.filter() as (typeof FILTERS)[number]));
    const next = (at + step + FILTERS.length) % FILTERS.length;
    if (!onTab) return this.send("filter", FILTERS[next]);
    tabs[next]?.focus();
  }

  /**
   * The keys of decision 0107 §3, by where the focus is: the search box
   * (↓ filters, Tab next filter, Enter the list, Esc empties then leaves),
   * the filters (←→ Tab filter, ↑ search, ↓ Enter Esc the list) and the list
   * (↑↓ j k, ↑ on the first row to the filters, ←→ Tab filter, Space mark,
   * i u x l act, Enter details, / search, p processes, r retry). Esc on the
   * list clears the marks, else it is the chat's (`close` on the overlay).
   */
  private key(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey || this.shown() === "detail") return;
    const k = e.key;
    const t = e.target as HTMLElement | null;
    const at = this.place(t);
    const list = this.shown() === "extensions";
    const eat = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (list && at === "search") {
      if (k === "ArrowDown") (eat(), this.go("filters"));
      else if (k === "ArrowUp") eat();
      else if (k === "Tab" && !e.shiftKey) (eat(), this.filterBy(1, false));
      else if (k === "Enter") (eat(), this.go("list"));
      else if (k === "Escape") {
        eat();
        if (this.searching()) {
          (t as HTMLInputElement).value = "";
          this.send("search", "");
        } else this.go("list");
      }
      return;
    }
    if (list && at === "filters") {
      if (k === "ArrowUp" || k === "/") (eat(), this.go("search"));
      else if (k === "ArrowDown" || k === "Enter" || k === "Escape") (eat(), this.go("list"));
      else if (k === "ArrowLeft") (eat(), this.filterBy(-1, true));
      else if (k === "ArrowRight" || (k === "Tab" && !e.shiftKey)) (eat(), this.filterBy(1, true));
      else if (k === "r" && this.canRetry()) (eat(), this.send("retry", null));
      else if (k === "p") (eat(), this.send("view", null));
      return;
    }
    const up = k === "ArrowUp" || k === "k";
    if (up || k === "ArrowDown" || k === "j") {
      const rows = this.options();
      if (rows.length === 0) return;
      eat();
      const row = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[role=option]");
      const i = row ? rows.indexOf(row) : -1;
      if (up && list && i === 0) this.go("filters");
      else rows[i < 0 ? 0 : (i + (up ? -1 : 1) + rows.length) % rows.length]!.focus();
    } else if (k === "p") (eat(), this.send("view", null));
    else if (!list) return;
    else if (k === "/") (eat(), this.go("search"), this.send("search", this.q()));
    else if (k === "r" && this.canRetry()) (eat(), this.send("retry", null));
    else if (k === "ArrowLeft") (eat(), this.filterBy(-1, false));
    else if (k === "ArrowRight" || (k === "Tab" && !e.shiftKey && at === "list")) (eat(), this.filterBy(1, false));
    else if (at === "list") {
      const id = t?.closest<HTMLElement>("[role=option]")?.dataset["id"];
      if (k === " " && id) (eat(), this.toggle(id));
      else if (k === "Enter" && id) (eat(), this.send("choose", this.rows().findIndex((r) => r.id === id)));
      else if (k in ACTS) (eat(), this.actOn(ACTS[k as keyof typeof ACTS]));
      else if (k === "Escape" && this.marked().length > 0) (eat(), this.marked.set([]));
    }
  }
}
