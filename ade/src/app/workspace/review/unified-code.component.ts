import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  EventEmitter,
  inject,
  Input,
  Output,
  signal,
} from "@angular/core";
import type * as monacoApi from "monaco-editor";

import { ReviewStore } from "../../agents/review.store";
import { EditorNavService } from "../../commands/editor-nav.service";
import { UiStore } from "../../ui/ui.store";
import { registerEditor } from "../editor-cap";
import { applyMonacoDensity } from "../monaco-loader";
import { diffModelUri } from "../nav-providers";
import { NavProvidersService } from "../nav-providers.service";
import { ScrollStateService } from "../scroll-state.service";
import { DiffStats, lineChangeStats } from "./chunk-stats";
import { attachReviewComments, type MonacoDiffReady, type MonacoReviewApi, OrrMonacoDiffComponent } from "@orrery/ui";

/**
 * Unified inline-review code surface for the agent diff view + file view: the
 * one shared Monaco view (`orr-monaco-diff`, inline, unchanged regions folded,
 * opened on the first change). `view="file"` is the same view with both sides
 * equal and nothing folded. What only the ADE adds hangs off its `(ready)`:
 * review comments with their cards (the ReviewStore queue), symbol navigation
 * on the new side, the saved scroll per agent:file, density, the header stats
 * and the global editor cap.
 *
 * NOTE: Inputs use decorator @Input backed by signals (repo pattern) so the
 * component is testable under vitest JIT.
 */
@Component({
  selector: "app-unified-code",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrMonacoDiffComponent],
  // The pane fill (app-unified-code), .code-host and the Monaco surface +
  // diff-tint recolour are all shared recipes in styles.css.
  template: `
    @if (demoted() === newText()) {
      <div class="code-host">{{ newText() }}</div>
    } @else {
      <orr-monaco-diff class="code-host" [before]="oldText()" [after]="newText()" [path]="file()"
        [modelUri]="uri()" [theme]="ui.tweaks().theme" (ready)="onReady($event)" />
    }
  `,
})
export class UnifiedCodeComponent {
  private readonly review = inject(ReviewStore);
  protected readonly ui = inject(UiStore);
  private readonly editorNav = inject(EditorNavService);
  private readonly scroll = inject(ScrollStateService);
  private readonly nav = inject(NavProvidersService);

  // Inputs: decorator @Input backed by signals (vitest JIT / NG0950 pattern).
  readonly agent = signal("");
  readonly file = signal("");
  readonly view = signal<"diff" | "file">("diff");
  readonly oldText = signal("");
  readonly newText = signal("");
  readonly lang = signal("");

  @Input("agent") set agentInput(v: string) { this.agent.set(v); }
  @Input("file") set fileInput(v: string) { this.file.set(v); }
  @Input("view") set viewInput(v: "diff" | "file") { this.view.set(v); }
  @Input("oldText") set oldTextInput(v: string) { this.oldText.set(v); }
  @Input("newText") set newTextInput(v: string) { this.newText.set(v); }
  @Input("lang") set langInput(v: string) { this.lang.set(v); }

  /** Exact header stats from the diff editor's own line changes (null for view="file"). */
  @Output() readonly stats = new EventEmitter<DiffStats | null>();

  /** The new-side model's uri, keyed for symbol navigation. */
  protected readonly uri = computed(() => (this.agent() && this.file() ? diffModelUri(this.agent(), this.file()) : null));
  /** The text the editor cap demoted this view to (plain until the text moves). */
  protected readonly demoted = signal<string | null>(null);

  private editor: monacoApi.editor.IStandaloneCodeEditor | null = null;
  private diffEditor: monacoApi.editor.IStandaloneDiffEditor | null = null;
  private subs: monacoApi.IDisposable[] = [];
  private api: MonacoReviewApi | null = null;
  /** Unhooks this component's entry in the global editor cap (A0.6). */
  private unregisterCap: (() => void) | null = null;
  /** Bumped when a new editor is live, so dependent effects re-push. */
  private readonly viewGen = signal(0);
  /** The diff view state waiting to be saved (written on a short delay: scrolling fires often). */
  private pendingSave: (() => void) | null = null;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    // Density switch → push the new code metrics into the live editor.
    effect(() => {
      void this.ui.tweaks().density;
      this.viewGen();
      applyMonacoDensity(this.diffEditor ?? this.editor);
    });
    // File tab: the whole file, its changes still coloured; Diff tab: unchanged regions folded.
    effect(() => {
      const fold = this.view() === "diff";
      this.viewGen();
      this.diffEditor?.updateOptions({ hideUnchangedRegions: { enabled: fold, contextLineCount: 3, minimumLineCount: 4 } });
    });
    // Stats with no diff to wait for: a new file (plain editor), or view="file".
    effect(() => {
      const oldText = this.oldText();
      const newText = this.newText();
      const mode = this.view();
      this.viewGen();
      if (!this.editor) return;
      if (mode === "file") this.stats.emit(null);
      else if (!this.diffEditor) this.stats.emit(lineChangeStats([], oldText, newText));
    });
    // Push comment updates into the live editor (add/remove/clear from anywhere).
    effect(() => {
      const agent = this.agent();
      const file = this.file();
      const mode = this.view();
      this.viewGen(); // re-run once a fresh editor is mounted
      const comments = this.review
        .list(agent)
        .filter((c) => c.file === file && c.view === mode)
        .map((c) => ({ id: c.id, fromLine: c.fromLine, toLine: c.toLine, note: c.note }));
      this.api?.setComments(comments);
    });
    // Go-to-line / open-at-line (B2.3): consume a posted nav target once the
    // editor for that agent+file is live.
    effect(() => {
      const t = this.editorNav.target();
      this.viewGen();
      const editor = this.editor;
      const model = editor?.getModel();
      if (!t || !editor || !model) return;
      if (t.agentId !== this.agent() || t.file !== this.file()) return;
      const line = Math.max(1, Math.min(t.line, model.getLineCount()));
      editor.setPosition({ lineNumber: line, column: Math.max(1, t.col) });
      editor.revealLineInCenter(line);
      editor.focus();
      this.editorNav.consume(t);
    });
    inject(DestroyRef).onDestroy(() => this.release());
  }

  /** A fresh editor from the shared view: hang the ADE's extras on it. */
  protected onReady({ monaco, diff, editor }: MonacoDiffReady): void {
    this.release();
    this.editor = editor;
    this.diffEditor = diff;
    editor.updateOptions({ glyphMargin: true }); // review-comment hover + / anchors
    const mode = this.view();
    if (mode === "diff") {
      const key = { agent: this.agent(), file: this.file() };
      const saved = this.scroll.getDiffView(key.agent, key.file);
      // the shared view opens on the first change (a new file: on line 1) right after this; the saved place wins, after it
      const restore = (): void => {
        if (saved) queueMicrotask(() => (diff ? diff.restoreViewState(saved) : editor.restoreViewState(saved.modified)));
      };
      if (diff) {
        let first = true;
        this.subs.push(
          diff.onDidUpdateDiff(() => {
            // read the LIVE inputs — in-place refreshes reuse this editor
            this.stats.emit(lineChangeStats(diff.getLineChanges() ?? [], this.oldText(), this.newText()));
            if (first) restore();
            first = false;
          }),
        );
      } else restore();
      this.subs.push(
        editor.onDidScrollChange(() => {
          // a new file shows in a plain editor: its state goes in as the diff's new side
          const state = diff ? diff.saveViewState() : { original: null, modified: editor.saveViewState(), modelState: null };
          this.pendingSave = () => this.scroll.saveDiffView(key.agent, key.file, state);
          clearTimeout(this.saveTimer);
          this.saveTimer = setTimeout(() => this.flushSave(), 250);
        }),
      );
    }
    this.api = attachReviewComments(monaco, editor, {
      save: (fromLine, toLine, note) => this.saveComment(fromLine, toLine, note),
      remove: (id) => this.review.remove(this.agent(), id),
    });
    // Symbol navigation on the new side: hover, Ctrl+click, references —
    // the same providers the file editor uses, keyed by the diff model uri.
    this.nav.ensureOpener(monaco);
    this.nav.ensureLanguage(monaco, editor.getModel()?.getLanguageId() ?? "plaintext");
    // A0.6 editor cap: demote to plain text to bound the webview heap.
    this.unregisterCap = registerEditor(() => {
      if (this.editor !== editor) return; // superseded
      this.release();
      this.demoted.set(this.newText());
    });
    this.viewGen.update((n) => n + 1);
  }

  private flushSave(): void {
    clearTimeout(this.saveTimer);
    this.pendingSave?.();
    this.pendingSave = null;
  }

  /** Drops what this component hung on the live editor (the shared view owns the editor itself). */
  private release(): void {
    this.flushSave();
    this.unregisterCap?.();
    this.unregisterCap = null;
    this.api?.dispose();
    this.api = null;
    for (const s of this.subs) s.dispose();
    this.subs = [];
    this.editor = null;
    this.diffEditor = null;
  }

  private saveComment(fromLine: number, toLine: number, note: string): void {
    const model = this.editor?.getModel();
    if (!model) return;
    const lines = model.getLineCount();
    const from = Math.max(1, Math.min(fromLine, lines));
    const to = Math.max(from, Math.min(toLine, lines));
    const text: string[] = [];
    for (let n = from; n <= to; n++) text.push(model.getLineContent(n));
    this.review.add(this.agent(), {
      file: this.file(),
      view: this.view(),
      lang: this.lang(),
      fromLine: from,
      toLine: to,
      side: this.view() === "diff" ? "new" : "file",
      snippet: (text[0] ?? "").trim(),
      lines: text,
      note,
    });
  }
}
