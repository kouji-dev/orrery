/**
 * `orrery-placed`: one placed surface (decisions 0087–0089), in a pane or as
 * a band row: its title, who placed it, its state, ✕ to close it for this
 * session, and its surface by the fallback order (decision 0086).
 *
 * - `loading`: a spinner in the owner's name; `stopped`: dimmed, under the fix
 *   (`/ext restart <id>`). Glyphs and words carry both, never colour alone.
 */

import { ChangeDetectionStrategy, Component, ElementRef, type Signal, computed, inject, input, output, signal } from "@angular/core";
import { KjButtonComponent, KjSheetRef, KjSpinnerComponent, SHEET_DATA } from "@kouji-ui/components";
import type { Placed, Surface, UiDoc } from "@getorrery/protocol";

import { CATALOG_DATA, CATALOG_TOUCH, OrreryComponentComponent } from "./catalog.component";
import type { DataRoot } from "./data";
import { OrrerySurfaceComponent } from "./surface.component";
import type { UiAction } from "./ui-node.component";
import { placedView, textForm } from "./text-form";

/** `ext:ci-watch` → `ci-watch`; `agent` and `config` as they are. */
export function ownerLabel(owner: string): string {
  return owner.startsWith("ext:") ? owner.slice(4) : owner;
}

/** The kinds a band row draws as themselves; the rest give their text form's first line. */
const ROW_KINDS = new Set(["text", "progress", "chart", "stream"]);

@Component({
  selector: "orrery-placed",
  standalone: true,
  imports: [KjButtonComponent, KjSpinnerComponent, OrrerySurfaceComponent, OrreryComponentComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    "[attr.data-state]": "state()",
    "[attr.data-row]": "row() ? '' : null",
    "[attr.aria-busy]": "state() === 'loading'",
    // focusable, so a click focuses the surface as F6 would; Esc then dismisses it (decision 0088)
    tabindex: "-1",
    "(keydown)": "onKey($event)",
  },
  template: `
    @if (!row()) {
      <header class="hd">
        <span class="t">{{ title() }}</span>
        <span class="own" [title]="'placed by ' + owner()">{{ ownerName() }}</span>
        <kj-button kjVariant="ghost" kjSize="xs" [kjAriaLabel]="closeTitle() + ': ' + title()" [title]="closeTitle()" (click)="dismiss.emit(id())">✕</kj-button>
      </header>
    }
    @if (state() === "stopped") {
      <div class="stop" role="status">
        <span aria-hidden="true">✗</span><span>{{ ownerName() }} stopped · <code>/ext restart {{ ownerName() }}</code></span>
      </div>
    }
    <div class="bd">
      @if (state() === "loading") {
        <span class="loading" role="status"><kj-spinner kjSize="xs" [kjAriaLabel]="ownerName() + ' is loading'" />{{ ownerName() }} · loading…</span>
      } @else if (isComponent()) {
        <orrery-component [doc]="doc()" [id]="id()" [row]="row()" (act)="act.emit($event)" />
      } @else if (view(); as v) {
        @if (v.surface && (!row() || rowNative())) {
          <orrery-surface [surface]="v.surface" [row]="row()" (intent)="intent.emit($event)" />
        } @else {
          <pre class="textform">{{ row() ? firstLine() : v.text }}</pre>
        }
      }
    </div>
    @if (row()) {
      <span class="own" [title]="'placed by ' + owner()">{{ ownerName() }}</span>
      <kj-button kjVariant="ghost" kjSize="xs" [kjAriaLabel]="closeTitle() + ': ' + title()" [title]="closeTitle()" (click)="dismiss.emit(id())">✕</kj-button>
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; min-width: 0; outline: none; }
      /* focused (F6, Tab or a click): --ui-ring plus a 1px edge (board ADE-16 §03); touch alone shows none */
      :host(:focus-visible), :host(:has(:focus-visible)) { box-shadow: inset 0 0 0 1px var(--ui-focus, var(--accent)), var(--ui-ring, none); }
      .hd { display: flex; align-items: center; gap: 8px; min-height: 34px; padding: 4px 6px 4px 12px; font-size: 13px; color: var(--ink); border-bottom: 1px solid var(--hair); }
      .t { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 500; }
      .own { flex: none; font: 11px var(--font-mono); color: var(--ink-4); white-space: nowrap; }
      .bd { padding: 8px 12px 12px; min-width: 0; overflow: auto; }
      .textform { margin: 0; font: 12px/18px var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; color: var(--ink-2); }
      .loading { display: inline-flex; align-items: center; gap: 8px; font: 12px var(--font-mono); color: var(--ink-3); }
      .stop { display: flex; align-items: center; gap: 8px; margin: 8px 12px 0; padding: 6px 10px; border: 1px solid var(--del-line, var(--hair)); border-radius: var(--r-sm); background: var(--del-fill, transparent); font-size: 12px; color: var(--ink-2); }
      .stop code { font: 11.5px var(--font-mono); }
      :host([data-state="stopped"]) .bd { opacity: .42; }
      /* a band row: one line, the body, then owner and ✕ */
      :host([data-row]) { flex-direction: row; align-items: center; gap: 8px; height: 30px; padding: 0 4px 0 10px; font-size: 12.5px; }
      :host([data-row]) .bd { flex: 1; min-width: 0; padding: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
      :host([data-row]) .textform { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      :host([data-row]) .stop { margin: 0; padding: 0 6px; border: 0; flex: none; }
    `,
  ],
})
export class OrreryPlacedComponent {
  readonly doc = input.required<UiDoc>();
  /** The node id (`placed:<owner>:<id>`). */
  readonly id = input.required<string>();
  /** One band row rather than a pane section. */
  readonly row = input(false);
  /** What ✕ says it does. */
  readonly closeTitle = input("Close for this session");
  /** ✕: close it for this session; nothing is written. */
  readonly dismiss = output<string>();
  readonly intent = output<{ surface: string; value: unknown }>();
  /** A catalog component's committed action: `ui.intent {node, action, value}`. */
  readonly act = output<UiAction>();

  private readonly host = inject(ElementRef<HTMLElement>);
  protected readonly isComponent = computed(() => this.doc().nodes[this.id()]?.type === "component");

  /**
   * Esc on a focused pane or band row (decision 0088, plan 42 W0.2): first
   * leaves an inner mode (typing in a field), then dismisses it for this
   * session. Handled here, so the chat's own Esc (stop the turn) never sees it.
   */
  protected onKey(e: KeyboardEvent): void {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    const el = e.target as HTMLElement | null;
    if (el && el !== this.host.nativeElement && el.matches("input, textarea, select, [contenteditable='true']")) {
      el.blur();
      this.host.nativeElement.focus();
      return;
    }
    this.dismiss.emit(this.id());
  }

  protected readonly placed = computed((): Placed | null => this.doc().placed?.[this.id()] ?? null);
  private readonly surface = computed((): Surface | null => {
    const n = this.doc().nodes[this.id()] as { type?: string; surface?: Surface } | undefined;
    return n?.type === "surface" && n.surface ? n.surface : null;
  });
  protected readonly view = computed(() => {
    const s = this.surface();
    return s ? placedView(s, this.placed()) : null;
  });
  protected readonly rowNative = computed(() => ROW_KINDS.has(this.view()?.surface?.kind.t ?? ""));
  protected readonly firstLine = computed(() => {
    const v = this.view();
    const text = v?.text ?? (v?.surface ? textForm(v.surface) : "");
    return text.split("\n")[0] ?? "";
  });
  protected readonly state = computed(() => this.placed()?.state ?? "live");
  protected readonly owner = computed(() => this.placed()?.owner ?? "");
  protected readonly ownerName = computed(() => ownerLabel(this.owner()));
  protected readonly title = computed(() => this.placed()?.title || this.placed()?.id || this.ownerName());
}

/** What the chat hands the phone's sheet: the live document, so the pane keeps updating while open. */
export interface PlacedSheetData {
  doc: Signal<UiDoc | undefined>;
  id: string;
  theme: string | null;
  intent: (e: { surface: string; value: unknown }) => void;
  /** A catalog component's action (plan 42 W4.2). */
  act?: (e: UiAction) => void;
  /** The components' data (`/data`), so a component in the sheet binds the live data. */
  data?: Signal<DataRoot>;
}

/**
 * The phone's pane, as a bottom sheet (`KjSheetService`): the same
 * `orrery-placed`, whose ✕ closes the sheet, not the surface; its chip stays.
 */
@Component({
  selector: "orrery-placed-sheet",
  standalone: true,
  imports: [OrreryPlacedComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-theme]": "data.theme" },
  // the sheet is outside the chat's injector: hand its components the data, with 44px targets (Phone-03)
  providers: [
    { provide: CATALOG_DATA, useFactory: () => (inject(SHEET_DATA) as PlacedSheetData).data ?? signal({}) },
    { provide: CATALOG_TOUCH, useValue: signal(true) },
  ],
  template: `
    @if (data.doc(); as doc) {
      @if (doc.placed?.[data.id]) {
        <orrery-placed [doc]="doc" [id]="data.id" closeTitle="Close the sheet" (dismiss)="ref.close()" (intent)="data.intent($event)" (act)="data.act?.($event)" />
      }
    }
  `,
  styles: [`:host { display: block; max-height: 80vh; overflow: auto; color: var(--ink); font-family: var(--font-ui); }`],
})
export class OrreryPlacedSheetComponent {
  protected readonly data = inject(SHEET_DATA) as PlacedSheetData;
  protected readonly ref = inject(KjSheetRef);
}
