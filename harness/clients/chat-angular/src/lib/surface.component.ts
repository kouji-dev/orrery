/**
 * `orrery-surface`: every core surface (plan 09's twelve), drawn on the web.
 * The transcript draws tool calls, diffs and messages in the design's own
 * cards; this draws the rest wherever they land — a turn, the thread, the dock.
 * A question or a form answers through `intent`, never by writing state.
 */

import { ChangeDetectionStrategy, Component, ElementRef, InjectionToken, type Signal, computed, inject, input, output, signal } from "@angular/core";
import { KjButtonComponent, KjChartComponent, KjCheckboxComponent, KjProgressBarComponent, KjTextareaComponent } from "@kouji-ui/components";
import { choosingLine } from "@getorrery/client";
import type { Surface, SurfaceKind, TreeNode } from "@getorrery/protocol";

import { type ChartInk, type ChartSurface, chartHeight, chartOption } from "./chart";
import { OrreryMarkdownComponent } from "./markdown.component";
import { textForm } from "./text-form";

/** A surface's id and kind: a store `SurfaceView` or a protocol `Surface`. */
export interface SurfaceLike {
  id?: string | null;
  status?: string | null;
  kind: SurfaceKind;
  /** A flow's question: the connection that asked it (harness decision 0058 §5). */
  requester?: unknown;
}

/**
 * This client's connection id (harness decision 0058), for the surfaces and
 * nodes under an `orrery-chat`, which provides it. A question another
 * connection asked is drawn read-only. Without a provider: `0` (in-process).
 */
export const OWN_CONN = new InjectionToken<Signal<number>>("orrery.ownConn");

/** The input while a question is open: the ask's placeholder, and whether the answer spans lines. */
export interface AnswerInput {
  placeholder: string | null;
  multiline: boolean;
}

/**
 * The input node's ask settings (harness decision 0083 §1), for a free-text
 * question under an `orrery-chat`, which provides it. `null`: no question open.
 */
export const ANSWER_INPUT = new InjectionToken<Signal<AnswerInput | null>>("orrery.answerInput");

interface TreeRow {
  depth: number;
  label: string;
  open: boolean;
  leaf: boolean;
}

function treeRows(nodes: TreeNode[], depth = 0, out: TreeRow[] = []): TreeRow[] {
  for (const n of nodes) {
    const kids = n.children ?? [];
    out.push({ depth, label: n.label, open: n.expanded ?? false, leaf: kids.length === 0 });
    if (n.expanded) treeRows(kids, depth + 1, out);
  }
  return out;
}

const TASK_GLYPH: Record<string, string> = { done: "✓", running: "●", failed: "✗", cancelled: "■", pending: "○" };

@Component({
  selector: "orrery-surface",
  standalone: true,
  imports: [OrreryMarkdownComponent, KjButtonComponent, KjChartComponent, KjCheckboxComponent, KjProgressBarComponent, KjTextareaComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-kind]": "k().t", "[attr.data-held]": "choosing() !== null ? '' : null" },
  template: `
    @if (choosing() !== null && held() === null) {
      <div class="choosing" role="status">{{ choosing() }}</div>
    }
    @switch (k().t) {
      @case ("text") {
        <span class="text" [attr.data-style]="text().style ?? null">{{ text().value }}</span>
      }
      @case ("markdown") {
        <orrery-markdown [source]="md().value" [streaming]="!md().complete" />
      }
      @case ("table") {
        <div class="scroll">
          <table>
            <thead><tr>@for (c of table().columns; track $index) {<th>{{ c }}</th>}</tr></thead>
            <tbody>
              @for (r of table().rows ?? []; track $index) {
                <tr>@for (cell of r; track $index) {<td [attr.data-style]="cell.style ?? null">{{ cell.text }}</td>}</tr>
              }
            </tbody>
          </table>
        </div>
      }
      @case ("tree") {
        <ul class="tree" role="tree">
          @for (r of tree(); track $index) {
            <li role="treeitem" [style.padding-left.px]="r.depth * 14" [attr.aria-expanded]="r.leaf ? null : r.open">
              <span class="chev">{{ r.leaf ? "·" : r.open ? "▾" : "▸" }}</span>{{ r.label }}
            </li>
          }
        </ul>
      }
      @case ("diff") {
        <div class="diff">
          <div class="path">{{ diff().path }}</div>
          @for (h of diff().hunks ?? []; track $index) {
            @for (l of h.lines; track $index) {
              <div class="dl" [attr.data-kind]="l.kind"><span class="sign">{{ l.kind === "add" ? "+" : l.kind === "remove" ? "-" : " " }}</span><span>{{ l.text }}</span></div>
            }
          }
        </div>
      }
      @case ("progress") {
        <div class="progress">
          <span class="label">{{ progress().label }}</span>
          <kj-progress-bar kjSize="sm" [kjValue]="progress().done ?? 0" [kjMax]="progress().total ?? 100" [kjAriaLabel]="progress().label" />
          <span class="count">{{ progress().done ?? 0 }}@if (progress().total != null) {/{{ progress().total }}}</span>
        </div>
      }
      @case ("stream") {
        <div class="stream"><span class="live" [attr.data-status]="surface().status ?? null"></span>{{ stream().id }} · {{ surface().status ?? "running" }}</div>
      }
      @case ("task") {
        <ul class="tasks">
          @for (i of task().items ?? []; track i.id) {
            <li [attr.data-status]="i.status"><span class="g">{{ glyph(i.status) }}</span>{{ i.label }}</li>
          }
        </ul>
      }
      @case ("question") {
        <div class="question" [attr.data-multi]="question().multi ? '' : null">
          <!-- a confirm's detail is the prompt's second line (decision 0083 §1) -->
          <div class="prompt">{{ promptLine() }}</div>
          @if (promptDetail()) {
            <div class="detail">{{ promptDetail() }}</div>
          }
          @if (question().multi) {
            <!-- choose, many: tick several, then Send ({"choices": [...]}) -->
            <div class="picks" role="group" [attr.aria-label]="promptLine()">
              @for (c of question().choices ?? []; track c.value) {
                <kj-checkbox [checked]="picked().has(c.value)" [disabled]="locked()" (checkedChange)="pick(c.value, $event)">{{ c.label }}</kj-checkbox>
              }
              <kj-button kjVariant="default" kjSize="sm" [kjDisabled]="locked() || picked().size === 0" (click)="answerMany()">Send</kj-button>
            </div>
          } @else {
            <div class="choices">
              @for (c of question().choices ?? []; track c.value) {
                <kj-button [kjVariant]="c.value === question().default ? 'default' : 'outline'" kjSize="sm" [kjDisabled]="locked()" (click)="answer(c.value)">{{ c.label }}</kj-button>
              }
            </div>
          }
          @if (question().free) {
            @if (ask()?.multiline) {
              <!-- text, multiline, like the composer: Enter (or Send) sends; Shift+Enter or Alt+Enter adds a line -->
              <form class="free multi" (submit)="$event.preventDefault(); answerText($event)" (keydown.enter)="answerText($event)">
                <label class="ta"><span class="sr">Your answer</span><kj-textarea [kjPlaceholder]="ask()?.placeholder ?? 'Type an answer'" [kjMinRows]="3" kjAutoresize="auto" [kjDisabled]="locked()" /></label>
                <kj-button kjVariant="outline" kjSize="sm" kjType="submit" [kjDisabled]="locked()">Send</kj-button>
              </form>
            } @else {
              <form class="free" (submit)="$event.preventDefault(); answer(free.value)">
                <input #free class="field" type="text" aria-label="Your answer" [placeholder]="ask()?.placeholder ?? 'Type an answer'" [disabled]="locked()" />
                <kj-button kjVariant="outline" kjSize="sm" kjType="submit" [kjDisabled]="locked()">Send</kj-button>
              </form>
            }
          }
        </div>
      }
      @case ("form") {
        <form class="form" (submit)="$event.preventDefault(); submitForm($event)">
          <!-- someone else's form (decision 0058): a disabled fieldset keeps every field and the submit inert -->
          <fieldset class="fields" [disabled]="choosing() !== null">
          @for (f of form().fields ?? []; track f.name) {
            <label class="f">
              <span>{{ f.label }}@if (f.required) {<span aria-hidden="true"> *</span>}</span>
              @if (fieldKind(f) === "bool") {
                <input type="checkbox" [name]="f.name" [checked]="f.default === 'true'" />
              } @else if (fieldKind(f) === "secret") {
                <input class="field" type="password" [name]="f.name" [required]="f.required" autocomplete="off" />
              } @else if (fieldKind(f) === "choice") {
                <select class="field" [name]="f.name" [required]="f.required">
                  @for (c of choices(f); track c.value) {
                    <option [value]="c.value" [selected]="c.value === f.default">{{ c.label }}</option>
                  }
                </select>
              } @else if (fieldKind(f) === "number") {
                <input class="field" type="number" [name]="f.name" [required]="f.required" [value]="f.default ?? ''" />
              } @else {
                <input class="field" type="text" [name]="f.name" [required]="f.required" [value]="f.default ?? ''" />
              }
            </label>
          }
          <kj-button kjVariant="default" kjSize="sm" kjType="submit" [kjDisabled]="locked()">{{ form().submit || "Submit" }}</kj-button>
          </fieldset>
        </form>
      }
      @case ("stack") {
        <div class="stack" [attr.data-dir]="stack().dir">
          @if (stack().title) {
            <div class="stack-title">{{ stack().title }}</div>
          }
          @for (c of stackKids(); track $index) {
            <orrery-surface [surface]="c" [held]="choosing()" (intent)="intent.emit($event)" />
          }
        </div>
      }
      @case ("custom") {
        @if (fallback(); as fb) {
          <orrery-surface [surface]="fb" [held]="choosing()" (intent)="intent.emit($event)" />
        } @else {
          <!-- no renderer here and no fallback: the payload as text (decision 0086) -->
          <pre class="textform">{{ customText() }}</pre>
        }
      }
      @case ("chart") {
        <figure class="chart" [attr.data-chart]="chart().kind">
          @if (chart().title && !row()) {
            <figcaption class="chart-title">{{ chart().title }}</figcaption>
          }
          <kj-chart [option]="chartOpt()" [height]="chartH()" [ariaLabel]="chart().title || chart().kind + ' chart'" [caption]="formText()" />
        </figure>
      }
      @case ("raster") {
        <figure class="raster" role="img" [attr.aria-label]="raster().alt">
          <div class="grid" [style.grid-template-columns]="rasterCols()" aria-hidden="true">
            @if (raster().labels?.cols?.length) {
              @if (raster().labels?.rows?.length) {<span></span>}
              @for (c of rasterColLabels(); track $index) {<span class="rl col">{{ c }}</span>}
            }
            @for (r of rasterRows(); track $index) {
              @if (raster().labels?.rows?.length) {<span class="rl">{{ raster().labels?.rows?.[$index] ?? "" }}</span>}
              @for (c of r; track $index) {<span class="px" [style.background]="c.css" [attr.title]="c.label">{{ c.glyph }}</span>}
            }
          </div>
          @if (raster().legend?.length) {
            <figcaption class="legend">
              @for (l of raster().legend ?? []; track $index) {
                <span><span class="px" [style.background]="hex(l.colour)">{{ glyphAt($index) }}</span>{{ l.label }}</span>
              }
            </figcaption>
          }
        </figure>
      }
      @case ("image") {
        <figure class="image">
          @if (imageSrc(); as src) {
            <img [src]="src" [alt]="image().alt" [attr.width]="image().w ?? null" [attr.height]="image().h ?? null" />
          } @else {
            <span class="text" data-style="muted">{{ image().alt }}</span>
          }
          @if (image().title && !row()) {
            <figcaption class="chart-title">{{ image().title }}</figcaption>
          }
        </figure>
      }
    }
  `,
  styles: [
    `
      :host { display: block; font-size: 13px; }
      .text[data-style="muted"] { color: var(--ink-3); }
      .text[data-style="error"] { color: var(--sem-del); }
      .text[data-style="success"] { color: var(--sem-add); }
      .text[data-style="warning"] { color: var(--sem-attn); }
      .text[data-style="code"], .text[data-style="emphasis"] { font-family: var(--font-mono); color: var(--accent-ink); }
      .scroll { overflow-x: auto; }
      table { border-collapse: collapse; font: 12px var(--font-mono); }
      th, td { text-align: left; padding: 3px 10px 3px 0; border-bottom: 1px solid var(--hair); white-space: nowrap; }
      th { color: var(--ink-3); font-weight: 500; }
      ul { list-style: none; margin: 0; padding: 0; }
      .tree li, .tasks li { font: 12px/20px var(--font-mono); }
      .chev, .g { display: inline-block; width: 16px; color: var(--ink-4); }
      .tasks li[data-status="done"] .g { color: var(--sem-add); }
      .tasks li[data-status="running"] .g { color: var(--sem-live); }
      .tasks li[data-status="failed"] .g { color: var(--sem-del); }
      .diff { font: 12px/18px var(--font-mono); background: var(--well); border-radius: var(--r-sm); padding: 6px 0; overflow-x: auto; }
      .diff .path { padding: 0 11px 4px; color: var(--ink-3); }
      .dl { display: grid; grid-template-columns: 14px minmax(0, 1fr); padding: 0 11px; white-space: pre; }
      .dl[data-kind="add"] { color: var(--code-add-ink); background: color-mix(in oklch, var(--sem-add), transparent 88%); }
      .dl[data-kind="remove"] { color: var(--code-del-ink); background: color-mix(in oklch, var(--sem-del), transparent 88%); }
      .progress { display: grid; grid-template-columns: auto minmax(60px, 1fr) auto; gap: 10px; align-items: center; font: 12px var(--font-mono); }
      .stream { font: 12px var(--font-mono); color: var(--ink-3); display: flex; gap: 7px; align-items: center; }
      .live { width: 6px; height: 6px; border-radius: 50%; background: var(--sem-live); animation: oc-pulse 1.4s ease-in-out infinite; }
      .live:not([data-status="running"]):not(:not([data-status])) { background: var(--ink-4); animation: none; }
      .question, .form, .fields { display: flex; flex-direction: column; gap: 8px; }
      .fields { border: 0; margin: 0; padding: 0; min-width: 0; }
      .choosing { margin-bottom: 6px; font: 12px var(--font-mono); color: var(--ink-3); overflow-wrap: anywhere; }
      .prompt { font-weight: 500; }
      .detail { color: var(--ink-3); margin-top: -4px; }
      .picks { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
      .free.multi { flex-direction: column; align-items: stretch; }
      .free.multi kj-button { align-self: flex-end; }
      .ta { display: flex; flex-direction: column; }
      .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
      .choices, .free { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
      .f { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-3); }
      .field { height: 30px; box-sizing: border-box; padding: 5px 9px; background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); color: var(--ink); font: 13px var(--font-ui); }
      .field:focus-visible { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px color-mix(in oklch, var(--accent), transparent 84%); }
      .stack { display: flex; flex-direction: column; gap: 6px; }
      .stack[data-dir="row"] { flex-direction: row; flex-wrap: wrap; }
      .stack-title { font-size: 12px; color: var(--ink-3); }
      .textform { margin: 0; font: 12px/18px var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; color: var(--ink-2); }
      figure { margin: 0; display: flex; flex-direction: column; gap: 6px; min-width: 0; }
      .chart-title { font-size: 12px; color: var(--ink-3); }
      .grid { display: grid; gap: 1px; width: max-content; max-width: 100%; overflow-x: auto; }
      .px { display: inline-grid; place-items: center; width: 10px; height: 10px; font: 8px/1 var(--font-mono); color: color-mix(in oklch, var(--ink), transparent 40%); }
      .rl { font: 10px var(--font-mono); color: var(--ink-3); padding-right: 6px; white-space: nowrap; }
      .rl.col { padding: 0; overflow: visible; }
      .legend { display: flex; flex-wrap: wrap; gap: 4px 12px; font-size: 12px; color: var(--ink-2); }
      .legend > span { display: inline-flex; align-items: center; gap: 6px; }
      .image img { max-width: 100%; height: auto; border-radius: var(--r-sm); }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
    `,
  ],
})
export class OrrerySurfaceComponent {
  readonly surface = input.required<SurfaceLike>();
  /** Set by the surface this one sits in (a Stack's child): that question's read-only line. */
  readonly held = input<string | null>(null);
  /** Drawn as one band row: charts a row tall, no captions. */
  readonly row = input(false);
  /** What the surface produced: `{ surface, value }`, for `ChatConnection.intent`. */
  readonly intent = output<{ surface: string; value: unknown }>();

  protected readonly answered = signal(false);
  private readonly own = inject(OWN_CONN, { optional: true });
  /** `"<client> is choosing…"` when another connection asked this (decision 0058 §5): drawn read-only, nothing sent. */
  protected readonly choosing = computed(() => this.held() ?? choosingLine(this.surface().requester, this.own?.() ?? 0));
  protected readonly locked = computed(() => this.answered() || this.choosing() !== null);
  protected readonly k = computed(() => this.surface().kind);
  protected readonly text = computed(() => this.k() as Extract<SurfaceKind, { t: "text" }>);
  protected readonly md = computed(() => this.k() as Extract<SurfaceKind, { t: "markdown" }>);
  protected readonly table = computed(() => this.k() as Extract<SurfaceKind, { t: "table" }>);
  protected readonly diff = computed(() => this.k() as Extract<SurfaceKind, { t: "diff" }>);
  protected readonly progress = computed(() => this.k() as Extract<SurfaceKind, { t: "progress" }>);
  protected readonly stream = computed(() => this.k() as Extract<SurfaceKind, { t: "stream" }>);
  protected readonly task = computed(() => this.k() as Extract<SurfaceKind, { t: "task" }>);
  protected readonly question = computed(() => this.k() as Extract<SurfaceKind, { t: "question" }>);
  protected readonly form = computed(() => this.k() as Extract<SurfaceKind, { t: "form" }>);
  protected readonly stack = computed(() => this.k() as Extract<SurfaceKind, { t: "stack" }>);
  /** A stack's children; one with no id answers as the stack (an ask's `form` inside its titled stack, decision 0083 §1). */
  protected readonly stackKids = computed(() => (this.stack().children ?? []).map((c): SurfaceLike => (c.id ? c : { ...c, id: this.surface().id ?? null })));
  protected readonly ask = inject(ANSWER_INPUT, { optional: true }) ?? signal<AnswerInput | null>(null);
  protected readonly promptLine = computed(() => (this.question().prompt ?? "").split("\n")[0] ?? "");
  protected readonly promptDetail = computed(() => (this.question().prompt ?? "").split("\n").slice(1).join("\n"));
  /** A many-choice question's ticks, in the order of its choices when sent. */
  protected readonly picked = signal<ReadonlySet<string>>(new Set());
  protected readonly custom = computed(() => this.k() as Extract<SurfaceKind, { t: "custom" }>);
  protected readonly tree = computed(() => treeRows((this.k() as Extract<SurfaceKind, { t: "tree" }>).nodes ?? []));
  /** A custom surface's fallback, when it is a surface this client draws. */
  protected readonly fallback = computed((): Surface | null => {
    const fb = this.custom().fallback as Surface | null | undefined;
    return fb && typeof fb === "object" && "kind" in fb ? fb : null;
  });

  private readonly host = inject(ElementRef<HTMLElement>);
  protected readonly formText = computed(() => textForm(this.surface()));
  protected readonly customText = computed(() => textForm({ kind: this.custom() }));
  protected readonly chart = computed(() => this.k() as ChartSurface);
  protected readonly chartH = computed(() => chartHeight(this.chart().kind, this.row()));
  protected readonly chartOpt = computed(() => chartOption(this.chart(), this.ink()));
  protected readonly raster = computed(() => this.k() as Extract<SurfaceKind, { t: "raster" }>);
  protected readonly image = computed(() => this.k() as Extract<SurfaceKind, { t: "image" }>);
  /** Inline data only (decision 0090), and only an image type: anything else draws its `alt`. */
  protected readonly imageSrc = computed(() => {
    const i = this.image();
    return /^image\/[\w.+-]+$/.test(i.mime) && i.data ? `data:${i.mime};base64,${i.data}` : null;
  });
  protected readonly rasterCols = computed(() => `${this.raster().labels?.rows?.length ? "auto " : ""}repeat(${this.raster().w}, 10px)`);
  /** Column names sit at the ends: the first at the left, the rest against the right edge. */
  protected readonly rasterColLabels = computed(() => {
    const r = this.raster();
    const cols = r.labels?.cols ?? [];
    const out: string[] = Array.from({ length: r.w }, () => "");
    cols.forEach((c, i) => (out[i === 0 ? 0 : Math.max(0, r.w - cols.length + i)] = c));
    return out;
  });
  /** Each cell's colour, and its legend step's glyph and name: the grid reads without colour. */
  protected readonly rasterRows = computed(() => {
    const r = this.raster();
    const legend = new Map((r.legend ?? []).map((l, i) => [l.colour, { glyph: this.glyphAt(i), label: l.label }]));
    const rows: { css: string; glyph: string; label: string | null }[][] = [];
    for (let y = 0; y < r.h; y++) {
      const row: { css: string; glyph: string; label: string | null }[] = [];
      for (let x = 0; x < r.w; x++) {
        const c = r.cells[y * r.w + x] ?? 0;
        const l = legend.get(c);
        row.push({ css: this.hex(c), glyph: l?.glyph ?? "", label: l?.label ?? null });
      }
      rows.push(row);
    }
    return rows;
  });

  protected hex(c: number): string {
    return `#${(c & 0xffffff).toString(16).padStart(6, "0")}`;
  }

  /** A legend step's pattern, in order (decision 0090 §5). */
  protected glyphAt(i: number): string {
    return "░▒▓█·×+o"[i % 8]!;
  }

  /** The theme's chart colours, read from the host's tokens: the accent first, then the semantic inks. */
  private ink(): ChartInk {
    const el = this.host.nativeElement as HTMLElement;
    const css = typeof getComputedStyle === "function" && el.isConnected ? getComputedStyle(el) : null;
    const v = (name: string) => css?.getPropertyValue(name).trim() ?? "";
    return { palette: ["--accent", "--sem-add", "--sem-attn", "--sem-live", "--sem-del"].map(v).filter(Boolean), text: v("--ink-3") || undefined };
  }

  protected glyph(status: string): string {
    return TASK_GLYPH[status] ?? "○";
  }

  protected fieldKind(f: { kind: unknown }): "bool" | "secret" | "choice" | "number" | "text" {
    const t = (f.kind as { t?: string } | null)?.t ?? "text";
    return t === "bool" || t === "secret" || t === "choice" || t === "number" ? t : "text";
  }

  protected choices(f: { kind: unknown }): { label: string; value: string }[] {
    return ((f.kind as { choices?: { label: string; value: string }[] } | null)?.choices ?? []);
  }

  protected answer(value: string): void {
    const id = this.surface().id;
    if (!id || this.locked()) return;
    this.answered.set(true);
    this.intent.emit({ surface: id, value });
  }

  protected pick(value: string, on: boolean): void {
    const next = new Set(this.picked());
    if (on) next.add(value);
    else next.delete(value);
    this.picked.set(next);
  }

  /** `choose {many: true}`'s answer: `{"choices": [...]}` (decision 0083 §1). */
  protected answerMany(): void {
    const id = this.surface().id;
    if (!id || this.locked() || this.picked().size === 0) return;
    const choices = (this.question().choices ?? []).map((c) => c.value).filter((v) => this.picked().has(v));
    this.answered.set(true);
    this.intent.emit({ surface: id, value: { choices } });
  }

  /** A multiline text answer: the textarea's text, as typed. */
  protected answerText(e: Event): void {
    e.preventDefault();
    const form = (e.currentTarget ?? e.target) as HTMLElement;
    const ta = form.querySelector("textarea");
    if (ta && ta.value.trim() !== "") this.answer(ta.value);
  }

  protected submitForm(e: Event): void {
    const id = this.surface().id;
    if (!id || this.locked()) return;
    const el = e.target as HTMLFormElement;
    const value: Record<string, unknown> = {};
    for (const f of this.form().fields ?? []) {
      const input = el.elements.namedItem(f.name) as HTMLInputElement | null;
      if (!input) continue;
      value[f.name] = input.type === "checkbox" ? input.checked : input.value;
    }
    this.answered.set(true);
    this.intent.emit({ surface: id, value });
  }
}
