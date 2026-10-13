import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { KjDialogRef } from "@kouji-ui/core";

import { OrrDialogFootDirective, OrrDialogActionsDirective, OrrDialogShellComponent } from "../containers/dialog-shell.component";
import { type DiffComment, OrrDiffComponent } from "../diff/diff.component";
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
  /** Commented line numbers per path. */
  notes: Readonly<Record<string, readonly number[]>>;
  onComment: (c: DiffComment) => void;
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
    OrrFileTreeComponent,
    OrrDiffComponent,
    OrrIconComponent,
    OrrKbdComponent,
    KjButtonComponent,
  ],
  host: { "(keydown)": "onKey($event)" },
  styles: [
    `
      .orr-expand { display: grid; grid-template-columns: minmax(220px, 300px) minmax(0, 1fr); gap: 0; height: min(70vh, 720px); margin: 0 -18px; border-top: 1px solid var(--hair); border-bottom: 1px solid var(--hair); }
      .orr-expand > orr-filetree { border-right: 1px solid var(--hair); min-height: 0; }
      .orr-expand > orr-diff { min-height: 0; height: 100%; }
    `,
  ],
  template: `
    @if (ctx(); as c) {
      <orr-dialog-shell size="xl" [heading]="c.title" [sub]="sub()">
        <kj-button orrDialogActions kjVariant="outline" kjSize="sm" title="Previous file · [" (click)="c.review.stepFile(-1)">
          <orr-icon name="chevron-up" size="sm" />File<orr-kbd keys="[" [inline]="true" />
        </kj-button>
        <kj-button orrDialogActions kjVariant="outline" kjSize="sm" title="Next file · ]" (click)="c.review.stepFile(1)">
          <orr-icon name="chevron-down" size="sm" />File<orr-kbd keys="]" [inline]="true" />
        </kj-button>
        <kj-button orrDialogActions kjVariant="outline" kjSize="sm" title="Previous change · P" (click)="c.review.stepChange(-1)">
          <orr-icon name="arrow-up" size="sm" />Change<orr-kbd keys="P" [inline]="true" />
        </kj-button>
        <kj-button orrDialogActions kjVariant="outline" kjSize="sm" title="Next change · N" (click)="c.review.stepChange(1)">
          <orr-icon name="arrow-down" size="sm" />Change<orr-kbd keys="N" [inline]="true" />
        </kj-button>
        <div class="orr-expand">
          <orr-filetree [files]="c.review.files()" [selected]="file()?.path ?? null" (fileOpen)="c.review.select($event)"
            [mode]="c.review.mode()" (modeChange)="c.review.mode.set($event)" />
          @if (file(); as f) {
            <orr-diff [lines]="f.lines" [file]="f.path" whole [keys]="false" [current]="c.review.currentLine()"
              [commentable]="c.commentable" [notes]="notesFor(c, f.path)" (comment)="c.onComment($event)" />
          }
        </div>
        <span orrDialogFoot class="o-hint">
          <orr-kbd keys="N" /> <orr-kbd keys="P" /> next / previous change, across files ·
          <orr-kbd keys="]" /> <orr-kbd keys="[" /> next / previous file@if (c.commentable) { · click a line number to comment}
        </span>
        <span orrDialogFoot class="o-hint"><orr-kbd keys="Esc" /> back to where you were</span>
      </orr-dialog-shell>
    }
  `,
})
export class OrrChangesExpandComponent {
  readonly ctx = signal<ChangesExpandContext | null>(null);
  readonly file = computed(() => this.ctx()?.review.current() ?? null);
  readonly sub = computed(() => {
    const f = this.file();
    return f ? `${f.path} · ${this.ctx()!.review.position()}` : "";
  });
  readonly ref = inject(KjDialogRef, { optional: true });

  protected notesFor(c: ChangesExpandContext, path: string): readonly number[] {
    return c.notes[path] ?? [];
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
