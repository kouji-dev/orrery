import { ChangeDetectionStrategy, Component, DestroyRef, ElementRef, ViewEncapsulation, booleanAttribute, computed, effect, inject, input, output, signal, untracked, viewChild } from "@angular/core";
import type * as monacoApi from "monaco-editor";

import { OrrSpinnerComponent } from "../containers/containers.components";
import type { DiffComment } from "../diff/diff.component";
import { type MonacoApi, applyMonacoTheme, diffOverviewRulerOptions, loadMonaco, monacoLanguageFor, monacoScrollbarOptions, tokenHex } from "./monaco";
import { type MonacoReviewApi, attachReviewComments } from "./review-comments.monaco";

/** The page's theme: light or dark by its code ground (`--well`), whatever the theme is called (graphite, paper, …). */
export function pageTheme(host: HTMLElement): "dark" | "light" {
  const hex = tokenHex(getComputedStyle(host), "--well");
  if (hex && /^#[0-9a-f]{6}/i.test(hex)) {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * b! > 128 ? "light" : "dark";
  }
  return globalThis.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

/** Handed to `(ready)` each time an editor is built, for what only one app adds (symbol navigation, blame, saved scroll). */
export interface MonacoDiffReady {
  monaco: MonacoApi;
  /** The diff editor; `null` for a new file, which shows in a plain editor. */
  diff: monacoApi.editor.IStandaloneDiffEditor | null;
  /** The editor holding the new side (the diff's modified editor, or the plain one). */
  editor: monacoApi.editor.IStandaloneCodeEditor;
}

/**
 * `<orr-monaco-diff [before]="old" [after]="new" path="src/a.ts" />`: a changed file, the one way every
 * Orrery app shows one (IDE mode, Agent mode, Cloud, the review dialog) — Monaco's diff, read-only,
 * unchanged regions folded away, opened on its first change, coloured from the app's tokens. Inline by
 * default with one column of line numbers; `sideBySide` puts the two sides next to each other. A new
 * file (`before` empty) shows whole, every line marked added. New text for the same `path` refreshes in
 * place (scroll kept); a new `path` opens on its first change. Monaco loads on first use; until then (or
 * if it cannot) the new text shows plain.
 */
@Component({
  selector: "orr-monaco-diff",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  // Monaco builds its DOM outside Angular's view: these rules must reach it.
  encapsulation: ViewEncapsulation.None,
  imports: [OrrSpinnerComponent],
  host: { class: "orr-monaco-diff", "[attr.aria-busy]": "busy() || null" },
  template: `
    <div #view class="orr-md__view"></div>
    @if (busy()) { <orr-spinner class="orr-md__spin" size="lg" label="Loading the file" /> }
  `,
  styles: [
    `
      .orr-monaco-diff { display: block; position: relative; min-height: 0; background: var(--well); }
      .orr-md__view { position: absolute; inset: 0; font: 12px/18px var(--font-mono); white-space: pre; overflow: auto; }
      .orr-md__spin { position: absolute; inset: 0; margin: auto; color: var(--ink-3); z-index: 1; }
      .orr-monaco-diff .orr-md__current { box-shadow: inset 2px 0 0 var(--ui-ind); }
      .orr-monaco-diff .orr-md__note::after { content: ""; position: absolute; left: 4px; top: 50%; width: 6px; height: 6px; margin-top: -3px; border-radius: 50%; background: var(--ui-ind); }
    `,
  ],
})
export class OrrMonacoDiffComponent {
  readonly before = input("");
  readonly after = input("");
  /** The file: picks the grammar; a new path opens on its first change. */
  readonly path = input("");
  /** `null`: the page's. */
  readonly theme = input<"dark" | "light" | null>(null);
  /** The two sides next to each other (IDE mode's diff tab) instead of inline. */
  readonly sideBySide = input(false, { transform: booleanAttribute });
  /** Line comments as in IDE mode: hover "+" in the margin, drag a range, write. */
  readonly commentable = input(false, { transform: booleanAttribute });
  /** New-side lines that already carry a comment (marked in the margin). */
  readonly notes = input<readonly number[]>([]);
  /** A new-side line to bring to the centre and mark (the review's current change); `null`: none. */
  readonly reveal = input<number | null>(null);
  /** The new side's model URI (an app's symbol navigation keys on it); `null`: Monaco's own. */
  readonly modelUri = input<string | null>(null);
  /** The host is still fetching the file: the spinner shows, centred, until the text comes. */
  readonly loading = input(false, { transform: booleanAttribute });
  /** A comment written on the new side. */
  readonly comment = output<DiffComment>();
  readonly ready = output<MonacoDiffReady>();

  private readonly view = viewChild.required<ElementRef<HTMLElement>>("view");
  /** Monaco is loading or building the editor. */
  private readonly building = signal(true);
  protected readonly busy = computed(() => this.loading() || this.building());
  private monaco: MonacoApi | null = null;
  private diff: monacoApi.editor.IStandaloneDiffEditor | null = null;
  /** A new file: no old side to diff against (Monaco draws an empty old side as a removed line 1). */
  private added: monacoApi.editor.IStandaloneCodeEditor | null = null;
  private addedMarks: monacoApi.editor.IEditorDecorationsCollection | null = null;
  private marks: monacoApi.editor.IEditorDecorationsCollection | null = null;
  private comments: MonacoReviewApi | null = null;
  /** What the editor shows now: a refresh of the same file keeps its scroll. */
  private shown: { path: string; sideBySide: boolean; uri: string | null } | null = null;
  private token = 0;

  constructor() {
    effect(() => {
      const before = this.before();
      const after = this.after();
      const path = this.path();
      const sideBySide = this.sideBySide();
      const uri = this.modelUri();
      const el = this.view().nativeElement;
      if (this.loading()) return;
      untracked(() => void this.show(el, before, after, path, sideBySide, uri));
    });
    effect(() => {
      const theme = this.theme();
      if (this.monaco) applyMonacoTheme(this.monaco, theme ?? pageTheme(this.view().nativeElement));
    });
    effect(() => {
      const reveal = this.reveal();
      const notes = this.notes();
      untracked(() => this.mark(reveal, notes, true));
    });
    inject(DestroyRef).onDestroy(() => {
      this.token++;
      this.reset();
    });
  }

  private editor(): monacoApi.editor.IStandaloneCodeEditor | null {
    return this.added ?? this.diff?.getModifiedEditor() ?? null;
  }

  private async show(el: HTMLElement, before: string, after: string, path: string, sideBySide: boolean, uri: string | null): Promise<void> {
    const token = ++this.token;
    let monaco: MonacoApi;
    let lang: string;
    try {
      monaco = await loadMonaco();
      lang = await monacoLanguageFor(path);
    } catch {
      if (token === this.token && !this.editor()) el.textContent = after;
      if (token === this.token) this.building.set(false);
      return;
    }
    if (token !== this.token) return;
    this.monaco = monaco;
    applyMonacoTheme(monaco, this.theme() ?? pageTheme(el));
    const isNew = before === "";
    const same = this.shown?.path === path && this.shown.sideBySide === sideBySide && this.shown.uri === uri && (isNew ? !!this.added : !!this.diff);
    if (same) {
      this.refresh(before, after);
      return;
    }
    this.reset();
    el.textContent = "";
    this.building.set(true);
    this.shown = { path, sideBySide, uri };
    const common: monacoApi.editor.IEditorOptions = {
      readOnly: true,
      wordWrap: sideBySide ? "off" : "on",
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      automaticLayout: true,
      fontSize: 12,
      lineHeight: 18,
      renderLineHighlight: "none",
      renderWhitespace: "none",
      stickyScroll: { enabled: false },
      fixedOverflowWidgets: true,
      ...monacoScrollbarOptions(),
      glyphMargin: this.commentable() || this.notes().length > 0,
    };
    const modified = monaco.editor.createModel(after, lang, uri ? monaco.Uri.parse(uri) : undefined);
    if (isNew) {
      const editor = (this.added = monaco.editor.create(el, { ...common, model: modified }));
      this.markAdded();
      this.attachComments(monaco, editor);
      this.ready.emit({ monaco, diff: null, editor });
      this.mark(this.reveal(), this.notes(), true);
      if (this.reveal() === null) editor.revealLine(1);
      this.building.set(false);
      return;
    }
    const diff = (this.diff = monaco.editor.createDiffEditor(el, {
      ...common,
      renderSideBySide: sideBySide,
      useInlineViewWhenSpaceIsLimited: false,
      hideUnchangedRegions: { enabled: true, contextLineCount: 3, minimumLineCount: 4 },
      ...diffOverviewRulerOptions(),
    }));
    // inline: one column of line numbers (the new file's), not the old side's beside it
    if (!sideBySide) diff.getOriginalEditor().updateOptions({ lineNumbers: "off" });
    diff.setModel({ original: monaco.editor.createModel(before, lang), modified });
    this.attachComments(monaco, diff.getModifiedEditor());
    this.ready.emit({ monaco, diff, editor: diff.getModifiedEditor() });
    this.mark(this.reveal(), this.notes(), false);
    // shortcut: a diff the worker never answers still drops the spinner after 3 s (the text shows, uncoloured)
    // keyed on the editor, not the token: a same-file refresh takes a new token and must not strand the spinner
    setTimeout(() => this.diff === diff && this.building.set(false), 3000);
    // The diff computes in the worker: open on the first change once it lands (unless a line is asked for).
    const once = diff.onDidUpdateDiff(() => {
      once.dispose();
      if (this.diff !== diff) return;
      this.building.set(false);
      const want = this.reveal();
      const first = diff.getLineChanges()?.[0];
      const line = want ?? (first ? Math.max(1, first.modifiedStartLineNumber) : null);
      if (line !== null) diff.getModifiedEditor().revealLineInCenter(line);
    });
  }

  /** New text for the file on show: written into the live models (value-guarded), scroll kept. */
  private refresh(before: string, after: string): void {
    if (this.added) {
      const m = this.added.getModel();
      if (m && m.getValue() !== after) {
        m.setValue(after);
        this.markAdded();
      }
      return;
    }
    const m = this.diff?.getModel();
    if (!m) return;
    if (m.original.getValue() !== before) m.original.setValue(before);
    if (m.modified.getValue() !== after) m.modified.setValue(after);
  }

  private markAdded(): void {
    const editor = this.added;
    const model = editor?.getModel();
    if (!editor || !model) return;
    this.addedMarks?.clear();
    // every line is new: Monaco's own inserted-line colours, as the diff draws them
    this.addedMarks = editor.createDecorationsCollection([
      { range: model.getFullModelRange(), options: { isWholeLine: true, className: "line-insert", linesDecorationsClassName: "gutter-insert" } },
    ]);
  }

  /** The current change (a bar beside it, centred when `scroll`) and the commented lines. */
  private mark(reveal: number | null, notes: readonly number[], scroll: boolean): void {
    const editor = this.editor();
    if (!editor) return;
    const ds: monacoApi.editor.IModelDeltaDecoration[] = notes.map((n) => ({
      range: { startLineNumber: n, startColumn: 1, endLineNumber: n, endColumn: 1 },
      options: { isWholeLine: true, glyphMarginClassName: "orr-md__note" },
    }));
    if (reveal !== null) ds.push({ range: { startLineNumber: reveal, startColumn: 1, endLineNumber: reveal, endColumn: 1 }, options: { isWholeLine: true, className: "orr-md__current" } });
    this.marks?.clear();
    this.marks = editor.createDecorationsCollection(ds);
    if (scroll && reveal !== null) editor.revealLineInCenter(reveal);
  }

  private attachComments(monaco: MonacoApi, editor: monacoApi.editor.IStandaloneCodeEditor): void {
    if (!this.commentable()) return;
    this.comments = attachReviewComments(monaco, editor, {
      save: (from, to, note) => {
        const model = editor.getModel();
        const lines: string[] = [];
        for (let n = from; n <= to; n++) lines.push(model?.getLineContent(n) ?? "");
        this.comment.emit({ path: this.path(), line: from, to, side: "new", text: note, index: -1, quote: lines[0] ?? "", lines });
        // the host queues it (the review); the editor keeps no card of its own
        this.comments?.setComments([]);
      },
      remove: () => undefined,
    });
  }

  /** Drops whichever editor is up (diff or added) with its models and comments. */
  private reset(): void {
    this.comments?.dispose();
    this.comments = null;
    this.marks = null;
    this.addedMarks = null;
    this.shown = null;
    const m = this.diff?.getModel();
    this.diff?.dispose();
    m?.original.dispose();
    m?.modified.dispose();
    this.diff = null;
    const a = this.added?.getModel();
    this.added?.dispose();
    a?.dispose();
    this.added = null;
  }
}
