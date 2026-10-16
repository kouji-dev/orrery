import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  Injector,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  model,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { KjDialogService } from "@kouji-ui/core";

import { diffStat } from "../diff/diff-model";
import { type DiffComment, OrrDiffComponent } from "../diff/diff.component";
import { OrrMonacoDiffComponent } from "../code/monaco-diff.component";
import { OrrIconComponent } from "../icon/icon.component";
import { OrrChangesExpandComponent, isTyping } from "./changes-expand.component";
import { ChangesReview, type ReviewFile, sameReviewFiles } from "./changes-review";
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
  imports: [OrrFileTreeComponent, OrrDiffComponent, OrrIconComponent, OrrMonacoDiffComponent],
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
      :host { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100%; background: var(--panel); border-left: 1px solid var(--hair); outline: none; }
      :host([hidden]) { display: none; }
      .orr-cp__head { display: flex; align-items: center; gap: var(--sp-3); padding: var(--sp-3) var(--sp-4) var(--sp-3) var(--sp-6); flex: none; min-width: 0; }
      .orr-cp__title { margin-right: var(--sp-1); font-size: var(--fs-micro); text-transform: uppercase; letter-spacing: 0.12em; color: var(--ink-4); white-space: nowrap; }
      .orr-cp__spacer { flex: 1; min-width: 0; }
      .orr-cp__ico { display: grid; place-items: center; flex: none; width: 19px; height: 19px; padding: 3px; border: 0; border-radius: 4px; background: transparent; color: var(--ink-3); cursor: pointer; }
      .orr-cp__ico:hover:not(:disabled) { background: var(--panel-3); color: var(--ink); }
      .orr-cp__ico[aria-pressed="true"] { color: var(--ui-ink); }
      .orr-cp__ico:disabled { opacity: 0.4; cursor: default; }
      .orr-cp__ico:focus-visible { outline: none; box-shadow: var(--ui-ring); }
      .orr-cp__body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); border-top: 1px solid var(--hair); }
      :host([data-state="expanded"]) .orr-cp__body { grid-template-columns: minmax(200px, 290px) minmax(0, 1fr); }
      .orr-cp__body > orr-filetree { min-height: 0; }
      .orr-cp__diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; border-left: 1px solid var(--hair); background: var(--bg); }
      .orr-cp__diff-head { display: flex; align-items: center; gap: var(--sp-4); height: var(--row-h); padding: 0 var(--sp-4) 0 var(--sp-5); border-bottom: 1px solid var(--hair); background: var(--panel); font-size: var(--fs-badge); color: var(--ink-3); flex: none; }
      .orr-cp__path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink-2); }
      .orr-cp__diff > orr-diff, .orr-cp__diff > orr-monaco-diff { flex: 1; min-height: 0; }
    `,
  ],
  template: `
    <div class="orr-cp__head">
      <span class="orr-cp__title">{{ heading() }}</span>
      <ng-content select="[orrPanelHead]" />
      <span class="orr-cp__spacer"></span>
      <button type="button" class="orr-cp__ico" data-testid="cp-wide" [attr.aria-pressed]="state() === 'expanded'" [attr.aria-label]="wideLabel()" [attr.title]="wideLabel()" (click)="toggleWide()">
        <orr-icon name="panel-right" [size]="13" />
      </button>
      <button type="button" class="orr-cp__ico" data-testid="cp-expand" aria-label="Expand · E" title="Expand · E" [disabled]="!list().length" (click)="openExpand()">
        <orr-icon name="maximize" [size]="13" />
      </button>
      <button type="button" class="orr-cp__ico" data-testid="cp-collapse" aria-label="Collapse changes" title="Collapse changes" (click)="collapse()">
        <orr-icon name="x" [size]="13" />
      </button>
    </div>
    <div class="orr-cp__body">
      <orr-filetree [files]="list()" [heading]="treeHeading()" [selected]="state() === 'expanded' ? current()?.path ?? null : null"
        [mode]="mode()" (modeChange)="mode.set($event)" (fileOpen)="pick($event)" />
      @if (state() === 'expanded') {
        @if (current(); as f) {
          <div class="orr-cp__diff">
            <div class="orr-cp__diff-head" data-testid="cp-file-bar">
              <span class="orr-cp__path" [attr.title]="f.path">{{ f.path }}</span>
              <button type="button" class="o-btn o-btn--outline o-btn--sm" (click)="openExpand()" title="Expand · E">Expand</button>
              @if (openable()) {
                <button type="button" class="o-btn o-btn--outline o-btn--sm" (click)="openFile.emit(f.path)" title="Open file · O">Open file</button>
              }
            </div>
            @if (f.before !== undefined && f.after !== undefined) {
              <!-- both sides known: IDE mode's diff (Monaco), unchanged regions folded, opened on the first change -->
              <orr-monaco-diff [before]="f.before" [after]="f.after" [path]="f.path" [commentable]="commentable()" [notes]="notesFor(f.path)" (comment)="comment.emit($event)" />
            } @else if (f.reading) {
              <orr-monaco-diff [path]="f.path" loading />
            } @else {
              <orr-diff [lines]="f.lines" [file]="f.path" [fileHead]="false" [(current)]="currentChange" [commentable]="commentable()"
                [commentLabel]="commentLabel()" [notes]="notesFor(f.path)" [emptyText]="emptyFor(f.path)" (comment)="comment.emit($event)" />
            }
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
  /** Per-file empty text (e.g. "Reading the diff…" while a host still loads it); falls back to `emptyText`. */
  readonly emptyTextFor = input<((path: string) => string | null) | null>(null);
  /** The comment box label before `path:Lnn`, e.g. `Comment for stripe-retry on`. */
  readonly commentLabel = input("Comment on");
  /** The key that cycles the panel in the host (e.g. `⌥C`), appended to the wide toggle's title. */
  readonly cycleKey = input("");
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
  private readonly injector = inject(Injector);

  /** `files`, held while a new array carries the same files and lines: a host's poll or stream frame re-renders nothing. */
  readonly list = computed(() => this.files(), { equal: sameReviewFiles });
  /** File paths in list order. */
  readonly order = computed(() => fileOrder(this.list(), this.mode()));
  /** The shown file: the selection, else the first in list order. */
  readonly current = computed<ReviewFile | null>(
    () => {
      const fs = this.list();
      const s = this.selected();
      return fs.find((f) => f.path === s) ?? fs.find((f) => f.path === this.order()[0]) ?? null;
    },
    { equal: (a, b) => a === b || (!!a && !!b && sameReviewFiles([a], [b])) },
  );
  readonly stat = computed(() => diffStat(this.current()?.lines ?? []));
  readonly wideLabel = computed(() => (this.state() === "expanded" ? "Narrow to the file list" : "Show the diff beside the files") + (this.cycleKey() ? " · " + this.cycleKey() : ""));
  /** The review the Expand dialog walks while it is open: it follows `files` (diffs a host reads late land in it). */
  private readonly review = signal<ChangesReview | null>(null);
  /** The files the Expand dialog shows, from the current one on (null while it is closed): a host reading diffs lazily reads these. */
  readonly reviewing = computed<string[] | null>(() => {
    const r = this.review();
    if (!r) return null;
    const o = r.ordered().map((f) => f.path);
    const i = Math.max(0, o.indexOf(r.current()?.path ?? ""));
    return [...o.slice(i), ...o.slice(0, i)];
  });

  constructor() {
    effect(() => {
      const fs = this.list();
      untracked(() => this.review()?.files.set(fs));
    });
  }

  protected emptyFor(path: string): string {
    return this.emptyTextFor()?.(path) ?? this.emptyText();
  }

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
    const fs = this.list();
    if (!fs.length || this.expandOpen()) return;
    const review = new ChangesReview(fs, this.mode(), this.current()?.path ?? null);
    this.review.set(review);
    const ref = this.dialog.open(OrrChangesExpandComponent, { closeOnEsc: true });
    ref.instance.bind({
      review,
      title: this.reviewTitle(),
      commentable: this.commentable(),
      commentLabel: this.commentLabel(),
      notes: this.notes,
      emptyText: (p) => this.emptyFor(p),
      onComment: (c) => this.comment.emit(c),
    });
    this.expandOpen.set(true);
    // `state`, not `afterClosed$`: kouji only fires that on `ref.close()`, so Esc and the scrim left the panel thinking it was still open.
    const watch = effect(
      () => {
        if (ref.state() !== "closed") return;
        watch.destroy();
        untracked(() => {
          this.expandOpen.set(false);
          this.review.set(null);
          const at = review.current();
          if (at) this.selectFile(at.path);
          this.mode.set(review.mode());
          this.host.focus?.({ preventScroll: true });
        });
      },
      { injector: this.injector },
    );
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
