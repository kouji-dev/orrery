import { ChangeDetectionStrategy, Component, DestroyRef, ElementRef, booleanAttribute, effect, inject, input, output, untracked, viewChild } from "@angular/core";
import type * as monacoApi from "monaco-editor";

import type { DiffComment } from "../diff/diff.component";
import { type MonacoApi, applyMonacoTheme, diffOverviewRulerOptions, loadMonaco, monacoLanguageFor, monacoScrollbarOptions } from "./monaco";
import { type MonacoReviewApi, attachReviewComments } from "./review-comments.monaco";

/** The page's theme, from the closest `[data-theme]` (else the system's). */
function pageTheme(host: HTMLElement): "dark" | "light" {
  const t = host.closest("[data-theme]")?.getAttribute("data-theme") ?? document.documentElement.getAttribute("data-theme");
  if (t === "light" || t === "dark") return t;
  return globalThis.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

/**
 * `<orr-monaco-diff [before]="old" [after]="new" path="src/a.ts" />`: a changed file the way IDE mode
 * shows it — Monaco's inline diff, read-only, unchanged regions folded away, opened on its first
 * change, coloured from the app's tokens. The changes view of Agent mode and Cloud draws it whenever
 * both sides of the file are known. Monaco loads on first use; until then (or if it cannot) the new
 * text shows plain.
 */
@Component({
  selector: "orr-monaco-diff",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "orr-monaco-diff" },
  template: `<div #view class="orr-md__view"></div>`,
  styles: [
    `
      :host { display: block; position: relative; min-height: 0; background: var(--well); }
      .orr-md__view { position: absolute; inset: 0; font: 12px/18px var(--font-mono); white-space: pre; overflow: auto; }
    `,
  ],
})
export class OrrMonacoDiffComponent {
  readonly before = input("");
  readonly after = input("");
  /** The file: picks the grammar. */
  readonly path = input("");
  /** `null`: the page's. */
  readonly theme = input<"dark" | "light" | null>(null);
  /** Line comments as in IDE mode: hover "+" in the margin, drag a range, write. */
  readonly commentable = input(false, { transform: booleanAttribute });
  /** A comment written on the new side. */
  readonly comment = output<DiffComment>();

  private readonly view = viewChild.required<ElementRef<HTMLElement>>("view");
  private monaco: MonacoApi | null = null;
  private diff: monacoApi.editor.IStandaloneDiffEditor | null = null;
  /** A new file: no old side to diff against (Monaco would draw its empty line 1 as removed). */
  private added: monacoApi.editor.IStandaloneCodeEditor | null = null;
  private comments: MonacoReviewApi | null = null;
  private token = 0;

  constructor() {
    effect(() => {
      const before = this.before();
      const after = this.after();
      const path = this.path();
      const el = this.view().nativeElement;
      untracked(() => void this.show(el, before, after, path));
    });
    effect(() => {
      const theme = this.theme();
      if (this.monaco) applyMonacoTheme(this.monaco, theme ?? pageTheme(this.view().nativeElement));
    });
    inject(DestroyRef).onDestroy(() => {
      this.token++;
      this.reset();
    });
  }

  private async show(el: HTMLElement, before: string, after: string, path: string): Promise<void> {
    const token = ++this.token;
    let monaco: MonacoApi;
    let lang: string;
    try {
      monaco = await loadMonaco();
      lang = await monacoLanguageFor(path);
    } catch {
      if (token === this.token && !this.diff && !this.added) el.textContent = after;
      return;
    }
    if (token !== this.token) return;
    this.monaco = monaco;
    applyMonacoTheme(monaco, this.theme() ?? pageTheme(el));
    const common: monacoApi.editor.IEditorOptions = {
      readOnly: true,
      wordWrap: "on",
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      automaticLayout: true,
      fontSize: 12,
      lineHeight: 18,
      renderLineHighlight: "none",
      stickyScroll: { enabled: false },
      fixedOverflowWidgets: true,
      ...monacoScrollbarOptions(),
      glyphMargin: this.commentable(),
    };
    if (before === "") {
      if (!this.added) {
        this.reset();
        el.textContent = "";
        this.added = monaco.editor.create(el, common);
        this.attachComments(monaco, this.added);
      }
      const editor = this.added;
      const prev = editor.getModel();
      const model = monaco.editor.createModel(after, lang);
      editor.setModel(model);
      prev?.dispose();
      // every line is new: Monaco's own inserted-line colours, as the diff draws them
      editor.createDecorationsCollection([
        { range: model.getFullModelRange(), options: { isWholeLine: true, className: "line-insert", linesDecorationsClassName: "gutter-insert" } },
      ]);
      editor.revealLine(1);
      return;
    }
    if (!this.diff) {
      this.reset();
      el.textContent = "";
      // IDE mode's inline review diff (unified-code), minus its symbol navigation.
      this.diff = monaco.editor.createDiffEditor(el, {
        ...common,
        renderSideBySide: false,
        hideUnchangedRegions: { enabled: true, contextLineCount: 3, minimumLineCount: 4 },
        ...diffOverviewRulerOptions(),
      });
      // one column of line numbers (the new file's): inline mode would add the old side's beside it
      this.diff.getOriginalEditor().updateOptions({ lineNumbers: "off" });
      this.attachComments(monaco, this.diff.getModifiedEditor());
    }
    const diff = this.diff;
    const prev = diff.getModel();
    diff.setModel({ original: monaco.editor.createModel(before, lang), modified: monaco.editor.createModel(after, lang) });
    prev?.original.dispose();
    prev?.modified.dispose();
    // The diff computes in the worker: open on the first change once it lands.
    const once = diff.onDidUpdateDiff(() => {
      once.dispose();
      if (token !== this.token) return;
      const first = diff.getLineChanges()?.[0];
      if (first) diff.getModifiedEditor().revealLineInCenter(Math.max(1, first.modifiedStartLineNumber));
    });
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
