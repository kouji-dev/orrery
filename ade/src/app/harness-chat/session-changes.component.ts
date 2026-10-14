import { type ChangedFile, type DiffLine, OrrFileTreeComponent, OrrIconComponent, diffLines, sameChangedFiles, sameLines } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, effect, inject, input, model, output, signal, untracked } from "@angular/core";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";
import { type ChangeRow, type ChangesNote, type ChatState, type DiffRow, OrreryTranscriptItemComponent, TOKENS_CSS, type TranscriptItem } from "@orrery/chat";
import { UiStore } from "../ui/ui.store";
import { sameJson } from "../utils";


/** Every edit of one file the conversation holds, oldest first: its `orr-diff` lines. */
export interface FileEdits {
  add: number;
  del: number;
  lines: DiffLine[];
}

/** The lines of `path` across the transcript's `edits` items. Null when the conversation holds no diff of it. */
export function fileEdits(items: readonly TranscriptItem[], path: string): FileEdits | null {
  const lines: DiffLine[] = [];
  let add = 0;
  let del = 0;
  for (const it of items) {
    if (it.kind !== "edits") continue;
    const f = it.files.find((x) => x.name === path);
    if (!f) continue;
    add += f.add;
    del += f.del;
    lines.push(...f.lines);
  }
  return lines.length > 0 ? { add, del, lines } : null;
}

/**
 * The same edit card: its key, fold and lines. The chat's stream rebuilds the card on every frame;
 * an equal one must not re-draw (and re-highlight) the diff.
 */
export function sameEditsItem(a: TranscriptItem | null, b: TranscriptItem | null): boolean {
  if (a === b) return true;
  if (!a || !b || a.kind !== "edits" || b.kind !== "edits") return false;
  const fa = a.files[0];
  const fb = b.files[0];
  return a.key === b.key && a.open === b.open && !!fa && !!fb && sameLines(fa.lines, fb.lines);
}

/** @orrery/ui diff lines → the rows the chat's edit card draws (one `@@` row per hunk). */
export function chatRows(lines: readonly DiffLine[]): DiffRow[] {
  return lines.map((l): DiffRow =>
    l.t === "hunk"
      ? { n: "", sign: "@", kind: "hunk", text: l.text }
      : l.t === "add"
        ? { n: String(l.b ?? ""), sign: "+", kind: "add", text: l.text }
        : l.t === "del"
          ? { n: String(l.a ?? ""), sign: "-", kind: "remove", text: l.text }
          : { n: String(l.b ?? ""), sign: " ", kind: "context", text: l.text },
  );
}

/**
 * The changes review of a harness session, inside agent mode (the deck's
 * detail pane, or the chat tab): the files the session changed, from its
 * live stream, and the selected file's diff drawn by the chat's own edit card
 * (`orrery-transcript-item`, unfolded). It stands in place of the
 * conversation, which stays attached underneath; "Back to chat" or Esc
 * returns. No Full IDE view is involved (readiness entry 123).
 *
 * An external agent (a PTY agent on the deck) has no conversation state: it
 * passes its worktree's changed files as `rows` and its worktree diff as
 * `readDiff` instead (readiness entry 126). Extra actions for the bar (the
 * deck's secondary "Open in Full IDE") are projected with `[scActions]`.
 */
@Component({
  selector: "app-session-changes",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrFileTreeComponent, KjButtonComponent, KjSkeletonComponent, OrreryTranscriptItemComponent],
  host: { class: "sc", role: "region", "aria-label": "Changes", "(keydown)": "onKey($event)" },
  template: `
    <header class="sc-bar">
      <kj-button kjVariant="outline" kjSize="sm" data-testid="sc-back" (click)="back.emit()" title="Back to the conversation (Esc)">
        <orr-icon name="chat" size="sm" /> Back to chat
      </kj-button>
      <orr-icon name="diff" size="sm" />
      <b>Changes</b>
      <span class="chip chip-sm" data-testid="sc-count">{{ total().files }}</span>
      @if (total().files > 0) {
        <span class="add tnum">+{{ total().add }}</span><span class="del tnum">−{{ total().del }}</span>
      }
      @if (note(); as n) { <span class="sc-note" [attr.data-tone]="n.tone">{{ n.text }}</span> }
      <span class="sc-actions"><ng-content select="[scActions]" /></span>
    </header>
    @if (changes().length === 0) {
      <p class="sc-empty" data-testid="sc-empty">No changes yet. Files show here as the agent edits them.</p>
    } @else {
      <div class="sc-body">
        <orr-filetree
          class="sc-list"
          data-testid="sc-list"
          [files]="files()"
          [selected]="selected()"
          (selectedChange)="path.set($event)"
          [mode]="ui.diffTreeMode() ? 'tree' : 'flat'"
          (modeChange)="ui.diffTreeMode.set($event === 'tree')"
          heading="Changed"
          emptyText="No changes yet"
        />
        <div class="sc-diff" data-testid="sc-diff">
          @if (item(); as it) {
            <orrery-transcript-item [item]="it" (toggle)="folded.set(!folded())" />
          } @else if (reading()) {
            <div class="sc-empty" aria-live="polite" aria-busy="true" [attr.aria-label]="'Reading ' + selected()"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="6" /></div>
          } @else if (selected(); as p) {
            <p class="sc-empty" data-testid="sc-nodiff">
              @if (rows()) {
                No diff of <code>{{ p }}</code>: its working tree could not be read. The counts come from the agent's worktree.
              } @else {
              No diff of <code>{{ p }}</code>: the conversation holds none (its edit carried no diff, or a command changed it)@if (readDiff()) {, and its working tree could not be read.} @else {, and the session runs on another machine, whose working tree this ADE cannot read.} The counts come from the session's live changes.
              }
            </p>
          }
        </div>
      </div>
    }
  `,
  styles: [
    TOKENS_CSS,
    `
      :host { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg); outline: none; }
      .sc-bar { display: flex; align-items: center; gap: var(--sp-4); min-height: round(calc(34px * var(--density)), 1px); flex: none; padding: 0 var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); color: var(--ink-3); font-size: var(--fs-badge); }
      .sc-bar b { color: var(--ink); font-weight: var(--fw-medium); font-size: var(--fs-body); }
      .sc-actions { margin-left: auto; display: flex; align-items: center; gap: var(--sp-4); }
      .sc-actions:empty { display: none; }
      .sc-note ~ .sc-actions { margin-left: 0; }
      .sc-note { margin-left: auto; font-family: var(--font-mono); font-size: var(--fs-badge); color: var(--ink-3); }
      .sc-note[data-tone="ok"] { color: var(--sem-add); }
      .sc-note[data-tone="live"] { color: var(--sem-live); }
      .add, .del { font-family: var(--font-mono); font-size: var(--fs-badge); font-variant-numeric: tabular-nums; }
      .add { color: var(--code-add-ink); }
      .del { color: var(--code-del-ink); }
      .sc-body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(round(calc(180px * var(--density)), 1px), 30%) minmax(0, 1fr); }
      .sc-list { min-height: 0; overflow-y: auto; background: var(--panel); border-right: 1px solid var(--hair); }
      .sc-diff { overflow: auto; padding: var(--sp-6); min-width: 0; }
      .sc-empty { margin: 0; padding: var(--sp-7) var(--sp-6); color: var(--ink-3); font-size: var(--fs-meta); line-height: 1.5; }
      .sc-empty code { font-family: var(--font-mono); color: var(--ink-2); }
      @container (max-width: 560px) { .sc-body { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); } .sc-list { max-height: 35%; border-right: 0; border-bottom: 1px solid var(--hair); } }
    `,
  ],
})
export class SessionChangesComponent {
  /** A harness session's chat: its live changes and its conversation's edits. */
  readonly state = input<ChatState | null>(null);
  /** An external agent's changed files (its worktree's git status), in place of `state`. */
  readonly rows = input<ChangeRow[] | null>(null);
  /** Bumps when the files' content may have moved with unchanged counts (a worktree scan): the diff is read again. */
  readonly rev = input(0);
  /**
   * The working tree's own diff of a file, when the ADE can read the
   * session's workspace (a session on this machine). Null elsewhere: the
   * conversation's edits are all there is.
   */
  readonly readDiff = input<((path: string) => Promise<{ old: string; new: string }>) | null>(null);
  /** The file shown; the first change when unset or no longer changed. */
  readonly path = model<string | null>(null);
  readonly back = output<void>();

  protected readonly ui = inject(UiStore);
  protected readonly folded = signal(false);
  /** The list as `orr-filetree` rows: the VCS letter from the change's kind. */
  protected readonly files = computed<ChangedFile[]>(
    () => this.changes().map((c) => ({ path: c.path, status: c.kind === "added" ? "A" : c.kind === "deleted" ? "D" : "M", add: c.binary ? undefined : c.add, del: c.binary ? undefined : c.del })),
    { equal: sameChangedFiles },
  );
  /** Held while equal: the session's rail is rebuilt on every stream frame. */
  protected readonly changes = computed<ChangeRow[]>(() => this.rows() ?? this.state()?.rail().changes ?? [], { equal: sameJson });
  protected readonly total = computed(
    () => {
      const r = this.rows();
      if (!r) return this.state()?.rail().changesTotal ?? { files: 0, add: 0, del: 0 };
      return { files: r.length, add: r.reduce((n, c) => n + c.add, 0), del: r.reduce((n, c) => n + c.del, 0) };
    },
    { equal: sameJson },
  );
  protected readonly note = computed<ChangesNote | null>(() => (this.rows() ? null : (this.state()?.rail().changesNote ?? null)), { equal: sameJson });
  protected readonly selected = computed(() => {
    const p = this.path();
    const rows = this.changes();
    return rows.some((c) => c.path === p) ? p : (rows[0]?.path ?? null);
  });
  /** The worktree's diff of the selected file, once read (`key`: path and its live counts). */
  private readonly worktree = signal<{ key: string; path: string; lines: DiffLine[] } | null>(null);
  private readonly selectedKey = computed(() => {
    const p = this.selected();
    const c = this.changes().find((x) => x.path === p);
    return p && c ? `${p}|${c.add}|${c.del}|${c.kind}|${this.rev()}` : null;
  });
  /** Reading a file not shown yet; a re-read of the shown file (a scan, new counts) keeps the last diff up meanwhile. */
  protected readonly reading = computed(() => !!this.readDiff() && !!this.selectedKey() && this.worktree()?.path !== this.selected());
  /**
   * The selected file as the chat's edit card, unfolded: the worktree's diff
   * when the ADE can read it (it holds what commands changed too), else the
   * conversation's edits of it.
   */
  protected readonly item = computed<TranscriptItem | null>(
    () => {
      const p = this.selected();
      if (!p) return null;
      const w = this.worktree();
      const fromTree = w && w.path === p && w.lines.length > 0 ? w.lines : null;
      const st = this.state();
      const e = fromTree || !st ? null : fileEdits(st.items(), p);
      const lines = fromTree ?? e?.lines;
      if (!lines) return null;
      const add = lines.filter((l) => l.t === "add").length;
      const del = lines.filter((l) => l.t === "del").length;
      // the chat's edit card draws `files[].lines` with orr-diff (syntax-highlighted, on --well)
      return { kind: "edits", key: `changes:${p}`, title: p, add, del, files: [{ name: p, add, del, lines }], diff: chatRows(lines), open: !this.folded() };
    },
    { equal: sameEditsItem },
  );

  constructor() {
    effect(() => {
      const read = this.readDiff();
      const key = this.selectedKey();
      const p = this.selected();
      if (!read || !key || !p) return;
      untracked(() => {
        read(p).then(
          (d) => {
            if (this.selectedKey() === key) this.worktree.set({ key, path: p, lines: diffLines(d.old, d.new) });
          },
          () => {
            if (this.selectedKey() === key) this.worktree.set({ key, path: p, lines: [] });
          },
        );
      });
    });
  }

  /** Esc: back to the conversation; ↑/↓ (or k/j) walk the files. */
  protected onKey(e: KeyboardEvent): void {
    if (e.defaultPrevented || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      this.back.emit();
      return;
    }
    const step = e.key === "ArrowDown" || e.key === "j" ? 1 : e.key === "ArrowUp" || e.key === "k" ? -1 : 0;
    if (!step) return;
    const rows = this.changes();
    if (rows.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    const i = rows.findIndex((c) => c.path === this.selected());
    this.path.set(rows[Math.min(rows.length - 1, Math.max(0, i + step))]!.path);
  }
}
