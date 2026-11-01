import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  model,
  numberAttribute,
  output,
  signal,
  untracked,
} from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { type SyntaxToken, lang as synLang, tokenize } from "@getorrery/styles/syntax";

import { OrrIconComponent } from "../icon/icon.component";
import { OrrAddDelComponent } from "../status/status.components";
import { type DiffBlock, type DiffLine, changeRange, changeStarts, diffStat, foldBlocks, parseUnified, sameLines } from "./diff-model";

let diffSeq = 0;

/** A comment written on a diff line: `line` is the line number on `side`. */
export interface DiffComment {
  path: string;
  line: number;
  side: "old" | "new";
  text: string;
  /** Index of the line in the diff's lines. */
  index: number;
  /** The line's own text, for quoting. */
  quote: string;
  /** A range's last line (Monaco's drag-select), when it spans more than `line`. */
  to?: number;
  /** Every line of the range, when it spans more than one. */
  lines?: string[];
}

/** The number a line is known by: its new-side number, or the old one for a removed line. */
export function lineNo(l: DiffLine): number | null {
  return l.t === "del" ? (l.a ?? null) : (l.b ?? l.a ?? null);
}

/** Moves `current` (a change's first line index, -1 for none) to the next / previous change, wrapping. */
export function stepChange(starts: readonly number[], current: number, dir: 1 | -1): number {
  if (!starts.length) return -1;
  const t = dir > 0 ? starts.find((s) => s > current) : [...starts].reverse().find((s) => s < current);
  return t ?? (dir > 0 ? starts[0]! : starts[starts.length - 1]!);
}

/**
 * `<orr-diff [lines]="lines" file="src/a.ts" />` or `[text]="unifiedDiff"`: a unified diff (`.o-diff`).
 * Two plain gutters (old, new numbers), the sign, and the text syntax-highlighted (`@getorrery/styles/syntax`,
 * by `lang` or the file name) over the add / del grounds. Long unchanged runs fold (`context`), unless
 * `whole` shows the whole file. Keys inside: n / j next change, p / k previous, Enter opens a fold.
 * With `commentable`, a click on a line number opens a comment box under it; Add emits `comment`.
 */
@Component({
  selector: "orr-diff",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrAddDelComponent, KjButtonComponent],
  host: {
    class: "o-diff",
    "[class.o-diff--syn]": "!!language()",
    "[class.o-diff--nonum]": "nonum()",
    tabindex: "0",
    role: "region",
    "[attr.aria-label]": "'Diff ' + path()",
    "(keydown)": "onKey($event)",
  },
  template: `
    @if (fileHead() && path()) {
      <div class="o-diff__file">
        <orr-icon name="file" size="sm" />
        <span style="flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis">{{ path() }}</span>
        <orr-addel [add]="stat().add" [del]="stat().del" />
      </div>
    }
    @for (b of blocks(); track blockKey(b)) {
      @if ('fold' in b) {
        <button type="button" class="o-diff__fold" [attr.data-fold]="b.fold" (click)="openFold(b.fold)">
          <orr-icon name="chevron-down" size="xs" /> {{ b.n }} unchanged lines
        </button>
      } @else if (b.line.t === 'hunk') {
        <div class="o-diff__line o-diff__line--hunk" [attr.data-i]="b.i">
          @if (!nonum()) {<span class="o-diff__num"></span><span class="o-diff__num"></span>}<span class="o-diff__sign"></span>
          <span class="o-diff__text">{{ b.line.text }}</span>
        </div>
      } @else {
        <div class="o-diff__line o-diff__line--{{ b.line.t }}" [attr.data-i]="b.i" [attr.data-current]="inCurrent(b.i) ? '1' : null" (click)="lineSelect.emit({ index: b.i, line: b.line })">
          @for (side of nonum() ? [] : sides; track side) {
            @if (commentable() && gutterSide(b.line) === side) {
              <button type="button" class="o-diff__num" style="background:none;border:0;padding:0 var(--sp-3);font:inherit;color:inherit;cursor:pointer"
                [attr.aria-label]="'Comment on ' + path() + ' line ' + lineNo(b.line)" [attr.title]="'Comment on line ' + lineNo(b.line)"
                (click)="$event.stopPropagation(); openComment(b.i)">{{ num(b.line, side) }}</button>
            } @else {
              <span class="o-diff__num">{{ num(b.line, side) }}</span>
            }
          }
          <span class="o-diff__sign">{{ sign[b.line.t] }}</span>
          <span class="o-diff__text">@if (toks()[b.i]; as ts) {@for (t of ts; track $index) {@if (t.kind) {<span class="tk-{{ t.kind }}">{{ t.text }}</span>} @else {<ng-container>{{ t.text }}</ng-container>}}} @else {<ng-container>{{ b.line.text }}</ng-container>}@if (noted(b.line)) {<span class="o-badge o-badge--attn" style="margin-left:var(--sp-4)">in review</span>}</span>
        </div>
        @if (commentAt() === b.i) {
          <div class="o-diff__comment" (keydown)="$event.stopPropagation()">
            <label class="o-label" [attr.for]="cid">{{ commentLabel() }} {{ path() }}:L{{ lineNo(b.line) }}</label>
            <textarea class="o-textarea" rows="2" [id]="cid" [value]="draft()" (input)="draft.set($any($event.target).value)"
              (keydown.escape)="closeComment()" [attr.placeholder]="placeholder()"></textarea>
            <div style="display:flex;gap:var(--sp-4);justify-content:flex-end">
              <kj-button kjVariant="outline" kjSize="sm" (click)="closeComment()">Cancel</kj-button>
              <kj-button kjVariant="default" kjSize="sm" [kjDisabled]="!draft().trim()" (click)="addComment(b.i)">{{ addLabel() }}</kj-button>
            </div>
          </div>
        }
      }
    } @empty {
      <div class="o-diff__fold" style="cursor:default">{{ emptyText() }}</div>
    }
  `,
})
export class OrrDiffComponent {
  /** The lines; or give `text` (unified diff). */
  readonly lines = input<readonly DiffLine[] | null>(null);
  readonly text = input("");
  /** The file's path (header, comments, language). Falls back to the `+++` path of `text`. */
  readonly file = input("");
  /** A language id or extension; falls back to the file name. */
  readonly lang = input("");
  /** Show every line: no folding. */
  readonly whole = input(false, { transform: booleanAttribute });
  readonly context = input(3, { transform: numberAttribute });
  /** The file header row (`.o-diff__file`). */
  readonly fileHead = input(true, { transform: booleanAttribute });
  /** No line-number gutters: sign and text only (a config fragment, e.g. Cloud's pending `config.toml` change). */
  readonly nonum = input(false, { transform: booleanAttribute });
  /** The current change: its first line's index, -1 for none. n / p move it. */
  readonly current = model(-1);
  readonly commentable = input(false, { transform: booleanAttribute });
  /** Handle n / j / p / k itself. Off when a parent walks changes across files (the review dialog). */
  readonly keys = input(true, { transform: booleanAttribute });
  /** Line numbers (new side; old for removed lines) that already carry a comment. */
  readonly notes = input<readonly number[]>([]);
  readonly commentLabel = input("Comment on");
  readonly addLabel = input("Add to review");
  readonly placeholder = input("What should the agent change here?");
  readonly emptyText = input("No changes");
  readonly comment = output<DiffComment>();
  readonly lineSelect = output<{ index: number; line: DiffLine }>();

  protected readonly sign: Record<string, string> = { add: "+", del: "−", ctx: " ", hunk: "" };
  protected readonly sides = ["old", "new"] as const;
  protected readonly lineNo = lineNo;
  protected readonly cid = `orr-diff-c-${(diffSeq += 1)}`;
  private readonly open = signal<ReadonlySet<number>>(new Set());
  readonly commentAt = signal<number | null>(null);
  readonly draft = signal("");
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  private readonly parsed = computed(() => (this.lines() === null ? parseUnified(this.text()) : null));
  /** Held while a new array carries the same lines: no re-fold, no re-highlight. */
  readonly all = computed<readonly DiffLine[]>(() => this.lines() ?? this.parsed()?.lines ?? [], { equal: sameLines });
  readonly path = computed(() => this.file() || this.parsed()?.file || "");
  readonly language = computed(() => synLang(this.lang() || this.path()));
  readonly stat = computed(() => diffStat(this.all()));
  readonly starts = computed(() => changeStarts(this.all()));
  readonly blocks = computed<DiffBlock[]>(() => foldBlocks(this.all(), this.context(), this.open(), this.whole()));
  readonly toks = computed<(SyntaxToken[] | null)[]>(() => {
    const l = this.language();
    return this.all().map((x) => (l && x.t !== "hunk" ? (tokenize(x.text, l)[0] ?? []) : null));
  });
  private readonly range = computed(() => (this.current() >= 0 && this.current() < this.all().length ? changeRange(this.all(), this.current()) : null));

  constructor() {
    // The current change folds open and scrolls into view.
    effect(() => {
      const c = this.current();
      if (c < 0) return;
      queueMicrotask(() => this.host.querySelector('[data-current="1"]')?.scrollIntoView?.({ block: "center" }));
    });
    // A file opens on its first change, as an IDE's diff does.
    effect(() => {
      const first = this.starts()[0];
      if (first === undefined || untracked(this.current) >= 0) return;
      queueMicrotask(() => this.host.querySelector(`[data-i="${first}"]`)?.scrollIntoView?.({ block: "center" }));
    });
  }

  protected blockKey(b: DiffBlock): string {
    return "fold" in b ? "f" + b.fold : "l" + b.i;
  }

  protected num(l: DiffLine, side: "old" | "new"): number | "" {
    if (side === "old") return l.t !== "add" ? (l.a ?? "") : "";
    return l.t !== "del" ? (l.b ?? "") : "";
  }

  protected gutterSide(l: DiffLine): "old" | "new" {
    return l.t === "del" ? "old" : "new";
  }

  protected inCurrent(i: number): boolean {
    const r = this.range();
    return !!r && i >= r[0] && i <= r[1];
  }

  protected noted(l: DiffLine): boolean {
    const n = lineNo(l);
    return n !== null && this.notes().includes(n);
  }

  openFold(start: number): void {
    this.open.set(new Set([...this.open(), start]));
  }

  /** Moves to the next (1) or previous (-1) change, wrapping; returns the new current index. */
  step(dir: 1 | -1): number {
    const t = stepChange(this.starts(), this.current(), dir);
    if (t < 0) return t;
    this.current.set(t);
    return t;
  }

  openComment(i: number): void {
    this.commentAt.set(i);
    this.draft.set("");
    queueMicrotask(() => (this.host.querySelector(".o-diff__comment textarea") as HTMLTextAreaElement | null)?.focus());
  }

  closeComment(): void {
    this.commentAt.set(null);
    this.draft.set("");
    this.host.focus({ preventScroll: true });
  }

  addComment(i: number): void {
    const l = this.all()[i];
    const text = this.draft().trim();
    if (!l || !text) return;
    this.comment.emit({ path: this.path(), line: lineNo(l) ?? 0, side: this.gutterSide(l), text, index: i, quote: l.text });
    this.closeComment();
  }

  onKey(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
    if (tag === "textarea" || tag === "input") return;
    if (e.key === "Enter") {
      const f = (e.target as HTMLElement | null)?.closest?.("[data-fold]") as HTMLElement | null;
      if (f) {
        e.preventDefault();
        this.openFold(Number(f.dataset["fold"]));
      }
      return;
    }
    const dir = e.key === "n" || e.key === "j" ? 1 : e.key === "p" || e.key === "k" ? -1 : 0;
    if (!dir || !this.keys()) return;
    e.preventDefault();
    e.stopPropagation();
    this.step(dir);
  }
}
