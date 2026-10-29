import { ChangeDetectionStrategy, Component, type Signal, computed, inject, signal } from "@angular/core";
import { KjDialogRef } from "@kouji-ui/core";

import { OrrDialogFootDirective, OrrDialogActionsDirective, OrrDialogShellComponent, OrrDialogTitleDirective } from "../containers/dialog-shell.component";
import { diffStat } from "../diff/diff-model";
import { type DiffComment, OrrDiffComponent } from "../diff/diff.component";
import type { DiffLine } from "../diff/diff-model";
import { OrrMonacoDiffComponent } from "../code/monaco-diff.component";
import { OrrIconComponent } from "../icon/icon.component";
import { OrrKbdComponent } from "../status/kbd.component";
import { ChangesReview } from "./changes-review";
import { OrrFileTreeComponent } from "./file-tree.component";

/** What the review dialog shows and where its comments go. */
export interface ChangesExpandContext {
  review: ChangesReview;
  /** `Review · stripe-retry`. */
  title: string;
  commentable: boolean;
  /** The comment box label before `path:Lnn` (default `Comment on`). */
  commentLabel?: string;
  /** Commented line numbers per path: a snapshot, or a signal so a comment added in the dialog shows at once. */
  notes: Readonly<Record<string, readonly number[]>> | Signal<Readonly<Record<string, readonly number[]>>>;
  /** What the diff says for a file with no lines yet. */
  emptyText?: (path: string) => string;
  onComment: (c: DiffComment) => void;
}

/** The VCS letter as the review head names it. */
const STATE_WORD: Record<string, string> = { A: "Added", M: "Modified", D: "Deleted", R: "Renamed", C: "Conflicted", U: "Conflicted", "?": "Untracked", "!": "Ignored" };

/** The new-side line of the change starting at `i`: its first line there, else where a removal sat. */
export function newSideLine(lines: readonly DiffLine[], i: number): number {
  for (let k = i; k < lines.length; k++) if (lines[k]!.b !== undefined) return lines[k]!.b!;
  for (let k = i - 1; k >= 0; k--) if (lines[k]!.b !== undefined) return lines[k]!.b!;
  return 1;
}

/** True when a key event comes from a place the person types in. */
export function isTyping(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  const tag = t?.tagName?.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || !!t?.isContentEditable;
}

/**
 * The Expand dialog of `orr-changes-panel` (App-00): the file tree on the left, the whole file with
 * its changes on the right, the current change marked. Keys (scoped to the dialog): N / J next change
 * and P / K previous, across files; ] / [ next / previous file; Esc (kouji's overlay) closes.
 * Opened by the panel through `KjDialogService`; `bind()` hands it the review.
 */
@Component({
  selector: "orr-changes-expand",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrDialogShellComponent,
    OrrDialogActionsDirective,
    OrrDialogFootDirective,
    OrrDialogTitleDirective,
    OrrFileTreeComponent,
    OrrDiffComponent,
    OrrIconComponent,
    OrrMonacoDiffComponent,
    OrrKbdComponent,
  ],
  host: { "(keydown)": "onKey($event)" },
  styles: [
    `
      .orr-expand { display: grid; grid-template-columns: 290px minmax(0, 1fr); gap: 0; height: min(72vh, 700px); margin: 0 -18px -14px; border-top: 1px solid var(--hair); border-bottom: 1px solid var(--hair); }
      .orr-expand > orr-filetree { border-right: 1px solid var(--hair); min-height: 0; }
      .orr-expand__file { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .orr-expand__head { flex: none; padding: var(--sp-4) var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); }
      .orr-expand__facts { display: flex; gap: var(--sp-4); font-size: var(--fs-badge); font-variant-numeric: tabular-nums; }
      .orr-expand__path { display: flex; align-items: center; gap: var(--sp-3); margin-top: var(--sp-1); color: var(--ink-2); font-size: var(--fs-meta); min-width: 0; }
      .orr-expand__path span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .orr-expand__file > orr-diff, .orr-expand__file > orr-monaco-diff { flex: 1; min-height: 0; }
      .orr-expand__where { font-family: var(--font-mono); font-size: var(--fs-meta); color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; min-width: 0; }
      .orr-expand__pos { font-size: var(--fs-meta); color: var(--ink-4); }
      .orr-expand__legend { display: flex; flex-wrap: wrap; gap: 14px; margin-right: auto; color: var(--ink-3); font-size: var(--fs-meta); }
      .orr-expand__legend > span, .orr-expand__esc { display: inline-flex; align-items: center; gap: var(--sp-2); }
      .orr-expand__esc { color: var(--ink-3); font-size: var(--fs-meta); }
    `,
  ],
  template: `
    @if (ctx(); as c) {
      <orr-dialog-shell size="xl" [heading]="c.title">
        <ng-container orrDialogTitle>
          @if (file(); as f) {
            <span class="orr-expand__where" data-testid="expand-path">{{ f.path }}</span>
            <span class="orr-expand__pos" data-testid="expand-pos">{{ c.review.position() }}</span>
          }
        </ng-container>
        <button orrDialogActions type="button" class="o-btn o-btn--outline o-btn--sm" title="Previous file · [" (click)="c.review.stepFile(-1)">
          <orr-icon name="chevron-up" size="sm" />File<orr-kbd keys="[" [inline]="true" />
        </button>
        <button orrDialogActions type="button" class="o-btn o-btn--outline o-btn--sm" title="Next file · ]" (click)="c.review.stepFile(1)">
          <orr-icon name="chevron-down" size="sm" />File<orr-kbd keys="]" [inline]="true" />
        </button>
        <button orrDialogActions type="button" class="o-btn o-btn--outline o-btn--sm" title="Previous change · P" (click)="c.review.stepChange(-1)">
          <orr-icon name="arrow-up" size="sm" />Change<orr-kbd keys="P" [inline]="true" />
        </button>
        <button orrDialogActions type="button" class="o-btn o-btn--outline o-btn--sm" title="Next change · N" (click)="c.review.stepChange(1)">
          <orr-icon name="arrow-down" size="sm" />Change<orr-kbd keys="N" [inline]="true" />
        </button>
        <div class="orr-expand">
          <orr-filetree [files]="c.review.files()" [selected]="file()?.path ?? null" (fileOpen)="c.review.select($event)"
            [mode]="c.review.mode()" (modeChange)="c.review.mode.set($event)" />
          @if (file(); as f) {
            <div class="orr-expand__file">
              <div class="orr-expand__head" data-testid="expand-file-head">
                <div class="orr-expand__facts">
                  <span style="color:var(--ink-3)">{{ hunk() }}</span>
                  <span [style.color]="stateInk(f.status)">{{ stateWord(f.status) }}</span>
                  @if (stat().add) { <span style="color:var(--code-add-ink)">+{{ stat().add }}</span> }
                  @if (stat().del) { <span style="color:var(--code-del-ink)">−{{ stat().del }}</span> }
                </div>
                <div class="orr-expand__path"><orr-icon name="file" [size]="13" /><span>{{ f.path }}</span></div>
              </div>
              @if (f.before !== undefined && f.after !== undefined) {
                <!-- the panel's Monaco, the current change brought to the centre -->
                <orr-monaco-diff [before]="f.before" [after]="f.after" [path]="f.path" [reveal]="revealLine()"
                  [commentable]="c.commentable" [notes]="notesFor(c, f.path)" (comment)="c.onComment($event)" />
              } @else if (f.reading) {
                <orr-monaco-diff [path]="f.path" loading />
              } @else {
                <orr-diff [lines]="f.lines" [file]="f.path" whole [fileHead]="false" [keys]="false" [current]="c.review.currentLine()"
                  [commentable]="c.commentable" [commentLabel]="c.commentLabel ?? 'Comment on'" [notes]="notesFor(c, f.path)"
                  [emptyText]="c.emptyText?.(f.path) ?? 'No changes'" (comment)="c.onComment($event)" />
              }
            </div>
          }
        </div>
        <span orrDialogFoot class="orr-expand__legend">
          <span><orr-kbd keys="N" /><orr-kbd keys="P" /> next / previous change, across files</span>
          <span><orr-kbd keys="]" /><orr-kbd keys="[" /> next / previous file</span>
          @if (c.commentable) { <span>click a line number to comment</span> }
        </span>
        <span orrDialogFoot class="orr-expand__esc"><orr-kbd keys="Esc" /> back to where you were</span>
      </orr-dialog-shell>
    }
  `,
})
export class OrrChangesExpandComponent {
  readonly ctx = signal<ChangesExpandContext | null>(null);
  readonly file = computed(() => this.ctx()?.review.current() ?? null);
  readonly stat = computed(() => diffStat(this.file()?.lines ?? []));
  /** The whole file as one hunk: `@@ -1,old +1,new @@`. */
  readonly hunk = computed(() => {
    const ls = this.file()?.lines ?? [];
    const old = ls.filter((l) => l.t === "ctx" || l.t === "del").length;
    const neu = ls.filter((l) => l.t === "ctx" || l.t === "add").length;
    return `@@ -1,${old} +1,${neu} @@`;
  });
  /** The current change as a new-side line, for Monaco. */
  readonly revealLine = computed(() => {
    const i = this.ctx()?.review.currentLine() ?? -1;
    return i < 0 ? null : newSideLine(this.file()?.lines ?? [], i);
  });
  readonly ref = inject(KjDialogRef, { optional: true });

  protected notesFor(c: ChangesExpandContext, path: string): readonly number[] {
    const n = typeof c.notes === "function" ? c.notes() : c.notes;
    return n[path] ?? [];
  }

  protected stateWord(s: string | undefined): string {
    return STATE_WORD[s || "M"] ?? "Modified";
  }

  protected stateInk(s: string | undefined): string {
    return s === "A" ? "var(--vcs-added)" : s === "D" ? "var(--vcs-deleted)" : s === "R" ? "var(--vcs-renamed)" : "var(--vcs-modified)";
  }

  bind(ctx: ChangesExpandContext): void {
    this.ctx.set(ctx);
  }

  onKey(e: KeyboardEvent): void {
    const c = this.ctx();
    if (!c || e.ctrlKey || e.metaKey || e.altKey || isTyping(e)) return;
    const k = e.key.toLowerCase();
    if (k === "n" || k === "j") c.review.stepChange(1);
    else if (k === "p" || k === "k") c.review.stepChange(-1);
    else if (k === "]") c.review.stepFile(1);
    else if (k === "[") c.review.stepFile(-1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
}
