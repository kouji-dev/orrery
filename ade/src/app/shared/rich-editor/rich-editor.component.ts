import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  ElementRef,
  effect,
  inject,
  input,
  output,
  signal,
  ViewEncapsulation,
  viewChild,
} from "@angular/core";
import {
  INSERT_ORDERED_LIST_COMMAND,
  INSERT_UNORDERED_LIST_COMMAND,
  registerList,
} from "@lexical/list";
import { OrrIconComponent } from "@orrery/ui";
import { $createCodeNode } from "@lexical/code";
import { createEmptyHistoryState, registerHistory } from "@lexical/history";
import { $createQuoteNode, registerRichText } from "@lexical/rich-text";
import { $setBlocksType } from "@lexical/selection";
import {
  $getSelection,
  $isRangeSelection,
  COMMAND_PRIORITY_NORMAL,
  KEY_MODIFIER_COMMAND,
  type LexicalEditor,
  type TextFormatType,
} from "lexical";
import {
  applyLinkToSelection,
  applyTextFormat,
  type BlockState,
  buildRichEditor,
  EMPTY_BLOCK_STATE,
  loadHtmlIntoEditor,
  type ParagraphStyle,
  readBlockState,
  serializeEditorToHtml,
  setParagraphStyle,
  snapshotSelection,
} from "./rich-editor.lexical";

/**
 * Lexical-based rich text editor (vanilla core, no React bindings).
 *
 * Value flows as HTML: `[value]` HTML in, `(valueChange)` HTML out. A feedback
 * guard prevents the editor reloading its own emitted HTML.
 *
 *   <app-rich-editor [value]="notes" (valueChange)="notes = $event"
 *     placeholder="Write something…" [compact]="true" [minHeight]="80"
 *     [resetSignal]="submitCount" />
 */
@Component({
  selector: "app-rich-editor",
  changeDetection: ChangeDetectionStrategy.OnPush,
  // Lexical builds the content DOM at runtime (no Angular scoping attribute), so
  // emulated encapsulation would never style the .rte-* nodes it creates. None
  // makes these rules global — safe because every selector is rte-/.rte-content
  // scoped.
  encapsulation: ViewEncapsulation.None,
  imports: [OrrIconComponent],
  template: `
    <div class="rte" [class.compact]="compact()">
      <div class="pane-head rte-toolbar">
        <div class="rte-block-wrap">
          <button type="button" class="rte-btn rte-block" title="Paragraph style"
            aria-haspopup="true" [attr.aria-expanded]="blockMenuOpen()"
            [class.on]="blockMenuOpen()" (mousedown)="toggleBlockMenu($event)">
            <span class="cv">{{ blockLabel() }}</span><span class="chev"></span>
          </button>
          @if (blockMenuOpen()) {
            <div class="popover rte-block-pop" (mousedown)="$event.stopPropagation()">
              @for (opt of blockOptions; track opt.value) {
                <button type="button" class="rte-block-opt"
                  [class.on]="state().block === opt.value"
                  (mousedown)="setBlock($event, opt.value)">
                  <span [class]="'pv ' + opt.value">{{ opt.label }}</span>
                </button>
              }
            </div>
          }
        </div>
        <span class="rte-div"></span>
        <div class="rte-group" role="group" aria-label="Text formatting">
          <button type="button" class="rte-btn" title="Bold (⌘B)" aria-label="Bold" [class.on]="state().bold" [attr.aria-pressed]="state().bold"
            (mousedown)="fmt($event, 'bold')"><span class="bold">B</span></button>
          <button type="button" class="rte-btn" title="Italic (⌘I)" aria-label="Italic" [class.on]="state().italic" [attr.aria-pressed]="state().italic"
            (mousedown)="fmt($event, 'italic')"><span class="ital">I</span></button>
          <button type="button" class="rte-btn" title="Strikethrough" aria-label="Strikethrough" [class.on]="state().strikethrough" [attr.aria-pressed]="state().strikethrough"
            (mousedown)="fmt($event, 'strikethrough')"><span class="strike">S</span></button>
          <button type="button" class="rte-btn" title="Inline code" aria-label="Inline code" [class.on]="state().code" [attr.aria-pressed]="state().code"
            (mousedown)="fmt($event, 'code')"><span class="mono">&lt;/&gt;</span></button>
        </div>
        <span class="rte-div"></span>
        <div class="rte-group" role="group" aria-label="Block formatting">
          <button type="button" class="rte-btn" title="Bulleted list" aria-label="Bulleted list" [class.on]="state().block === 'ul'" [attr.aria-pressed]="state().block === 'ul'"
            (mousedown)="list($event, 'ul')"><orr-icon name="dots" size="sm" /></button>
          <button type="button" class="rte-btn" title="Numbered list" aria-label="Numbered list" [class.on]="state().block === 'ol'" [attr.aria-pressed]="state().block === 'ol'"
            (mousedown)="list($event, 'ol')"><span class="num">1.</span></button>
          <button type="button" class="rte-btn" title="Quote" aria-label="Quote" [class.on]="state().block === 'quote'" [attr.aria-pressed]="state().block === 'quote'"
            (mousedown)="quote($event)"><span class="quo">"</span></button>
          <button type="button" class="rte-btn" title="Code block" aria-label="Code block" [class.on]="state().block === 'code'" [attr.aria-pressed]="state().block === 'code'"
            (mousedown)="codeblock($event)"><orr-icon name="terminal" size="sm" /></button>
        </div>
        <span class="rte-div"></span>
        <div class="rte-link-wrap">
          <button type="button" class="rte-btn" [class.on]="linkOpen()" title="Link (⌘K)" aria-label="Link"
            (mousedown)="openLink($event)"><orr-icon name="link" size="sm" /></button>
          @if (linkOpen()) {
            <div class="popover rte-link-pop" (mousedown)="$event.stopPropagation()">
              <input #linkInput class="rte-link-input" [value]="linkUrl()"
                (input)="onLinkInput($event)"
                placeholder="https://…"
                (keydown.enter)="applyLink(); $event.preventDefault()"
                (keydown.escape)="closeLink()" />
              <button type="button" class="o-btn o-btn--sm rte-link-add"
                (mousedown)="$event.preventDefault(); applyLink()">Add</button>
            </div>
          }
        </div>
      </div>
      <div #content class="rte-content scroll-y" [class.compact]="compact()"
        contenteditable="true" spellcheck="true" role="textbox" aria-multiline="true"
        [style.minHeight.px]="minHeight()"
        [attr.data-ph]="placeholder()"></div>
    </div>
  `,
  styles: [
    `
    app-rich-editor { display: block; }
    .rte {
      border: 1px solid var(--hair);
      border-radius: var(--r-md);
      background: var(--panel-2);
      /* NOT overflow:hidden — the toolbar dropdowns (heading style / link) drop
         below the toolbar and must escape the editor box. Corners are kept
         clean by rounding the toolbar/content edges individually instead. */
    }
    .rte .rte-toolbar {
      gap: var(--sp-1); flex-wrap: wrap;
      padding: var(--sp-2) var(--sp-3);
      background: var(--panel);
      border-radius: calc(var(--r-md) - 1px) calc(var(--r-md) - 1px) 0 0;
    }
    .rte-div { width: 1px; height: var(--sp-7); background: var(--hair); margin: 0 var(--sp-1); flex: none; }
    /* The toolbar's square buttons: muted ink on no ground, panel-3 under the
       cursor, and the shared accent-sel recipe when on. */
    .rte-btn {
      width: 27px; height: 27px; padding: 0; flex: none;
      border: 1px solid transparent; border-radius: var(--r-sm);
      background: transparent; color: var(--ink-3);
      display: grid; place-items: center; cursor: pointer;
      font: inherit; font-family: var(--font-mono);
      transition: background .12s, color .12s, border-color .12s;
    }
    .rte-btn:hover { background: var(--panel-3); color: var(--ink); }
    .rte-btn:focus-visible { outline: none; box-shadow: var(--ui-ring); }
    .rte-btn.on {
      background: var(--ui-sel);
      color: var(--ui-ink);
      border-color: var(--ui-sel-2);
    }
    .rte-group { display: flex; align-items: center; gap: var(--sp-1); }
    .rte-btn .bold { font-weight: 700; }
    .rte-btn .ital { font-style: italic; font-family: Georgia, serif; }
    .rte-btn .strike { text-decoration: line-through; }
    .rte-btn .mono { font-size: var(--fs-md); font-family: var(--font-mono); }
    .rte-btn .num { letter-spacing: -1px; }
    .rte-btn .quo { font-family: Georgia, serif; font-size: var(--fs-lg); line-height: 1; }

    /* heading / paragraph dropdown */
    .rte-block-wrap { position: relative; }
    .rte-btn.rte-block {
      width: auto; min-width: 56px; padding: 0 var(--sp-3); gap: var(--sp-2);
      display: flex; align-items: center; justify-content: space-between;
      font-family: var(--font-disp);
    }
    .rte-btn.rte-block .cv { font-weight: var(--fw-medium); }
    .rte-btn.rte-block .chev {
      width: 0; height: 0; flex: none;
      border-left: 3.5px solid transparent; border-right: 3.5px solid transparent;
      border-top: 4px solid currentColor; opacity: 0.7;
    }
    /* elevated card surface comes from the shared .popover */
    .rte-block-pop {
      position: absolute; top: calc(100% + 6px); left: 0; z-index: 20;
      display: flex; flex-direction: column; gap: 1px; padding: var(--sp-2); width: round(calc(156px * var(--density)), 1px);
    }
    .rte-block-opt {
      width: 100%; height: auto;
      display: flex; align-items: center; justify-content: flex-start;
      padding: var(--sp-3) var(--sp-4);
      border: none; border-radius: var(--r-sm);
      background: transparent; color: var(--ink-2); text-align: left; cursor: pointer;
      font: inherit; font-family: var(--font-mono); }
    .rte-block-opt:hover { background: var(--elev-hover); }
    .rte-block-opt:focus-visible { outline: none; box-shadow: var(--ui-ring); }
    .rte-block-opt.on { color: var(--ui-ink); }
    .rte-block-opt .pv { color: var(--ink); }
    .rte-block-opt .pv.paragraph { font-family: var(--font-mono); font-weight: var(--fw-normal); }
    .rte-block-opt .pv.h1 { font-family: var(--font-disp); font-size: var(--fs-lg); font-weight: var(--fw-medium); }
    .rte-block-opt .pv.h2 { font-family: var(--font-disp); font-size: var(--fs-lg); font-weight: var(--fw-medium); }
    .rte-block-opt .pv.h3 { font-family: var(--font-disp); font-size: var(--fs-md); font-weight: var(--fw-medium); }
    .rte-block-opt .pv.h4 { font-family: var(--font-disp); font-weight: var(--fw-medium); }
    .rte-block-opt .pv.h5,
    .rte-block-opt .pv.h6 {
      font-family: var(--font-disp); font-weight: var(--fw-medium);
      text-transform: uppercase; letter-spacing: 0.06em;
    }

    .rte-link-wrap { position: relative; }
    .rte-link-pop {
      position: absolute; top: calc(100% + 6px); left: 0; z-index: 20;
      display: flex; gap: var(--sp-3); padding: var(--sp-3); width: round(calc(250px * var(--density)), 1px);
    }
    .rte-link-input {
      flex: 1; min-width: 0; padding: var(--sp-2) var(--sp-4);
      background: var(--panel-2); border: 1px solid var(--hair);
      border-radius: var(--r-sm); color: var(--ink);
      font-family: var(--font-mono); outline: none;
    }
    /* Add is the primary .o-btn at the sm step */
    .rte-link-add { flex: none; }

    /* Editor body layout only. Content typography (headings, lists, code,
       bold/italic/strike, …) is global in src/styles.css — shared with the
       read-only view and applied to the DOM Lexical builds at runtime. */
    .rte-content {
      outline: none;
      padding: var(--sp-6) var(--sp-6); max-height: round(calc(460px * var(--density)), 1px); overflow-y: auto;
      border-radius: 0 0 calc(var(--r-md) - 1px) calc(var(--r-md) - 1px);
    }
    .rte-content.compact { padding: var(--sp-4) var(--sp-5); max-height: round(calc(220px * var(--density)), 1px); }
    .rte-content:empty::before,
    .rte-content > p:only-child:empty::before {
      content: attr(data-ph); color: var(--ink-4); pointer-events: none;
    }
    `,
  ],
})
export class RichEditorComponent {
  readonly value = input<string>("");
  readonly placeholder = input<string>("Write something…");
  readonly compact = input<boolean>(false);
  readonly minHeight = input<number>(120);
  /** Bump to clear/reload the editor from `value` (e.g. after submitting a comment). */
  readonly resetSignal = input<number>(0);
  readonly valueChange = output<string>();

  private readonly contentRef = viewChild<ElementRef<HTMLElement>>("content");
  private readonly linkInputRef = viewChild<ElementRef<HTMLInputElement>>("linkInput");

  readonly linkOpen = signal(false);
  readonly linkUrl = signal("");
  /** The editor selection captured when the link popover opened — restored
   *  before toggling, since focusing the URL input collapses the live one. */
  private savedSelection: ReturnType<typeof snapshotSelection> = null;

  /** Live selection state — drives the toolbar's active highlights and the
   *  paragraph-style dropdown's current value. */
  readonly state = signal<BlockState>(EMPTY_BLOCK_STATE);
  readonly blockMenuOpen = signal(false);

  /** Options for the paragraph-style dropdown (Body + H1…H6). */
  readonly blockOptions: ReadonlyArray<{ value: ParagraphStyle; label: string }> = [
    { value: "paragraph", label: "Body" },
    { value: "h1", label: "Heading 1" },
    { value: "h2", label: "Heading 2" },
    { value: "h3", label: "Heading 3" },
    { value: "h4", label: "Heading 4" },
    { value: "h5", label: "Heading 5" },
    { value: "h6", label: "Heading 6" },
  ];

  /** Compact label shown on the dropdown trigger ("Body" / "H1"…"H6"). */
  readonly blockLabel = computed(() => {
    const b = this.state().block;
    return b === "h1" || b === "h2" || b === "h3" || b === "h4" || b === "h5" || b === "h6"
      ? b.toUpperCase()
      : "Body";
  });

  private editor: LexicalEditor | null = null;
  private cleanups: Array<() => void> = [];
  /** True while we apply `value`/`resetSignal` into the editor — suppresses the
   *  resulting update-listener emit so we don't fight the parent. */
  private loadingExternal = false;
  /** Last HTML we emitted; lets us ignore identical `value` echoes from the parent. */
  private lastEmitted: string | null = null;
  private lastResetSeen = 0;

  constructor() {
    // React to external value / resetSignal changes after mount.
    effect(() => {
      const html = this.value();
      const reset = this.resetSignal();
      if (!this.editor) return;
      const resetChanged = reset !== this.lastResetSeen;
      this.lastResetSeen = reset;
      // Ignore the echo of HTML we just emitted, unless a reset was requested.
      if (!resetChanged && html === this.lastEmitted) return;
      this.applyExternalHtml(html);
    });
    // Mount Lexical once the view exists; tear it down with the injector.
    afterNextRender(() => this.initEditor());
    inject(DestroyRef).onDestroy(() => this.destroyEditor());
  }

  private initEditor(): void {
    const root = this.contentRef()?.nativeElement;
    if (!root) return; // view query not resolved (defensive)
    const editor = buildRichEditor("rich-editor");
    this.editor = editor;
    editor.setRootElement(root);

    this.cleanups.push(
      registerRichText(editor),
      registerHistory(editor, createEmptyHistoryState(), 300),
      registerList(editor),
    );

    // Keyboard: ⌘B / ⌘I handled natively by registerRichText; we add ⌘K for link.
    this.cleanups.push(
      editor.registerCommand(
        KEY_MODIFIER_COMMAND,
        (event: KeyboardEvent) => {
          const meta = event.metaKey || event.ctrlKey;
          if (meta && event.key.toLowerCase() === "k") {
            event.preventDefault();
            this.openLink();
            return true;
          }
          return false;
        },
        COMMAND_PRIORITY_NORMAL,
      ),
    );

    // HTML out. `editor.read()` installs the active-editor context that
    // `$generateHtmlFromNodes` needs (plain `editorState.read()` would not).
    this.cleanups.push(
      editor.registerUpdateListener(() => {
        if (this.loadingExternal) return;
        editor.read(() => {
          const html = serializeEditorToHtml(editor);
          this.lastEmitted = html;
          this.valueChange.emit(html);
        });
      }),
    );

    // Mirror the selection into `state` so the toolbar shows active formats and
    // the dropdown reflects the current block. Keep the last value when the
    // selection isn't a usable range (e.g. focus left the editor).
    this.cleanups.push(
      editor.registerUpdateListener(({ editorState }) => {
        editorState.read(() => {
          const next = readBlockState();
          if (next) this.state.set(next);
        });
      }),
    );

    // Seed initial value.
    this.lastResetSeen = this.resetSignal();
    this.applyExternalHtml(this.value());
  }

  private destroyEditor(): void {
    for (const dispose of this.cleanups) dispose();
    this.cleanups = [];
    this.editor?.setRootElement(null);
    this.editor = null;
  }

  private applyExternalHtml(html: string): void {
    const editor = this.editor;
    if (!editor) return;
    this.loadingExternal = true;
    editor.update(
      () => {
        loadHtmlIntoEditor(editor, html);
      },
      {
        discrete: true,
        onUpdate: () => {
          this.loadingExternal = false;
          this.lastEmitted = html;
        },
      },
    );
  }

  // ── toolbar handlers ──────────────────────────────────────────────────────

  /** Run a toolbar command against the editor's CURRENT selection. Each button
   *  calls preventDefault() on mousedown, so the editor keeps focus + its live
   *  selection. We must NOT call editor.focus() here — re-focusing an already
   *  focused contentEditable collapses that selection, after which the command
   *  has nothing to act on and silently no-ops. So we dispatch directly. */
  private withFocus(run: () => void): void {
    const editor = this.editor;
    if (!editor) return;
    run();
  }

  fmt(event: Event, format: TextFormatType): void {
    event.preventDefault();
    this.withFocus(() => {
      if (this.editor) applyTextFormat(this.editor, format);
    });
  }

  toggleBlockMenu(event: Event): void {
    event.preventDefault();
    this.blockMenuOpen.update((open) => !open);
  }

  /** Apply a paragraph style (Body / H1…H6) to the selected block, then close
   *  the dropdown. Uses mousedown+preventDefault to keep the editor selection. */
  setBlock(event: Event, style: ParagraphStyle): void {
    event.preventDefault();
    this.blockMenuOpen.set(false);
    this.withFocus(() => {
      if (this.editor) setParagraphStyle(this.editor, style);
    });
  }

  quote(event: Event): void {
    event.preventDefault();
    this.withFocus(() =>
      this.editor?.update(() => {
        const selection = $getSelection();
        if ($isRangeSelection(selection)) {
          $setBlocksType(selection, () => $createQuoteNode());
        }
      }),
    );
  }

  codeblock(event: Event): void {
    event.preventDefault();
    this.withFocus(() =>
      this.editor?.update(() => {
        const selection = $getSelection();
        if ($isRangeSelection(selection)) {
          $setBlocksType(selection, () => $createCodeNode());
        }
      }),
    );
  }

  list(event: Event, kind: "ul" | "ol"): void {
    event.preventDefault();
    this.withFocus(() =>
      this.editor?.dispatchCommand(
        kind === "ul" ? INSERT_UNORDERED_LIST_COMMAND : INSERT_ORDERED_LIST_COMMAND,
        undefined,
      ),
    );
  }

  // ── link popover ──────────────────────────────────────────────────────────

  openLink(event?: Event): void {
    event?.preventDefault();
    this.blockMenuOpen.set(false);
    // Capture the selection NOW, before focusing the input collapses it.
    this.savedSelection = this.editor ? snapshotSelection(this.editor) : null;
    this.linkUrl.set("");
    this.linkOpen.set(true);
    // Focus the input next frame (after the @if renders it).
    queueMicrotask(() => this.linkInputRef()?.nativeElement.focus());
  }

  closeLink(): void {
    this.linkOpen.set(false);
    this.savedSelection = null;
  }

  onLinkInput(event: Event): void {
    this.linkUrl.set((event.target as HTMLInputElement).value);
  }

  applyLink(): void {
    const editor = this.editor;
    this.linkOpen.set(false);
    if (!editor) return;
    let url: string | null = this.linkUrl().trim();
    // Empty → remove any link on the selection.
    if (!url) url = null;
    else if (!/^(https?:|mailto:)/i.test(url)) url = `https://${url}`;
    applyLinkToSelection(editor, url, this.savedSelection);
    this.savedSelection = null;
  }
}
