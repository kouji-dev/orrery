import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  booleanAttribute,
  computed,
  inject,
  input,
  model,
  output,
  signal,
  viewChild,
} from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { KjDialogService } from "@kouji-ui/core";

import { diffStat } from "../diff/diff-model";
import { type DiffComment, OrrDiffComponent } from "../diff/diff.component";
import { OrrIconComponent } from "../icon/icon.component";
import { OrrKbdComponent } from "../status/kbd.component";
import { OrrAddDelComponent } from "../status/status.components";
import { OrrChangesExpandComponent, isTyping } from "./changes-expand.component";
import { ChangesReview, type ReviewFile } from "./changes-review";
import { type FileListMode, fileOrder } from "./file-tree";
import { OrrFileTreeComponent } from "./file-tree.component";

/**
 * The widths of the changes view beside a chat (plan 08 §6): `collapsed` (hidden; the app shows a
 * counter), `column` (the changed-file tree), `expanded` (the tree and the selected file's diff).
 */
export type ChangesState = "collapsed" | "column" | "expanded";

/** collapsed → column → expanded → collapsed (Agent mode's C / ⌥C). */
export function nextChangesState(s: ChangesState): ChangesState {
  return s === "collapsed" ? "column" : s === "column" ? "expanded" : "collapsed";
}

/**
 * `<orr-changes-panel [files]="files" [(state)]="state" [(selected)]="path" (comment)="…" />`: the
 * changes column both ADE modes and Cloud reuse (App-00). `column` lists the changed files;
 * `expanded` adds the selected file's diff beside them; Expand opens the review dialog (tree left,
 * whole file right). Keys, scoped to the panel: E expand; in `expanded`, N / J and P / K walk the
 * changes of the file and ] / [ the files; in the dialog N / P walk across files.
 */
@Component({
  selector: "orr-changes-panel",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrFileTreeComponent, OrrDiffComponent, OrrIconComponent, OrrKbdComponent, OrrAddDelComponent, KjButtonComponent],
  host: {
    class: "orr-changes-panel",
    tabindex: "-1",
    role: "region",
    "[attr.aria-label]": "heading()",
    "[attr.data-state]": "state()",
    "[hidden]": "state() === 'collapsed'",
    "(keydown)": "onKey($event)",
  },
  styles: [
    `
      :host { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100%; background: var(--panel); border-left: 1px solid var(--hair); }
      :host([hidden]) { display: none; }
      .orr-cp__head { display: flex; align-items: center; gap: var(--sp-3); height: var(--row-h); padding: 0 var(--sp-3) 0 var(--sp-5); border-bottom: 1px solid var(--hair); flex: none; }
      .orr-cp__title { font-size: var(--fs-badge); text-transform: uppercase; letter-spacing: 0.12em; color: var(--ink-3); white-space: nowrap; }
      .orr-cp__spacer { flex: 1; min-width: 0; }
      .orr-cp__body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
      :host([data-state="expanded"]) .orr-cp__body { grid-template-columns: minmax(200px, 290px) minmax(0, 1fr); }
      .orr-cp__body > orr-filetree { min-height: 0; }
      :host([data-state="expanded"]) .orr-cp__body > orr-filetree { border-right: 1px solid var(--hair); }
      .orr-cp__diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .orr-cp__diff-head { display: flex; align-items: center; gap: var(--sp-3); height: var(--row-h); padding: 0 var(--sp-3) 0 var(--sp-5); border-bottom: 1px solid var(--hair); font: var(--fs-meta) / 1.4 var(--font-mono); color: var(--ink); flex: none; }
      .orr-cp__path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .orr-cp__diff > orr-diff { flex: 1; min-height: 0; }
    `,
  ],
  template: `
    <div class="orr-cp__head">
      <span class="orr-cp__title">{{ heading() }}</span>
      <ng-content select="[orrPanelHead]" />
      <span class="orr-cp__spacer"></span>
      <kj-button kjVariant="ghost" kjSize="icon" [kjPressed]="state() === 'expanded'" [kjAriaLabel]="wideLabel()" [attr.title]="wideLabel()" (click)="toggleWide()">
        <orr-icon name="columns" size="sm" />
      </kj-button>
      <kj-button kjVariant="ghost" kjSize="icon" kjAriaLabel="Expand · E" title="Expand · E" [kjDisabled]="!files().length" (click)="openExpand()">
        <orr-icon name="maximize" size="sm" />
      </kj-button>
      <kj-button kjVariant="ghost" kjSize="icon" kjAriaLabel="Collapse changes" title="Collapse changes" (click)="collapse()">
        <orr-icon name="x" size="sm" />
      </kj-button>
    </div>
    <div class="orr-cp__body">
      <orr-filetree [files]="files()" [heading]="treeHeading()" [selected]="state() === 'expanded' ? current()?.path ?? null : null"
        [mode]="mode()" (modeChange)="mode.set($event)" (fileOpen)="pick($event)" />
      @if (state() === 'expanded') {
        @if (current(); as f) {
          <div class="orr-cp__diff">
            <div class="orr-cp__diff-head">
              <span class="orr-cp__path" [attr.title]="f.path">{{ f.path }}</span>
              <orr-addel [add]="stat().add" [del]="stat().del" />
              <kj-button kjVariant="ghost" kjSize="sm" (click)="openExpand()">Expand<orr-kbd keys="E" [inline]="true" /></kj-button>
              @if (openable()) {
                <kj-button kjVariant="ghost" kjSize="sm" (click)="openFile.emit(f.path)">Open file</kj-button>
              }
            </div>
            <orr-diff [lines]="f.lines" [file]="f.path" [fileHead]="false" [(current)]="currentChange" [commentable]="commentable()"
              [notes]="notesFor(f.path)" [emptyText]="emptyText()" (comment)="comment.emit($event)" />
          </div>
        }
      }
    </div>
  `,
})
export class OrrChangesPanelComponent {
  readonly files = input<readonly ReviewFile[]>([]);
  readonly state = model<ChangesState>("column");
  /** The file shown in `expanded` (and where the dialog opens). */
  readonly selected = model<string | null>(null);
  readonly mode = model<FileListMode>("tree");
  readonly heading = input("Changes");
  readonly treeHeading = input("Changed");
  /** The dialog's title, e.g. `Review · stripe-retry`. */
  readonly reviewTitle = input("Review changes");
  readonly commentable = input(false, { transform: booleanAttribute });
  /** The host can open a file (an editor, a browser): the diff bar offers Open file (`openFile`). */
  readonly openable = input(true, { transform: booleanAttribute });
  /** What the diff says for a file with no lines (e.g. changed by a command, so no diff reached the client). */
  readonly emptyText = input("No changes");
  /** Commented line numbers per path (shown as "in review"). */
  readonly notes = input<Readonly<Record<string, readonly number[]>>>({});
  readonly comment = output<DiffComment>();
  readonly openFile = output<string>();

  /** The Expand dialog is open. */
  readonly expandOpen = signal(false);
  readonly currentChange = signal(-1);
  private readonly diff = viewChild(OrrDiffComponent);
  private readonly dialog = inject(KjDialogService);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly destroyed = inject(DestroyRef);

  /** File paths in list order. */
  readonly order = computed(() => fileOrder(this.files(), this.mode()));
  /** The shown file: the selection, else the first in list order. */
  readonly current = computed<ReviewFile | null>(() => {
    const fs = this.files();
    const s = this.selected();
    return fs.find((f) => f.path === s) ?? fs.find((f) => f.path === this.order()[0]) ?? null;
  });
  readonly stat = computed(() => diffStat(this.current()?.lines ?? []));
  readonly wideLabel = computed(() => (this.state() === "expanded" ? "Narrow to the file list" : "Show the diff beside the files"));

  protected notesFor(path: string): readonly number[] {
    return this.notes()[path] ?? [];
  }

  toggleWide(): void {
    this.state.set(this.state() === "expanded" ? "column" : "expanded");
  }

  collapse(): void {
    this.state.set("collapsed");
  }

  /** collapsed → column → expanded → collapsed. */
  cycle(): void {
    this.state.set(nextChangesState(this.state()));
  }

  /** A file picked in the list: show its diff beside the list. */
  pick(path: string): void {
    this.selectFile(path);
    if (this.state() !== "expanded") this.state.set("expanded");
  }

  selectFile(path: string): void {
    this.selected.set(path);
    this.currentChange.set(-1);
  }

  /** Next / previous file in list order, wrapping. */
  stepFile(dir: 1 | -1): void {
    const o = this.order();
    if (!o.length) return;
    const i = o.indexOf(this.current()?.path ?? "");
    this.selectFile(o[(i + dir + o.length) % o.length]!);
  }

  /** Opens the review dialog on the shown file; closing it keeps the file it ended on. */
  openExpand(): void {
    const fs = this.files();
    if (!fs.length || this.expandOpen()) return;
    const review = new ChangesReview(fs, this.mode(), this.current()?.path ?? null);
    const ref = this.dialog.open(OrrChangesExpandComponent, { closeOnEsc: true });
    ref.instance.bind({
      review,
      title: this.reviewTitle(),
      commentable: this.commentable(),
      notes: this.notes(),
      onComment: (c) => this.comment.emit(c),
    });
    this.expandOpen.set(true);
    const sub = ref.afterClosed$.subscribe(() => {
      this.expandOpen.set(false);
      const at = review.current();
      if (at) this.selectFile(at.path);
      this.mode.set(review.mode());
      this.host.focus?.({ preventScroll: true });
    });
    this.destroyed.onDestroy(() => sub.unsubscribe());
  }

  onKey(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey || isTyping(e)) return;
    const k = e.key.toLowerCase();
    const expanded = this.state() === "expanded";
    if (k === "e") this.openExpand();
    else if (expanded && k === "]") this.stepFile(1);
    else if (expanded && k === "[") this.stepFile(-1);
    else if (expanded && (k === "n" || k === "j")) this.diff()?.step(1);
    else if (expanded && (k === "p" || k === "k")) this.diff()?.step(-1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
}
