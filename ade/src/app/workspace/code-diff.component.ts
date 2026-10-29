import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  DestroyRef,
  inject,
  input,
  signal,
} from "@angular/core";
import type * as monacoApi from "monaco-editor";
import { type MonacoDiffReady, OrrMonacoDiffComponent } from "@orrery/ui";

import { BlameLine } from "../models";
import { UiStore } from "../ui/ui.store";
import { registerEditor } from "./editor-cap";
import { diffModelUri } from "./nav-providers";
import { NavProvidersService } from "./nav-providers.service";
import { applyMonacoDensity, MonacoApi, monacoLanguage } from "./monaco-loader";

/** Stable per-author hue (mirrors AuthorAvatarComponent / file-blame). */
function authorColor(author: string): string {
  let hash = 0;
  for (let i = 0; i < author.length; i++) hash = ((hash * 31) + author.charCodeAt(i)) >>> 0;
  const hue = ((hash % 300) + 30) % 360;
  return `hsl(${hue}, 60%, 66%)`;
}

// ----- dynamic style rules for blame injected-text (color + age fade) -----

const BLAME_STYLE_ID = "cd-blame-styles";
const blameClasses = new Set<string>();

function blameSheet(): HTMLStyleElement {
  let el = document.getElementById(BLAME_STYLE_ID) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = BLAME_STYLE_ID;
    document.head.appendChild(el);
  }
  return el;
}

/** Class for one (author, fade-bucket) pair; the rule is created on first use.
 *  Only color/background styling — column width comes from the padded content,
 *  so the density token scanner has nothing to flag. */
function blameClass(author: string, fade: number): string {
  let hash = 0;
  const key = `${author}|${fade}`;
  for (let i = 0; i < key.length; i++) hash = ((hash * 33) + key.charCodeAt(i)) >>> 0;
  const cls = `cd-blame-${hash.toString(36)}`;
  if (!blameClasses.has(cls)) {
    blameClasses.add(cls);
    blameSheet().sheet?.insertRule(
      `.${cls} { color: ${authorColor(author)}; background: color-mix(in oklch, var(--ui-ink), transparent ${fade}%); }`,
    );
  }
  return cls;
}

/** Injected-text blame decorations for one side: a fixed-width author column
 *  rendered before each line, IntelliJ-style age fade (recent = stronger). */
export function blameDecorations(
  monaco: MonacoApi,
  lineCount: number,
  lines: BlameLine[],
): monacoApi.editor.IModelDeltaDecoration[] {
  let minW = Infinity;
  let maxW = -Infinity;
  for (const l of lines) {
    if (l.when) {
      if (l.when < minW) minW = l.when;
      if (l.when > maxW) maxW = l.when;
    }
  }
  const span = maxW - minW || 1;
  const out: monacoApi.editor.IModelDeltaDecoration[] = [];
  const n = Math.min(lineCount, lines.length);
  for (let i = 1; i <= n; i++) {
    const b = lines[i - 1];
    if (!b) continue;
    const who = (b.author || "").trim();
    const label = (who.length > 13 ? who.slice(0, 12) + "…" : who).padEnd(14, " ");
    // newest = age 0 (strong tint), oldest = age 1 (faded); uncommitted
    // (when 0) counts as newest so working-tree edits stand out brightest.
    const age = !b.when ? 0 : maxW > -Infinity ? (maxW - b.when) / span : 0;
    const fade = 78 + Math.round(age * 18); // 78%..96% transparent
    out.push({
      range: new monaco.Range(i, 1, i, 1),
      options: {
        before: { content: label, inlineClassName: blameClass(who, fade) },
      },
    });
  }
  return out;
}

/**
 * Side-by-side diff surface (commit / range / history inspection): the one
 * shared Monaco view (`orr-monaco-diff`) with `sideBySide`. The old/new split
 * is resizable via Monaco's built-in sash. What only the ADE adds hangs off its
 * `(ready)`: the "Annotate" per-line committer column on each side, symbol
 * navigation on the new side, the grammar from `lang`, density and the global
 * editor cap.
 */
@Component({
  selector: "app-code-diff",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrMonacoDiffComponent],
  // .code-host and the Monaco surface/diff-tint recolour are the shared
  // recipes in styles.css; the host fill comes from the app-code-diff rule
  // there, so this component ships no styles of its own.
  template: `
    @if (demoted() === newText()) {
      <div class="code-host">{{ newText() }}</div>
    } @else {
      <orr-monaco-diff class="code-host" sideBySide [before]="oldText()" [after]="newText()" [path]="file()" [modelUri]="uri()"
        [theme]="ui.tweaks().theme" (ready)="onReady($event)" />
    }
  `,
})
export class CodeDiffComponent {
  readonly oldText = input<string>("");
  readonly newText = input<string>("");
  readonly lang = input<string>("");
  /** Root id + worktree-relative path of the NEW side, when the caller knows
   *  them: turns on symbol navigation (hover / Ctrl+click / references) on
   *  that side. Left empty by surfaces whose new side is not a worktree file
   *  (a revision in the file history). */
  readonly agent = input<string>("");
  readonly file = input<string>("");
  /** Annotate: show a per-line committer column on each side of the diff. */
  readonly showBlame = input<boolean>(false);
  /** Blame for the OLD (left) side — one entry per line of `oldText`. */
  readonly oldBlame = input<BlameLine[]>([]);
  /** Blame for the NEW (right) side — one entry per line of `newText`. */
  readonly newBlame = input<BlameLine[]>([]);

  protected readonly ui = inject(UiStore);
  private readonly nav = inject(NavProvidersService);
  protected readonly uri = computed(() => (this.agent() && this.file() ? diffModelUri(this.agent(), this.file()) : null));
  /** The text the editor cap demoted this view to (plain until the text moves). */
  protected readonly demoted = signal<string | null>(null);
  /** The live editor from the shared view; `diff` is null for a new file (one plain editor). */
  private readonly live = signal<MonacoDiffReady | null>(null);
  private blameCollections: monacoApi.editor.IEditorDecorationsCollection[] = [];
  /** Unhooks this component's entry in the global editor cap (A0.6). */
  private unregisterCap: (() => void) | null = null;

  constructor() {
    // Density switch → push the new code metrics into the live editor.
    effect(() => {
      void this.ui.tweaks().density;
      const r = this.live();
      applyMonacoDensity(r?.diff ?? r?.editor ?? null);
    });
    // The grammar comes from `lang` (the path may be unknown: a local-history snapshot).
    effect(() => {
      const lang = this.lang();
      const r = this.live();
      if (r) void this.setLanguage(r, lang);
    });
    // Blame toggles without rebuilding the editor.
    effect(() => {
      const show = this.showBlame();
      const oldB = this.oldBlame();
      const newB = this.newBlame();
      const r = this.live();
      this.applyBlame(r, show, oldB, newB);
    });
    inject(DestroyRef).onDestroy(() => this.release());
  }

  protected onReady(r: MonacoDiffReady): void {
    this.release();
    if (this.uri()) this.nav.ensureOpener(r.monaco);
    // A0.6 editor cap: demote to plain text to bound the webview heap.
    this.unregisterCap = registerEditor(() => {
      if (this.live() !== r) return; // superseded — nothing to demote
      this.release();
      this.demoted.set(this.newText());
    });
    this.live.set(r);
  }

  private async setLanguage(r: MonacoDiffReady, lang: string): Promise<void> {
    const id = await monacoLanguage(lang);
    if (this.live() !== r) return;
    const models = r.diff ? [r.diff.getModel()?.original, r.diff.getModel()?.modified] : [r.editor.getModel()];
    for (const m of models) if (m && m.getLanguageId() !== id) r.monaco.editor.setModelLanguage(m, id);
    if (this.uri()) this.nav.ensureLanguage(r.monaco, id);
  }

  private release(): void {
    this.unregisterCap?.();
    this.unregisterCap = null;
    for (const c of this.blameCollections) c.clear();
    this.blameCollections = [];
    this.live.set(null);
  }

  private applyBlame(r: MonacoDiffReady | null, show: boolean, oldB: BlameLine[], newB: BlameLine[]): void {
    for (const c of this.blameCollections) c.clear();
    this.blameCollections = [];
    if (!show || !r) return;
    const original = r.diff?.getOriginalEditor();
    const modified = r.diff?.getModifiedEditor() ?? r.editor;
    const oldModel = original?.getModel();
    const newModel = modified.getModel();
    if (oldB.length && original && oldModel) {
      this.blameCollections.push(original.createDecorationsCollection(blameDecorations(r.monaco, oldModel.getLineCount(), oldB)));
    }
    if (newB.length && newModel) {
      this.blameCollections.push(modified.createDecorationsCollection(blameDecorations(r.monaco, newModel.getLineCount(), newB)));
    }
  }
}
