/**
 * The catalog `orrery/1` on the web shell (plan 42 W4.2, rows 1–30; boards
 * ADE-16 and Phone-03, the TUI's H1-Content-47..54 in web form). A `component`
 * node names a structure (`/ui/components/<name>`) and its data
 * (`/data/<owner>/<id>`); `orrery-component` binds them with `@getorrery/bind`
 * (the WebAssembly binder, decision 0095) and `orrery-catalog-node` draws the
 * bound tree with kouji-ui.
 *
 * | id | drawn with |
 * |---|---|
 * | `button` | `KjButton`; a row of only buttons is a `KjButtonGroup` |
 * | `list` | `KjList` · `KjListItem` |
 * | `collapsible` | `KjAccordion` (one item) |
 * | `box` | `KjCard` |
 * | `divider` | `KjDivider` |
 * | `tabs` | `KjTabs` |
 * | `badge` | `KjBadge` |
 * | `callout` | `KjAlert` |
 * | `link` | `KjLink` |
 * | `text` | the shell; `kbd` spans `KjKbd`, `file` spans `KjLink` (opened through the host) |
 * | `table` | `KjTable` (cell, empty and loading templates) |
 * | `tree` | `KjTree` |
 * | `files` | `KjList` · `KjBadge` (the status letter) |
 * | `task` | `KjList` (list) · `KjStepper` vertical (pipeline) |
 * | `form` | `KjField` · `KjInput` · `KjNumberInput` · `KjSelect` · `KjRadioGroup` · `KjCheckbox` · `KjToggle` (switch) |
 * | `textarea` | `KjField` · `KjTextarea` |
 * | `question` | `KjButtonGroup` · `KjCheckbox` · `KjInput` |
 * | `progress` | `KjProgressBar`, or `KjSpinner` with no total |
 * | `chart`, `image`, `raster`, `diff` | `orrery-surface` (`KjChart` for a chart) |
 * | `custom` | the sender's fallback, else the text form |
 * | `stat` | `KjStat` |
 * | `command`, `row`, `column`, `heading`, `kv`, `code`, `stream` | the shell (no kouji-ui component) |
 * | `markdown` | the chat's own renderer |
 *
 * What stays in this client ({@link CatalogView}): the selected tab, open or
 * closed, a list's cursor, what is typed and not sent, keyed by the node's
 * `key`, else its JSON path. Never sent: only a committed action leaves, as
 * `ui.intent {node, action, value}`. A link or a `file` span leaves as
 * `ui.intent {action: "open", value: href | path}`: the host opens it.
 *
 * Limits:
 * - A `row`'s `maxRows` is measured (ResizeObserver): without one (an old
 *   browser, jsdom) the row is not clipped. A `column`'s counts children, not lines.
 * - A table drops columns below 96px each, lowest `priority` first, then the
 *   rightmost; the first never drops. `align` moves the cells, not the titles.
 * - A tree node is keyed by its `id`, else its labels' path: two siblings with one
 *   label and no `id` share their open state. A node's open state is local, by that key.
 * - A `stat` with a value draws no loading state (`KjStat` shows one only in place of the value).
 * - A band row draws the component's first 3 rows (children, items, rows,
 *   files, lines or nodes, through single-child containers), then `+N more`.
 * - A form's `pattern` is checked by `@getorrery/bind`'s `matchPattern` when the
 *   binder exports it; an invalid pattern is not checked here (the owner still is).
 * - A pipeline is a `KjStepper`: its steps' headers are focusable, and choosing
 *   one moves only the local highlight.
 * - A `stream`'s time is local `HH:MM:SS` (the TUI shows UTC).
 * - Local state lives in this element: the phone's sheet and the pane each keep their own.
 * - A refused data update keeps the last good tree with its age, which does not tick.
 */

import { NgTemplateOutlet } from "@angular/common";
import { ChangeDetectionStrategy, Component, ElementRef, InjectionToken, type Signal, computed, effect, inject, input, output, signal, viewChild } from "@angular/core";
import {
  KjAccordionComponent,
  KjAccordionContentComponent,
  KjAccordionItemComponent,
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertIconComponent,
  KjAlertTitleComponent,
  KjBadgeComponent,
  KjButtonComponent,
  KjButtonGroupComponent,
  KjCard,
  KjCardContent,
  KjCardHeader,
  KjCardTitle,
  KjCellTemplate,
  KjCheckboxComponent,
  KjDividerComponent,
  KjFieldComponent,
  KjFieldErrorComponent,
  KjFieldLabelComponent,
  KjInputComponent,
  KjKbdComponent,
  KjLinkComponent,
  KjListComponent,
  KjListItemComponent,
  KjNumberInputComponent,
  KjOptionComponent,
  KjProgressBarComponent,
  KjRadioComponent,
  KjRadioGroupComponent,
  KjSelectComponent,
  KjSpinnerComponent,
  KjStepComponent,
  KjStepLabelComponent,
  KjStepperComponent,
  KjTabComponent,
  KjTabListComponent,
  KjTabPanelComponent,
  KjTableComponent,
  KjStat,
  KjTree,
  KjTableEmptyTemplate,
  KjTableLoadingTemplate,
  KjTabsComponent,
  KjTextareaComponent,
  KjToggleComponent,
} from "@kouji-ui/components";
import { kjColumn } from "@kouji-ui/core";
import * as bindApi from "@getorrery/bind";
import { BindError, type Json, bindChecked, catalogIds, ready, textForm } from "@getorrery/bind";
import type { CatalogNode, Column, FormField, SurfaceKind, TableRow, TreeNode, UiDoc } from "@getorrery/protocol";

import { type DataRoot, dataAt } from "./data";
import { OrreryMarkdownComponent } from "./markdown.component";

import { type SurfaceLike, OrrerySurfaceComponent } from "./surface.component";

/** The components' data, by owner then id: what `orrery-component` binds. The chat provides it. */
export const CATALOG_DATA = new InjectionToken<Signal<DataRoot>>("orrery.catalogData");
/** Touch targets (the phone, Phone-03): controls take 44px. */
export const CATALOG_TOUCH = new InjectionToken<Signal<boolean>>("orrery.catalogTouch");

// ── The binder ──────────────────────────────────────────────────────────────

/** `ready` once the WebAssembly binder loaded; its error when it did not; else `loading`. */
const binder = signal<string>(loaded() ? "ready" : "loading");

function loaded(): boolean {
  try {
    catalogIds();
    return true;
  } catch {
    return false;
  }
}

/** Start loading the binder (once; later calls share it). Components draw their loading state until it resolves. */
export function loadBinder(): Promise<void> {
  if (binder() === "ready") return Promise.resolve();
  const p = ready();
  p.then(
    () => binder.set("ready"),
    (e: unknown) => binder.set(e instanceof Error ? e.message : String(e)),
  );
  return p;
}

// ── Binding ─────────────────────────────────────────────────────────────────

/** What a component node is, bound. */
export type Bound =
  | { k: "loading" }
  | { k: "hidden" }
  | { k: "refused"; why: string }
  | { k: "node"; node: CatalogNode; stale?: { why: string; at: number } };

/** Bind a component's structure (`doc.components[component]`) to its data. */
export function bindComponent(doc: UiDoc, component: string, data: Json, nowMs = Date.now()): Bound {
  const structure = doc.components?.[component];
  if (structure === undefined) return { k: "loading" };
  try {
    const n = bindChecked(structure as Json, data, { nowMs });
    return n === null ? { k: "hidden" } : { k: "node", node: n as CatalogNode };
  } catch (e) {
    return { k: "refused", why: e instanceof BindError ? e.toString() : String(e) };
  }
}

/** The owner of a component, from its name: `ci-watch.panel` is `ci-watch`'s, `agent#x` the agent's. */
export function componentOwner(component: string): string {
  return component.split(/[.#]/)[0] || component;
}

/** `14s ago`, `2m ago`, `1h ago`: how old the drawn data is. */
function age(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s}s ago` : s < 3600 ? `${Math.floor(s / 60)}m ago` : `${Math.floor(s / 3600)}h ago`;
}

// ── Pure helpers (exported for the specs) ────────────────────────────────────

/**
 * The table columns that fit `width` px at `minPx` each: the lowest `priority`
 * drops first (a column without one, last), then the rightmost; the first
 * column never drops. `null` width (not measured yet): every column.
 */
export function tableColumnsFor(cols: readonly Column[], width: number | null, minPx = 96): number[] {
  const all = cols.map((_, i) => i);
  if (width == null) return all;
  const fit = Math.max(1, Math.floor(width / minPx));
  if (cols.length <= fit) return all;
  const pr = (c: Column | undefined) => (c === undefined || typeof c === "string" ? Infinity : (c.priority ?? Infinity));
  const order = all.slice(1).sort((a, b) => pr(cols[a]) - pr(cols[b]) || b - a);
  const drop = new Set(order.slice(0, cols.length - fit));
  return all.filter((i) => !drop.has(i));
}

/**
 * A wrapped row's fit, from its children's `offsetTop`s: how many sit on the
 * first `maxRows` lines, and the height those lines take (`null`: all fit).
 */
export function rowFit(tops: readonly number[], maxRows: number): { shown: number; height: number | null } {
  const lines = [...new Set(tops)].sort((a, b) => a - b);
  const max = Math.max(maxRows, 1);
  if (lines.length <= max) return { shown: tops.length, height: null };
  const cut = lines[max]!;
  return { shown: tops.filter((t) => t < cut).length, height: cut - lines[0]! };
}

const ROWS_OF = ["children", "items", "rows", "files", "lines", "nodes"] as const;

/**
 * A band row (plan 42 W0.2): the component's first `max` rows, then how many
 * more. Rows are a node's children, items, rows, files, lines or nodes; a
 * container with one child is looked through. A `row`'s children are one line.
 */
export function clipRows(n: CatalogNode, max = 3): { node: CatalogNode; more: number } {
  if (n.type === "row") return { node: n, more: 0 };
  const o = n as unknown as Record<string, unknown>;
  for (const k of ROWS_OF) {
    const v = o[k];
    if (!Array.isArray(v)) continue;
    if (k === "children" && v.length === 1) {
      const inner = clipRows(v[0] as CatalogNode, max);
      return inner.more === 0 ? { node: n, more: 0 } : { node: { ...o, children: [inner.node] } as unknown as CatalogNode, more: inner.more };
    }
    return v.length > max ? { node: { ...o, [k]: v.slice(0, max) } as unknown as CatalogNode, more: v.length - max } : { node: n, more: 0 };
  }
  return { node: n, more: 0 };
}

/** A stat's change, with the arrow that carries its direction without colour. */
export function changeArrow(change: string): string {
  return /^\+/.test(change) ? "▲" : /^[-−]/.test(change) ? "▼" : "";
}

/** Epoch ms as local `HH:MM:SS`. */
function hms(ms: number): string {
  const d = new Date(ms);
  const p = (x: number) => String(x).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

/** `@getorrery/bind`'s `matchPattern` (Rust regex, decision 0095). Not exported yet, or an invalid pattern: not checked here (the owner checks). */
function matchesPattern(pattern: string, value: string): boolean {
  const m = (bindApi as unknown as { matchPattern?: (p: string, v: string) => boolean }).matchPattern;
  if (typeof m !== "function") return true;
  try {
    return m(pattern, value);
  } catch {
    return true;
  }
}

const LEVEL: Record<string, [string, string]> = { error: ["✗", "error"], warn: ["!", "warn"], info: ["●", "info"], debug: ["·", "debug"] };
const FILE_LETTER: Record<string, [string, string]> = {
  added: ["A", "var(--sem-add)"],
  deleted: ["D", "var(--sem-del)"],
  renamed: ["R", "var(--sem-live)"],
  modified: ["M", "var(--sem-attn)"],
};
const TASK_GLYPH: Record<string, string> = { done: "✓", running: "●", failed: "✗", cancelled: "■", pending: "○" };

interface TCell {
  text: string;
  style: string | null;
}
interface TreeItem {
  id: string;
  label: string;
  children?: TreeItem[];
}
/** kouji-ui's column definitions for the table component. */
type KjColumns = ReturnType<typeof kjColumn<TRow>>[];
interface TRow {
  i: number;
  key: string | null;
  cells: TCell[];
}

// ── Local view state ────────────────────────────────────────────────────────

/** One component's local state, by control handle: never sent. */
export class CatalogView {
  readonly tabs = signal<Readonly<Record<string, string>>>({});
  readonly open = signal<Readonly<Record<string, boolean>>>({});
  readonly cursor = signal<Readonly<Record<string, string>>>({});
  /** What was typed or chosen and not sent: a textarea's text, a form field's (`<form>/<name>`), a question's. */
  readonly values = signal<Readonly<Record<string, unknown>>>({});
  /** What the last submit found wrong with a form field, until it is edited. */
  readonly errors = signal<Readonly<Record<string, string | null>>>({});

  set(which: "tabs" | "cursor", h: string, v: string): void;
  set(which: "open", h: string, v: boolean): void;
  set(which: "values", h: string, v: unknown): void;
  set(which: "errors", h: string, v: string | null): void;
  set(which: "tabs" | "open" | "cursor" | "values" | "errors", h: string, v: unknown): void {
    const s = this[which] as unknown as { update(f: (m: Record<string, unknown>) => Record<string, unknown>): void };
    s.update((m) => ({ ...m, [h]: v }));
  }
}

type N<T extends string> = Extract<CatalogNode, { type: T }>;

/** A tone's glyph: it carries the tone without colour. */
const TONE_GLYPH: Record<string, string> = { success: "✓", error: "✗", warning: "!", info: "●", neutral: "–" };
const ALERT_GLYPH: Record<string, string> = { success: "✓", error: "✗", warning: "!", info: "ⓘ" };
const TONE_INK: Record<string, string> = { success: "var(--sem-add)", warning: "var(--sem-attn)", info: "var(--sem-live)", neutral: "var(--ink-3)" };

// ── One bound node ──────────────────────────────────────────────────────────

@Component({
  selector: "orrery-catalog-node",
  standalone: true,
  imports: [
    NgTemplateOutlet,
    KjAccordionComponent,
    KjAccordionContentComponent,
    KjAccordionItemComponent,
    KjAlertComponent,
    KjAlertDescriptionComponent,
    KjAlertIconComponent,
    KjAlertTitleComponent,
    KjBadgeComponent,
    KjButtonComponent,
    KjCard,
    KjCardContent,
    KjCardHeader,
    KjCardTitle,
    KjDividerComponent,
    KjKbdComponent,
    KjLinkComponent,
    KjListComponent,
    KjListItemComponent,
    KjSpinnerComponent,
    KjTabComponent,
    KjTabListComponent,
    KjTabPanelComponent,
    KjTabsComponent,
    KjButtonGroupComponent,
    KjCellTemplate,
    KjCheckboxComponent,
    KjFieldComponent,
    KjFieldErrorComponent,
    KjFieldLabelComponent,
    KjInputComponent,
    KjNumberInputComponent,
    KjOptionComponent,
    KjProgressBarComponent,
    KjRadioComponent,
    KjRadioGroupComponent,
    KjSelectComponent,
    KjStepComponent,
    KjStepLabelComponent,
    KjStepperComponent,
    KjTableComponent,
    KjStat,
    KjTree,
    KjTableEmptyTemplate,
    KjTableLoadingTemplate,
    KjTextareaComponent,
    KjToggleComponent,
    OrreryMarkdownComponent,
    OrrerySurfaceComponent,
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-type]": "n().type", "[style.flex]": "flex()" },
  template: `
    @switch (n().type) {
      @case ("button") {
        <kj-button [kjVariant]="buttonVariant()" [kjSize]="touch() ? 'lg' : 'sm'" [kjDisabled]="!!nd('button').disabled" (click)="act(nd('button').action, null)">
          @if (nd("button").tone === "danger") {<span aria-hidden="true">! </span>}{{ nd("button").label }}
        </kj-button>
      }
      @case ("list") {
        @if (nd("list").items.length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('list') }" />
        } @else if (listStyle() === "select") {
          <kj-list [divided]="true" [hoverable]="true" [arrowNavigation]="true">
            @for (it of nd("list").items; track it.value) {
              <kj-list-item [active]="it.value === cursor()" [disabled]="!!it.disabled">
                <button type="button" class="opt" [attr.aria-current]="it.value === cursor() ? 'true' : null" [disabled]="!!it.disabled" (click)="choose(it.value)">
                  <span class="lab">{{ it.label }}</span>
                  @if (it.detail) {<small>{{ it.detail }}</small>}
                </button>
              </kj-list-item>
            }
          </kj-list>
          @if (nd("list").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        } @else {
          <kj-list [as]="listStyle() === 'number' ? 'ol' : 'ul'" class="plain" [attr.data-style]="listStyle()">
            @for (it of nd("list").items; track it.value) {
              <kj-list-item [disabled]="!!it.disabled"><span class="lab">{{ it.label }}</span>@if (it.detail) {<small>{{ it.detail }}</small>}</kj-list-item>
            }
          </kj-list>
          @if (nd("list").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("command") {
        <div class="cmd" [attr.data-state]="cmdState()">
          <div class="cmd-h">
            <span class="p" aria-hidden="true">$</span><span class="line">{{ nd("command").line }}</span>
            @if (cmdBadge(); as b) {
              <kj-badge class="exit" [variant]="b.variant" size="sm" [fg]="b.fg">{{ b.text }}</kj-badge>
            }
          </div>
          @if (cmdOutput()) {<pre class="out">{{ cmdOutput() }}</pre>}
        </div>
      }
      @case ("collapsible") {
        <kj-accordion type="single" [value]="open() ? handle() : ''" (valueChange)="toggled($event)">
          <kj-accordion-item [value]="handle()" [label]="nd('collapsible').title">
            <kj-accordion-content>
              <div class="col">
                @for (c of nd("collapsible").children ?? []; track $index) {
                  <orrery-catalog-node [n]="c" [path]="path() + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
                } @empty {
                  <span class="dim">empty</span>
                }
              </div>
            </kj-accordion-content>
          </kj-accordion-item>
        </kj-accordion>
      }
      @case ("row") {
        @if (buttonRow()) {
          <kj-button-group class="btns" kjAriaLabel="actions">
            @for (c of nd("row").children ?? []; track $index) {
              <orrery-catalog-node [n]="c" [path]="path() + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
            }
          </kj-button-group>
        } @else {
          <div class="rowfit">
            <div #measure class="row" [style.gap.px]="gap(2)" [attr.data-wrap]="nd('row').wrap ? '' : null" [style.max-height.px]="rowClip()?.height ?? null">
              @for (c of nd("row").children ?? []; track $index) {
                <orrery-catalog-node [n]="c" [path]="path() + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
              }
            </div>
            @if (rowMore() > 0) {<span class="dim more">+{{ rowMore() }} more</span>}
          </div>
        }
      }
      @case ("column") {
        <div class="col" [style.gap.px]="gap(2)">
          @for (c of columnKids(); track $index) {
            <orrery-catalog-node [n]="c" [path]="path() + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
          }
          @if (columnMore() > 0) {<span class="dim more">+{{ columnMore() }} more</span>}
        </div>
      }
      @case ("box") {
        <kj-card variant="outline">
          @if (nd("box").title) {
            <kj-card-header><kj-card-title>{{ nd("box").title }}</kj-card-title></kj-card-header>
          }
          <kj-card-content>
            <div class="col">
              @for (c of nd("box").children ?? []; track $index) {
                <orrery-catalog-node [n]="c" [path]="path() + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
              }
            </div>
          </kj-card-content>
        </kj-card>
      }
      @case ("divider") {
        @if (nd("divider").label) {
          <kj-divider kjAlign="center">{{ nd("divider").label }}</kj-divider>
        } @else {
          <kj-divider />
        }
      }
      @case ("tabs") {
        <kj-tabs [value]="tab()" (valueChange)="view().set('tabs', handle(), $event)">
          <kj-tab-list>
            @for (t of nd("tabs").tabs; track t.key) {
              <kj-tab [value]="t.key">{{ t.label }}</kj-tab>
            }
          </kj-tab-list>
          @for (t of nd("tabs").tabs; track t.key; let i = $index) {
            <kj-tab-panel [value]="t.key">
              <div class="col">
                @for (c of t.children ?? []; track $index) {
                  <orrery-catalog-node [n]="c" [path]="path() + '/tabs/' + i + '/children/' + $index" [view]="view()" (act)="act$.emit($event)" />
                }
              </div>
            </kj-tab-panel>
          }
        </kj-tabs>
      }
      @case ("heading") {
        <div class="h" role="heading" [attr.aria-level]="level()" [attr.data-level]="level()">{{ nd("heading").text }}</div>
      }
      @case ("text") {
        <p class="text" [attr.data-style]="nd('text').style ?? null">
          @for (s of nd("text").spans ?? []; track $index) {
            @switch (s.style) {
              @case ("bold") {<b>{{ s.text }}</b>}
              @case ("dim") {<span class="dim">{{ s.text }}</span>}
              @case ("elapsed") {<span class="dim mono">{{ s.text }}</span>}
              @case ("code") {<code>{{ s.text }}</code>}
              @case ("kbd") {<kj-kbd kjSize="xs">{{ s.text }}</kj-kbd>}
              @case ("file") {<kj-link class="file" kjUnderline="always" kjSize="inherit" [kjHref]="s.text" [title]="s.text" (click)="openFile($event, s.text)">{{ s.text }}</kj-link>}
              @default {<span>{{ s.text }}</span>}
            }
          } @empty {
            {{ nd("text").value }}
          }
        </p>
      }
      @case ("badge") {
        <kj-badge [variant]="nd('badge').tone === 'error' ? 'destructive' : 'outline'" size="sm" [fg]="ink(nd('badge').tone)">
          <span aria-hidden="true">{{ glyph(nd("badge").tone) }}</span> {{ nd("badge").text }}
        </kj-badge>
      }
      @case ("callout") {
        <kj-alert [kjVariant]="nd('callout').tone === 'neutral' ? 'info' : nd('callout').tone" kjSize="sm">
          <kj-alert-icon>{{ alertGlyph() }}</kj-alert-icon>
          @if (nd("callout").title) {<kj-alert-title>{{ nd("callout").title }}</kj-alert-title>}
          <kj-alert-description>{{ nd("callout").text }}</kj-alert-description>
        </kj-alert>
      }
      @case ("kv") {
        @if (nd("kv").items.length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('kv') }" />
        } @else {
          <dl class="kv">
            @for (it of nd("kv").items; track $index) {
              <dt>{{ it.label }}</dt><dd [title]="it.value">{{ it.value }}</dd>
            }
          </dl>
          @if (nd("kv").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("link") {
        <span class="link">
          <kj-link [kjHref]="nd('link').href" [kjExternal]="true" [kjAriaLabel]="nd('link').label + ', opens ' + nd('link').href" [title]="nd('link').href" (click)="openLink($event)">{{ nd("link").label }}</kj-link>
          @if (nd("link").href !== nd("link").label) {<span class="target">{{ nd("link").href }}</span>}
        </span>
      }
      @case ("code") {
        <figure class="code">
          <figcaption class="code-h"><span class="lang">{{ nd("code").language ?? "text" }}</span></figcaption>
          <pre tabindex="0" [attr.aria-label]="(nd('code').language ?? 'code') + ', ' + codeLines().length + ' lines'">@for (l of codeLines(); track l.n) {<span class="cl" [attr.data-hl]="l.hl ? '' : null">@if (nd("code").lineNumbers) {<span class="ln" aria-hidden="true">{{ l.n }}</span>}<span class="src">{{ l.text }}</span></span>}</pre>
        </figure>
      }
      @case ("markdown") {
        <orrery-markdown [source]="nd('markdown').value" [streaming]="nd('markdown').complete === false" />
      }
      @case ("table") {
        <div #measure class="tbl" [attr.data-action]="nd('table').rowAction ? '' : null">
          <kj-table kjDensity="compact" kjVariant="clean" [kjData]="tableRows()" [kjColumns]="tableCols()" [kjGetRowId]="rowId" [kjLoading]="!!nd('table').loading" (rowClick)="rowChosen($any($event).row)">
            @for (c of tableShown(); track c.i) {
              <ng-template [kjCellTemplate]="'c' + c.i" let-row>
                <span class="cell" [attr.data-align]="c.align" [attr.data-style]="$any(row).cells[c.i]?.style ?? null">{{ $any(row).cells[c.i]?.text ?? "" }}</span>
              </ng-template>
            }
            <ng-template kjEmptyTemplate><div class="empty">{{ nd("table").empty ?? "Nothing yet" }}</div></ng-template>
            <ng-template kjLoadingTemplate><ng-container [ngTemplateOutlet]="loadingRow" /></ng-template>
          </kj-table>
        </div>
      }
      @case ("tree") {
        @if (nd("tree").nodes.length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('tree') }" />
        } @else {
          <kj-tree class="tree" [attr.data-action]="nd('tree').action ? '' : null" [nodes]="tree().items" [expanded]="treeOpen()" ariaLabel="tree" (expandedChange)="treeToggled($event)" (activate)="treeChosen($event.id)" />
          @if (nd("tree").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("stream") {
        @if ((nd("stream").lines ?? []).length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('stream') }" />
        } @else {
          <div class="stream" role="log" [attr.aria-label]="nd('stream').id">
            @for (l of nd("stream").lines ?? []; track $index) {
              <div class="sl" [attr.data-level]="l.level ?? null">
                @if (l.ts != null) {<time class="ts" [attr.datetime]="iso(l.ts)">{{ hms(l.ts) }}</time>}
                @if (l.level) {<span class="lv"><span aria-hidden="true">{{ levelOf(l.level)[0] }}</span> {{ levelOf(l.level)[1] }}</span>}
                <span class="lt">{{ l.text }}</span>
              </div>
            }
          </div>
          @if (nd("stream").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("stat") {
        <kj-stat class="stat" [label]="nd('stat').label" [value]="nd('stat').value" [change]="nd('stat').change ?? ''" [direction]="direction(nd('stat').change)" [tone]="nd('stat').tone ?? 'neutral'" [emptyText]="nd('stat').empty ?? 'Nothing yet'" [loading]="!!nd('stat').loading && nd('stat').value === ''" />
      }
      @case ("files") {
        @if (nd("files").files.length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('files') }" />
        } @else {
          <kj-list [divided]="true" [hoverable]="!!nd('files').action" [arrowNavigation]="true">
            @for (f of nd("files").files; track f.path) {
              <kj-list-item>
                <button type="button" class="opt frow" [attr.data-status]="f.status" [disabled]="!nd('files').action" (click)="act(nd('files').action, f.path)">
                  <kj-badge variant="outline" size="sm" [fg]="fileLetter(f.status)[1]" [attr.title]="f.status">{{ fileLetter(f.status)[0] }}</kj-badge>
                  <span class="path" [title]="f.path"><bdi>{{ f.path }}</bdi></span>
                  <span class="nums">
                    @if (f.add != null) {<span class="add">+{{ f.add }}</span>&ngsp;}
                    @if (f.del != null) {<span class="del">−{{ f.del }}</span>}
                  </span>
                </button>
              </kj-list-item>
            }
          </kj-list>
          @if (nd("files").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("task") {
        @if (nd("task").items.length === 0) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('task') }" />
        } @else if (nd("task").style === "pipeline") {
          <kj-stepper class="pipe" kjOrientation="vertical" [kjActiveStep]="taskActive()">
            @for (it of nd("task").items; track $index) {
              <kj-step [kjStepCompleted]="it.status === 'done'" [kjStepError]="it.status === 'failed'" [attr.data-status]="it.status">
                <kj-step-label><span class="g" aria-hidden="true">{{ taskGlyph(it.status) }}</span> {{ it.label }}<span class="sr"> ({{ it.status }})</span></kj-step-label>
              </kj-step>
            }
          </kj-stepper>
          @if (nd("task").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        } @else {
          <kj-list class="plain tasks">
            @for (it of nd("task").items; track $index) {
              <kj-list-item [attr.data-status]="it.status"><span class="g" aria-hidden="true">{{ taskGlyph(it.status) }}</span><span class="lab">{{ it.label }}</span><span class="sr"> ({{ it.status }})</span></kj-list-item>
            }
          </kj-list>
          @if (nd("task").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("form") {
        <form class="form" novalidate (submit)="$event.preventDefault(); submitForm()">
          @for (f of nd("form").fields; track f.name) {
            <kj-field [kjInvalid]="!!fieldError(f)" [kjRequired]="f.required" [attr.data-field]="f.name">
              @if (kindOf(f) !== "bool" || f.style === "toggle") {
                <kj-field-label>{{ f.label }}</kj-field-label>
              }
              @switch (kindOf(f)) {
                @case ("bool") {
                  @if (f.style === "toggle") {
                    <kj-toggle appearance="switch" size="sm" [pressed]="fieldVal(f) === true" [ariaLabel]="f.label" (pressedChange)="setField(f, $event)" />
                  } @else {
                    <kj-checkbox [checked]="fieldVal(f) === true" (checkedChange)="setField(f, $event)">{{ f.label }}</kj-checkbox>
                  }
                }
                @case ("choice") {
                  @if (f.style === "radio" && !f.multi) {
                    <kj-radio-group [value]="fieldVal(f)" [ariaLabel]="f.label" (valueChange)="setField(f, $event)">
                      @for (c of choicesOf(f); track c.value) {<kj-radio [value]="c.value">{{ c.label }}</kj-radio>}
                    </kj-radio-group>
                  } @else {
                    <kj-select [multiple]="!!f.multi" [placeholder]="f.placeholder ?? ''" kjSize="sm" [value]="fieldVal(f)" (valueChange)="setField(f, $event)">
                      @for (c of choicesOf(f); track c.value) {<kj-option [value]="c.value" [kjLabel]="c.label">{{ c.label }}</kj-option>}
                    </kj-select>
                  }
                }
                @case ("number") {
                  <kj-number-input kjSize="sm" [kjValue]="numVal(f)" [kjMin]="f.min ?? minNum" [kjMax]="f.max ?? maxNum" [kjStep]="f.step ?? 1" [kjAllowEmpty]="true" [kjAllowDecimals]="decimals(f)" [kjPlaceholder]="f.placeholder ?? ''" [kjAriaLabel]="f.label" (kjValueChange)="setField(f, $event)" />
                }
                @default {
                  <kj-input size="sm" [type]="kindOf(f) === 'secret' ? 'password' : 'text'" [value]="strVal(f)" [placeholder]="f.placeholder ?? ''" [ariaLabel]="f.label" [invalid]="!!fieldError(f)" [autocomplete]="kindOf(f) === 'secret' ? 'off' : 'on'" (input)="setField(f, $any($event.target).value)" />
                }
              }
              @if (fieldError(f); as e) {<kj-field-error>{{ e }}</kj-field-error>}
            </kj-field>
          }
          <div><kj-button kjType="submit" kjVariant="default" [kjSize]="touch() ? 'lg' : 'sm'">{{ nd("form").submit || "Submit" }}</kj-button></div>
        </form>
      }
      @case ("textarea") {
        <kj-field class="ta">
          @if (nd("textarea").label) {<kj-field-label>{{ nd("textarea").label }}</kj-field-label>}
          <kj-textarea [kjValue]="taText()" [kjPlaceholder]="nd('textarea').placeholder ?? ''" [kjRows]="nd('textarea').rows ?? 3" (input)="view().set('values', handle(), $any($event.target).value)" (keydown)="taKey($event)" />
          <div class="ta-f">
            <span class="dim">{{ chord }} sends</span>
            <kj-button kjVariant="default" [kjSize]="touch() ? 'lg' : 'sm'" (click)="sendText()">Send</kj-button>
          </div>
        </kj-field>
      }
      @case ("question") {
        <div class="question">
          <div class="prompt">{{ nd("question").prompt }}</div>
          @if ((nd("question").choices ?? []).length > 0) {
            @if (nd("question").multi) {
              <div class="picks" role="group" [attr.aria-label]="nd('question').prompt">
                @for (c of nd("question").choices ?? []; track c.value) {
                  <kj-checkbox [checked]="picked(c.value)" (checkedChange)="pick(c.value, $event)">{{ c.label }}</kj-checkbox>
                }
              </div>
              <div><kj-button kjVariant="default" [kjSize]="touch() ? 'lg' : 'sm'" (click)="answerMany()">Send</kj-button></div>
            } @else {
              <kj-button-group class="btns" [kjAriaLabel]="nd('question').prompt">
                @for (c of nd("question").choices ?? []; track c.value) {
                  <kj-button [kjVariant]="c.value === nd('question').default ? 'default' : 'outline'" [kjSize]="touch() ? 'lg' : 'sm'" (click)="act('answer', c.value)">{{ c.label }}</kj-button>
                }
              </kj-button-group>
            }
          }
          @if (nd("question").free || (nd("question").choices ?? []).length === 0) {
            <form class="free" (submit)="$event.preventDefault(); answerText()">
              <kj-input size="sm" [value]="strAt(handle())" placeholder="Type an answer" ariaLabel="Your answer" (input)="view().set('values', handle(), $any($event.target).value)" />
              <kj-button kjType="submit" kjVariant="outline" [kjSize]="touch() ? 'lg' : 'sm'">Send</kj-button>
            </form>
          }
        </div>
      }
      @case ("progress") {
        <div class="progress">
          @if (nd("progress").total == null) {
            <kj-spinner kjSize="xs" [kjAriaLabel]="nd('progress').label" /><span class="label">{{ nd("progress").label }}</span>
          } @else {
            <span class="label">{{ nd("progress").label }}</span>
            <kj-progress-bar kjSize="sm" [kjValue]="nd('progress').done ?? 0" [kjMax]="nd('progress').total || 1" [kjAriaLabel]="nd('progress').label" />
            <span class="count">{{ nd("progress").done ?? 0 }}/{{ nd("progress").total }}</span>
          }
        </div>
      }
      @case ("chart") {
        @if (chartEmpty()) {
          <ng-container [ngTemplateOutlet]="emptyOrLoading" [ngTemplateOutletContext]="{ $implicit: nd('chart') }" />
        } @else {
          <orrery-surface [surface]="asSurface()" />
          @if (nd("chart").loading) {<ng-container [ngTemplateOutlet]="loadingRow" />}
        }
      }
      @case ("image") {<orrery-surface [surface]="asSurface()" />}
      @case ("raster") {<orrery-surface [surface]="asSurface()" />}
      @case ("diff") {<orrery-surface [surface]="asSurface()" />}
      @case ("custom") {
        @if (nd("custom").fallback; as fb) {
          <orrery-catalog-node [n]="fb" [path]="path() + '/fallback'" [view]="view()" (act)="act$.emit($event)" />
        } @else {
          <pre class="textform">{{ fallbackText() }}</pre>
        }
      }
      @default {
        <!-- a kind newer than this build: its text form (decision 0086) -->
        <pre class="textform">{{ fallbackText() }}</pre>
      }
    }

    <ng-template #loadingRow>
      <span class="loading" role="status"><kj-spinner kjSize="xs" kjAriaLabel="loading" /> loading…</span>
    </ng-template>
    <ng-template #emptyOrLoading let-d>
      @if (d.loading) {
        <span class="loading" role="status"><kj-spinner kjSize="xs" kjAriaLabel="loading" /> loading…</span>
      } @else {
        <div class="empty">{{ d.empty ?? "Nothing yet" }}</div>
      }
    </ng-template>
  `,
  styles: [
    `
      :host { display: block; min-width: 0; font-size: 13px; color: var(--ink-2); }
      :host([data-type="row"]), :host([data-type="button"]), :host([data-type="badge"]), :host([data-type="link"]) { display: block; }
      .row { display: flex; align-items: center; min-width: 0; }
      .row[data-wrap] { flex-wrap: wrap; }
      .col { display: flex; flex-direction: column; min-width: 0; }
      .dim { color: var(--ink-4); }
      .mono { font-family: var(--font-mono); font-size: 12px; }
      .more { font: 12px var(--font-mono); }
      .opt { all: unset; box-sizing: border-box; display: flex; align-items: center; gap: 8px; width: 100%; min-height: 30px; cursor: pointer; color: var(--ink-2); }
      .opt[aria-current="true"] { color: var(--ink); }
      .opt:disabled { cursor: default; color: var(--ink-4); }
      .opt:focus-visible { outline: 1px solid var(--ui-focus, var(--accent)); outline-offset: 1px; box-shadow: var(--ui-ring, none); }
      small { margin-left: auto; padding-left: 12px; color: var(--ink-4); font: 11.5px var(--font-mono); }
      .plain small { margin-left: 8px; }
      .cmd { border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel-2); overflow: hidden; font: 12px/1.6 var(--font-mono); }
      .cmd-h { display: flex; align-items: center; gap: 8px; padding: 6px 10px; color: var(--ink); }
      .cmd-h .p { color: var(--ink-4); }
      .cmd-h .line { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .cmd-h .exit { margin-left: auto; }
      .out { margin: 0; padding: 8px 10px; border-top: 1px solid var(--hair); color: var(--ink-2); white-space: pre; overflow-x: auto; }
      .h { margin: 0; color: var(--ink); font-weight: 600; }
      .h[data-level="1"] { font-size: 18px; letter-spacing: -.3px; }
      .h[data-level="2"] { font-size: 15px; }
      .h[data-level="3"] { font-size: 13px; color: var(--ink-2); text-transform: uppercase; letter-spacing: 1px; }
      .text { margin: 0; line-height: 1.75; overflow-wrap: anywhere; }
      .text b { color: var(--ink); font-weight: 600; }
      .text code { font: 12px var(--font-mono); padding: 1px 5px; border-radius: 4px; background: var(--panel-3); color: var(--accent-ink); }
      .text[data-style="muted"] { color: var(--ink-3); }
      .text[data-style="error"] { color: var(--sem-del); }
      .text[data-style="success"] { color: var(--sem-add); }
      .text[data-style="warning"] { color: var(--sem-attn); }
      .text[data-style="code"], .text[data-style="emphasis"] { font-family: var(--font-mono); color: var(--accent-ink); }
      .file { font-family: var(--font-mono); font-size: 12px; }
      :host([data-type="kv"]) { container-type: inline-size; }
      .kv { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 4px 14px; margin: 0; }
      .kv dt { color: var(--ink-3); }
      .kv dd { margin: 0; color: var(--ink); font: 12px var(--font-mono); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      /* narrow (a pane, the phone): keys stack over values */
      @container (max-width: 320px) {
        .kv { grid-template-columns: minmax(0, 1fr); gap: 0; }
        .kv dd { margin-bottom: 6px; white-space: normal; overflow-wrap: anywhere; }
      }
      .link { display: inline-flex; flex-wrap: wrap; align-items: baseline; gap: 6px; max-width: 100%; }
      .target { color: var(--ink-4); font: 11.5px var(--font-mono); overflow-wrap: anywhere; }
      .code { margin: 0; border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel-2); overflow: hidden; font: 12px/20px var(--font-mono); }
      .code-h { display: flex; align-items: center; height: 26px; padding: 0 10px; border-bottom: 1px solid var(--hair); color: var(--ink-3); font-size: 11.5px; }
      .code-h .lang { margin-left: auto; padding: 0 6px; border: 1px solid var(--hair-2, var(--hair)); border-radius: 3px; color: var(--ink-2); }
      .code pre { margin: 0; padding: 4px 0; overflow-x: auto; }
      .code pre:focus-visible { outline: 1px solid var(--ui-focus, var(--accent)); outline-offset: -1px; }
      .cl { display: flex; white-space: pre; color: var(--ink-2); padding-right: 10px; }
      .cl[data-hl] { background: var(--ui-sel, color-mix(in oklch, var(--accent), transparent 88%)); box-shadow: inset 2px 0 0 var(--ui-ind, var(--accent)); }
      .ln { width: 34px; flex: none; padding-right: 10px; text-align: right; color: var(--ink-4); }
      .cl[data-hl] .ln { color: var(--ui-ink, var(--accent-ink)); }
      .src { padding-left: 10px; }
      .ln + .src { padding-left: 0; }
      .empty { padding: 12px 8px; color: var(--ink-3); font-size: 12.5px; text-align: center; }
      .loading { display: inline-flex; align-items: center; gap: 8px; color: var(--ink-3); font: 12px var(--font-mono); }
      .textform { margin: 0; font: 12px/18px var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; }
      .rowfit { display: flex; align-items: flex-start; gap: 8px; min-width: 0; }
      .rowfit > .row { flex: 1; min-width: 0; overflow: hidden; }
      .btns { flex-wrap: wrap; }
      .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
      .cell { display: block; }
      .cell[data-align="right"] { text-align: right; font-variant-numeric: tabular-nums; }
      .cell[data-align="center"] { text-align: center; }
      .cell[data-style="muted"] { color: var(--ink-3); }
      .cell[data-style="error"] { color: var(--sem-del); }
      .cell[data-style="success"] { color: var(--sem-add); }
      .cell[data-style="warning"] { color: var(--sem-attn); }
      .cell[data-style="code"], .cell[data-style="emphasis"] { font-family: var(--font-mono); color: var(--accent-ink); }
      .tbl[data-action] ::ng-deep tbody tr, .tree[data-action] ::ng-deep .kj-tree-row { cursor: pointer; }
      .stream { font: 12px/18px var(--font-mono); max-height: 240px; overflow: auto; }
      .sl { display: flex; gap: 8px; white-space: pre; color: var(--ink-2); }
      .sl .ts { color: var(--ink-4); }
      .sl .lv { flex: none; width: 52px; color: var(--ink-3); }
      .sl[data-level="error"] .lv, .sl[data-level="error"] .lt { color: var(--sem-del); }
      .sl[data-level="warn"] .lv { color: var(--sem-attn); }
      .sl[data-level="info"] .lv { color: var(--sem-live); }
      .sl[data-level="debug"] .lt { color: var(--ink-3); }
      .lt { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
      .frow { gap: 8px; font: 12px var(--font-mono); }
      .frow .path { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; direction: rtl; text-align: left; }
      .frow[data-status="deleted"] .path { color: var(--ink-4); text-decoration: line-through; }
      .nums { display: inline-flex; gap: 6px; }
      .add { color: var(--sem-add); }
      .del { color: var(--sem-del); }
      .g { display: inline-block; width: 16px; color: var(--ink-4); }
      [data-status="done"] .g { color: var(--sem-add); }
      [data-status="running"] .g { color: var(--sem-live); }
      [data-status="failed"] .g { color: var(--sem-del); }
      .tasks kj-list-item { font: 12px/20px var(--font-mono); }
      .form, .question { display: flex; flex-direction: column; gap: 10px; }
      .prompt { font-weight: 500; color: var(--ink); }
      .picks { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
      .free { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
      .free kj-input { flex: 1; min-width: 140px; }
      .ta-f { display: flex; align-items: center; justify-content: flex-end; gap: 10px; margin-top: 6px; font-size: 12px; }
      .progress { display: grid; grid-template-columns: auto minmax(60px, 1fr) auto; gap: 10px; align-items: center; font: 12px var(--font-mono); }
    `,
  ],
})
export class OrreryCatalogNodeComponent {
  readonly n = input.required<CatalogNode>();
  /** Its JSON path in the bound tree: the handle when it has no `key`. */
  readonly path = input("");
  readonly view = input.required<CatalogView>();
  /** A committed action: `{action, value}`. */
  readonly act$ = output<{ action: string; value: unknown }>({ alias: "act" });

  protected readonly touch = inject(CATALOG_TOUCH, { optional: true }) ?? signal(false);

  protected nd<T extends CatalogNode["type"]>(_t: T): N<T> {
    return this.n() as N<T>;
  }

  protected readonly handle = computed(() => this.n().key ?? (this.path() === "" ? "/" : this.path()));
  // `0%`, not `0`: a unitless basis in the shorthand is dropped by some CSS parsers (jsdom)
  protected readonly flex = computed(() => (this.n().weight ? `${this.n().weight} 1 0%` : null));
  protected gap(def: number): number {
    return ((this.n() as { gap?: number | null }).gap ?? def) * 4;
  }

  protected readonly buttonVariant = computed(() => {
    const t = (this.n() as N<"button">).tone;
    return t === "primary" ? "default" : t === "danger" ? "destructive" : "outline";
  });

  protected readonly listStyle = computed(() => {
    const l = this.n() as N<"list">;
    return l.style ?? (l.action != null ? "select" : "bullet");
  });
  protected readonly cursor = computed(() => {
    const l = this.n() as N<"list">;
    return this.view().cursor()[this.handle()] ?? l.selected ?? null;
  });

  protected readonly open = computed(() => this.view().open()[this.handle()] ?? (this.n() as N<"collapsible">).open ?? false);
  protected toggled(v: string | string[]): void {
    const h = this.handle();
    this.view().set("open", h, Array.isArray(v) ? v.includes(h) : v === h);
  }

  protected readonly tab = computed(() => {
    const t = this.n() as N<"tabs">;
    const keys = (t.tabs ?? []).map((x) => x.key);
    const pick = this.view().tabs()[this.handle()] ?? t.selected ?? null;
    return pick !== null && keys.includes(pick) ? pick : (keys[0] ?? "");
  });

  protected readonly columnKids = computed(() => {
    const c = this.n() as N<"column">;
    const kids = c.children ?? [];
    const max = c.maxRows;
    return max != null && kids.length > Math.max(max, 1) ? kids.slice(0, Math.max(max, 1) - 1) : kids;
  });
  protected readonly columnMore = computed(() => ((this.n() as N<"column">).children ?? []).length - this.columnKids().length);

  protected readonly level = computed(() => Math.min(Math.max((this.n() as N<"heading">).level ?? 1, 1), 3));

  protected readonly cmdState = computed(() => {
    const c = this.n() as N<"command">;
    if (c.status === "running" || c.status === "pending") return "running";
    if (c.status === "failed" || (c.exit != null && c.exit !== 0)) return "error";
    if (c.status === "done" || c.exit === 0) return "ok";
    return null;
  });
  /** The exit badge: `exit 1` in the error tone, `running` live, `exit 0` ok; nothing when nothing says how it went. */
  protected readonly cmdBadge = computed(() => {
    const c = this.n() as N<"command">;
    const s = this.cmdState();
    if (s === null) return null;
    const text = c.exit != null ? `exit ${c.exit}` : s === "running" ? "● running" : s === "ok" ? "✓ done" : "✗ failed";
    return { text, variant: s === "error" ? "destructive" : "outline", fg: s === "ok" ? TONE_INK["success"]! : s === "running" ? TONE_INK["info"]! : "" };
  });
  protected readonly cmdOutput = computed(() => ((this.n() as N<"command">).output ?? "").replace(/\n+$/, ""));

  protected readonly alertGlyph = computed(() => ALERT_GLYPH[(this.n() as N<"callout">).tone] ?? "ⓘ");
  protected glyph(tone: string | null | undefined): string {
    return TONE_GLYPH[tone ?? "neutral"] ?? "–";
  }
  protected ink(tone: string | null | undefined): string {
    return TONE_INK[tone ?? "neutral"] ?? "";
  }

  protected readonly codeLines = computed(() => {
    const c = this.n() as N<"code">;
    const first = c.start ?? 1;
    const hl = new Set(c.highlight ?? []);
    return c.code.replace(/\n+$/, "").split("\n").map((text, i) => ({ n: first + i, text, hl: hl.has(first + i) }));
  });

  protected readonly fallbackText = computed(() => {
    try {
      return textForm(this.n() as unknown as Json).replace(/\n$/, "");
    } catch {
      return "";
    }
  });

  // ── Measured layout: a table's width, a wrapped row's lines ──

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly measured = viewChild<ElementRef<HTMLElement>>("measure");
  /** The table's width in px; null until measured. */
  private readonly width = signal<number | null>(null);
  protected readonly rowClip = signal<{ shown: number; height: number | null } | null>(null);

  constructor() {
    effect((onCleanup) => {
      const el = this.measured()?.nativeElement;
      if (!el || typeof ResizeObserver === "undefined") return;
      const ro = new ResizeObserver(() => this.measure(el));
      ro.observe(el);
      onCleanup(() => ro.disconnect());
    });
  }

  private measure(el: HTMLElement): void {
    const n = this.n();
    if (n.type === "table") this.width.set(el.clientWidth || null);
    else if (n.type === "row" && n.maxRows != null && n.wrap) {
      const tops = [...el.children].map((c) => (c as HTMLElement).offsetTop);
      const fit = rowFit(tops, n.maxRows);
      const was = this.rowClip();
      if (was?.shown !== fit.shown || was?.height !== fit.height) this.rowClip.set(fit);
    }
  }

  /** A row of only buttons is one `KjButtonGroup` (board ADE-16). */
  protected readonly buttonRow = computed(() => {
    const kids = (this.n() as N<"row">).children ?? [];
    return kids.length > 1 && kids.every((c) => c.type === "button");
  });
  protected readonly rowMore = computed(() => {
    const c = this.rowClip();
    return c && c.height != null ? ((this.n() as N<"row">).children ?? []).length - c.shown : 0;
  });

  // ── table ──

  private readonly cols = computed(() => (this.n() as N<"table">).columns ?? []);
  protected readonly tableShown = computed(() =>
    tableColumnsFor(this.cols(), this.width()).map((i) => {
      const c = this.cols()[i];
      return { i, title: typeof c === "string" ? c : (c?.title ?? ""), align: typeof c === "string" ? null : (c?.align ?? null) };
    }),
  );
  // Typed by hand: the inferred ColumnDef comes from kouji-ui's own @tanstack dependency, which the
  // published declarations cannot name.
  protected readonly tableCols: Signal<KjColumns> = computed((): KjColumns =>
    this.tableShown().map((c) => kjColumn<TRow>({ id: `c${c.i}`, header: c.title, enableSorting: false, accessorFn: (r) => r.cells[c.i]?.text ?? "" })),
  );
  protected readonly tableRows = computed((): TRow[] =>
    ((this.n() as N<"table">).rows ?? []).map((r: TableRow, i) => {
      const cells = Array.isArray(r) ? r : r.cells;
      return { i, key: Array.isArray(r) ? null : r.key, cells: cells.map((c) => (typeof c === "string" ? { text: c, style: null } : { text: c.text, style: c.style ?? null })) };
    }),
  );
  protected readonly rowId = (r: TRow): string => String(r.i);
  /** A row chosen: `rowAction` with the row's `key`, else its index (decision 0092 §6). */
  protected rowChosen(r: TRow | undefined): void {
    if (r) this.act((this.n() as N<"table">).rowAction, r.key ?? r.i);
  }

  // ── tree ──

  /** The nodes as `KjTree` items, keyed by `id`, else the labels' path; and each branch's own `expanded`. */
  protected readonly tree = computed(() => {
    const byId = new Map<string, TreeNode>();
    const branches: [string, boolean][] = [];
    const conv = (ns: readonly TreeNode[], at: string): TreeItem[] =>
      ns.map((t) => {
        const id = t.id ?? at + t.label;
        byId.set(id, t);
        if (!t.children?.length) return { id, label: t.label };
        branches.push([id, t.expanded === true]);
        return { id, label: t.label, children: conv(t.children, `${id}/`) };
      });
    return { items: conv((this.n() as N<"tree">).nodes, ""), byId, branches };
  });
  /** Open branches: the local choice, else the node's `expanded`. */
  protected readonly treeOpen = computed(() => {
    const open = this.view().open();
    const h = this.handle();
    return new Set(this.tree().branches.filter(([id, d]) => open[`${h}#${id}`] ?? d).map(([id]) => id));
  });
  protected treeToggled(next: ReadonlySet<string>): void {
    const was = this.treeOpen();
    for (const [id] of this.tree().branches) if (next.has(id) !== was.has(id)) this.view().set("open", `${this.handle()}#${id}`, next.has(id));
  }
  protected treeChosen(id: string): void {
    const t = this.tree().byId.get(id);
    if (t) this.act((this.n() as N<"tree">).action, t.id ?? t.label);
  }

  // ── stream, stat, files, task, chart ──

  protected readonly hms = hms;
  protected iso(ms: number): string {
    return new Date(ms).toISOString();
  }
  protected levelOf(l: string): [string, string] {
    return LEVEL[l] ?? ["·", l];
  }
  protected direction(change: string | null | undefined): "up" | "down" | "none" {
    const a = changeArrow(change ?? "");
    return a === "▲" ? "up" : a === "▼" ? "down" : "none";
  }
  protected fileLetter(s: string): [string, string] {
    return FILE_LETTER[s] ?? ["M", "var(--sem-attn)"];
  }
  protected taskGlyph(s: string): string {
    return TASK_GLYPH[s] ?? "○";
  }
  /** The step a pipeline points at: the running one, else the first not done. */
  protected readonly taskActive = computed(() => {
    const items = (this.n() as N<"task">).items;
    const r = items.findIndex((i) => i.status === "running");
    return r >= 0 ? r : Math.max(items.findIndex((i) => i.status !== "done"), 0);
  });
  protected readonly chartEmpty = computed(() => (this.n() as N<"chart">).series.every((s) => (s.values ?? []).length === 0));
  /** A media or chart node as the surface `orrery-surface` draws. */
  protected readonly asSurface = computed((): SurfaceLike => {
    const { type, key: _k, weight: _w, empty: _e, loading: _l, ...rest } = this.n() as Record<string, unknown>;
    return { kind: { ...rest, t: type } as SurfaceKind };
  });

  // ── form ──

  protected readonly minNum = Number.NEGATIVE_INFINITY;
  protected readonly maxNum = Number.POSITIVE_INFINITY;
  private fk(f: FormField): string {
    return `${this.handle()}/${f.name}`;
  }
  protected kindOf(f: FormField): "bool" | "secret" | "choice" | "number" | "text" {
    const t = f.kind.t;
    return t === "bool" || t === "secret" || t === "choice" || t === "number" ? t : "text";
  }
  protected choicesOf(f: FormField): { label: string; value: string }[] {
    return f.kind.t === "choice" ? (f.kind as { choices: { label: string; value: string }[] }).choices : [];
  }
  protected decimals(f: FormField): boolean {
    return !Number.isInteger(f.step ?? 1);
  }
  /** What the field holds: typed, else its `default` read for its kind. */
  protected fieldVal(f: FormField): unknown {
    const v = this.view().values()[this.fk(f)];
    if (v !== undefined) return v;
    const d = f.default ?? null;
    switch (this.kindOf(f)) {
      case "bool":
        return d === "true";
      case "number":
        return d === null || d === "" ? null : Number(d);
      case "choice":
        return f.multi ? (d ? [d] : []) : (d ?? "");
      default:
        return d ?? "";
    }
  }
  protected strVal(f: FormField): string {
    const v = this.fieldVal(f);
    return typeof v === "string" ? v : "";
  }
  protected numVal(f: FormField): number {
    const v = this.fieldVal(f);
    return typeof v === "number" ? v : Number.NaN;
  }
  protected setField(f: FormField, v: unknown): void {
    this.view().set("values", this.fk(f), v);
    if (this.view().errors()[this.fk(f)]) this.view().set("errors", this.fk(f), null);
  }
  /** This client's finding from the last submit, else the owner's `error`. */
  protected fieldError(f: FormField): string | null {
    return this.view().errors()[this.fk(f)] ?? f.error ?? null;
  }
  /** `{name: value}` for every field; an empty required field, or one that misses its pattern, stops it and takes focus. */
  protected submitForm(): void {
    const n = this.n() as N<"form">;
    const out: Record<string, unknown> = {};
    for (const f of n.fields) {
      let v = this.fieldVal(f);
      const empty = v === null || (typeof v === "number" && Number.isNaN(v)) || (typeof v === "string" && v.trim() === "") || (Array.isArray(v) && v.length === 0);
      const bad = f.required && empty ? "required" : f.pattern != null && typeof v === "string" && !empty && !matchesPattern(f.pattern, v) ? (f.error ?? `must match ${f.pattern}`) : null;
      if (bad) {
        this.view().set("errors", this.fk(f), bad);
        // Matched by value, not a selector built from the name: no escaping to get wrong.
        const field = [...this.host.nativeElement.querySelectorAll<HTMLElement>("[data-field]")].find((el) => el.dataset["field"] === f.name);
        field?.querySelector<HTMLElement>("input, button")?.focus();
        return;
      }
      if (this.kindOf(f) === "number") v = empty ? null : Number(v);
      out[f.name] = v;
    }
    this.act(n.action ?? "submit", out);
  }

  // ── textarea, question ──

  protected readonly chord = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘ Enter" : "Ctrl+Enter";
  protected strAt(h: string): string {
    const v = this.view().values()[h];
    return typeof v === "string" ? v : "";
  }
  protected readonly taText = computed(() => {
    const v = this.view().values()[this.handle()];
    return typeof v === "string" ? v : ((this.n() as N<"textarea">).value ?? "");
  });
  /** The submit chord sends; Enter alone is a new line. */
  protected taKey(e: KeyboardEvent): void {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      this.sendText();
    }
  }
  protected sendText(): void {
    const t = this.n() as N<"textarea">;
    this.act(t.action, { [t.name]: this.taText() });
  }
  protected picked(v: string): boolean {
    const p = this.view().values()[this.handle()];
    return Array.isArray(p) && p.includes(v);
  }
  protected pick(v: string, on: boolean): void {
    const order = ((this.n() as N<"question">).choices ?? []).map((c) => c.value);
    const now = new Set(order.filter((x) => this.picked(x)));
    if (on) now.add(v);
    else now.delete(v);
    this.view().set("values", this.handle(), order.filter((x) => now.has(x)));
  }
  /** A multi question's answer: the picks, in the choices' order. */
  protected answerMany(): void {
    const p = this.view().values()[this.handle()];
    this.act("answer", Array.isArray(p) ? p : []);
  }
  protected answerText(): void {
    const t = this.strAt(this.handle());
    if (t.trim() !== "") this.act("answer", t);
  }

  /** A `file` span opens through the host (intent `open`, the path): the browser never follows it. */
  protected openFile(e: Event, path: string): void {
    e.preventDefault();
    this.act("open", path);
  }

  protected act(action: string | null | undefined, value: unknown): void {
    if (action) this.act$.emit({ action, value });
  }

  /** A list item chosen (click, or Enter on its button): the cursor moves, the action leaves. */
  protected choose(value: string): void {
    this.view().set("cursor", this.handle(), value);
    this.act((this.n() as N<"list">).action, value);
  }

  /** A link opens through the host, which shows the real target first: the browser never follows it. */
  protected openLink(e: Event): void {
    e.preventDefault();
    this.act("open", (this.n() as N<"link">).href);
  }
}

// ── A component node ────────────────────────────────────────────────────────

@Component({
  selector: "orrery-component",
  standalone: true,
  imports: [OrreryCatalogNodeComponent, KjSpinnerComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-state]": "b().k", "[attr.aria-busy]": "b().k === 'loading'" },
  template: `
    @if (owner() && !row()) {
      <div class="own"><span class="dot" aria-hidden="true"></span>{{ ownerName() }}</div>
    }
    @switch (b().k) {
      @case ("loading") {
        @if (binderError(); as err) {
          <div class="err" role="alert"><b>{{ ownerName() }}'s {{ name() }} cannot be drawn</b><span>{{ err }}</span></div>
        } @else {
          <span class="loading" role="status"><kj-spinner kjSize="xs" [kjAriaLabel]="ownerName() + ' is loading'" />{{ ownerName() }} · loading…</span>
        }
      }
      @case ("refused") {
        <div class="err" role="alert">
          <b>{{ ownerName() }}'s {{ name() }} was refused</b>
          <span><code>{{ why() }}</code></span>
          <span>Fix the declaration, then <code>/ext restart {{ ownerName() }}</code>.</span>
        </div>
      }
      @case ("node") {
        @if (row()) {
          <!-- a band row: the component's first 3 rows, then +N more (plan 42 W0.2) -->
          <orrery-catalog-node [n]="clipped()!.node" [view]="view" (act)="act$.emit({ node: id(), action: $event.action, value: $event.value })" />
          @if (clipped()!.more > 0) {<span class="more">+{{ clipped()!.more }} more</span>}
        } @else {
          <orrery-catalog-node [n]="node()!" [view]="view" (act)="act$.emit({ node: id(), action: $event.action, value: $event.value })" />
          @if (stale(); as s) {
            <div class="stale" role="status"><span aria-hidden="true">!</span> update refused · {{ s.why }} · showing data from {{ s.age }}</div>
          }
        }
      }
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
      :host([data-state="hidden"]) { display: none; }
      .own { display: flex; align-items: center; gap: 6px; color: var(--ink-3); font: 11.5px var(--font-mono); }
      .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--sem-live); }
      .loading { display: inline-flex; align-items: center; gap: 8px; font: 12px var(--font-mono); color: var(--ink-3); }
      .err { display: flex; flex-direction: column; gap: 6px; padding: 10px 12px; border: 1px solid var(--del-line, var(--hair)); border-radius: var(--r-md); background: var(--del-fill, transparent); font-size: 12.5px; color: var(--ink-2); }
      .err b { color: var(--ink); font-weight: 500; }
      .err code { font: 11.5px var(--font-mono); color: var(--ink); overflow-wrap: anywhere; }
      .stale { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border-radius: var(--r-sm); background: var(--attn-fill, transparent); color: var(--sem-attn); font: 11.5px var(--font-mono); overflow-wrap: anywhere; }
      .more { color: var(--ink-4); font: 12px var(--font-mono); }
    `,
  ],
})
export class OrreryComponentComponent {
  readonly doc = input.required<UiDoc>();
  /** The `component` node's id: what `ui.intent` names. */
  readonly id = input.required<string>();
  /** One band row: the component's first 3 rows, then `+N more`. */
  readonly row = input(false);
  /** Show who placed it above it (inline in the thread; a pane's header already says). */
  readonly owner = input(false);
  /** A committed action, for `ChatConnection.uiIntent`. */
  readonly act$ = output<{ node: string; action: string; value: unknown }>({ alias: "act" });

  /** Local view state for this node: tabs, open, cursor. */
  protected readonly view = new CatalogView();
  private readonly data = inject(CATALOG_DATA, { optional: true });
  private lastGood: { node: CatalogNode; at: number } | null = null;

  constructor() {
    void loadBinder().catch(() => {});
  }

  private readonly ref = computed(() => {
    const n = this.doc().nodes[this.id()] as { type?: string; component?: string; data?: string } | undefined;
    return n?.type === "component" && typeof n.component === "string" ? { component: n.component, data: n.data ?? "" } : null;
  });
  protected readonly ownerName = computed(() => componentOwner(this.ref()?.component ?? ""));
  protected readonly name = computed(() => {
    const c = this.ref()?.component ?? "";
    return c.slice(this.ownerName().length + 1) || c;
  });
  private readonly myData = computed(() => {
    const r = this.ref();
    return r && this.data ? dataAt(this.data(), r.data) : null;
  });
  protected readonly binderError = computed(() => (binder() !== "ready" && binder() !== "loading" ? binder() : null));

  /** Bound now; a refused update keeps the last good tree, with its age (board ADE-16 §07). */
  protected readonly b = computed((): Bound => {
    const r = this.ref();
    if (!r || binder() !== "ready") return { k: "loading" };
    const got = bindComponent(this.doc(), r.component, this.myData());
    if (got.k === "node") this.lastGood = { node: got.node, at: Date.now() };
    else if (got.k === "refused" && this.lastGood) return { k: "node", node: this.lastGood.node, stale: { why: got.why, at: this.lastGood.at } };
    return got;
  });
  protected readonly node = computed(() => {
    const b = this.b();
    return b.k === "node" ? b.node : null;
  });
  protected readonly why = computed(() => {
    const b = this.b();
    return b.k === "refused" ? b.why : "";
  });
  protected readonly stale = computed(() => {
    const b = this.b();
    return b.k === "node" && b.stale ? { why: b.stale.why, age: age(Date.now() - b.stale.at) } : null;
  });
  protected readonly clipped = computed(() => {
    const n = this.node();
    return n ? clipRows(n, 3) : null;
  });
}
