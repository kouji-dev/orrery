import { ChangeDetectionStrategy, Component, computed, effect, inject, input, model, output, signal, untracked } from "@angular/core";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";
import { type ChangeRow, type ChangesNote, type ChatState, type ChatTheme, type DiffRow, OrreryTranscriptItemComponent, TOKENS_CSS, type TranscriptItem } from "@orrery/chat";

import { IconComponent } from "../shared/icon.component";
import { UiStore } from "../ui/ui.store";

/** Every edit of one file the conversation holds, oldest first: its diff rows, as the chat draws them. */
export interface FileEdits {
  add: number;
  del: number;
  rows: DiffRow[];
}

/**
 * The diff rows of `path` across the transcript's `edits` items. Each item's
 * `diff` is its files back to back, every file opened by a path row (`@`,
 * `hunk`, the path itself, not an `@@` header). Null when the conversation
 * holds no diff of it (a file a command changed, or the session's own state).
 */
export function fileEdits(items: readonly TranscriptItem[], path: string): FileEdits | null {
  const rows: DiffRow[] = [];
  let add = 0;
  let del = 0;
  for (const it of items) {
    if (it.kind !== "edits") continue;
    const f = it.files.find((x) => x.name === path);
    if (!f) continue;
    add += f.add;
    del += f.del;
    let inside = false;
    for (const r of it.diff) {
      const opener = r.kind === "hunk" && !r.text.startsWith("@@");
      if (opener) {
        inside = r.text === path;
        continue;
      }
      if (inside) rows.push(r);
    }
  }
  return rows.length > 0 ? { add, del, rows } : null;
}

/**
 * Unified diff rows of `before` → `after` (line LCS), `context` lines around
 * each change, every hunk opened by its `@@` row — the rows the chat's edit
 * card draws. Empty when nothing differs. Past `limit` cells the LCS would be
 * slow: the whole file is then one replace.
 */
export function lineDiffRows(before: string, after: string, context = 3, limit = 4_000_000): DiffRow[] {
  const split = (t: string) => (t === "" ? [] : t.replace(/\r\n/g, "\n").replace(/\n$/, "").split("\n"));
  const a = split(before);
  const b = split(after);
  type Op = { k: "context" | "add" | "remove"; t: string; o: number; n: number };
  const ops: Op[] = [];
  if (a.length * b.length > limit) {
    a.forEach((t, i) => ops.push({ k: "remove", t, o: i + 1, n: 0 }));
    b.forEach((t, j) => ops.push({ k: "add", t, o: 0, n: j + 1 }));
  } else {
    const w = b.length + 1;
    const L = new Uint32Array((a.length + 1) * w);
    for (let i = a.length - 1; i >= 0; i -= 1)
      for (let j = b.length - 1; j >= 0; j -= 1) L[i * w + j] = a[i] === b[j] ? L[(i + 1) * w + j + 1]! + 1 : Math.max(L[(i + 1) * w + j]!, L[i * w + j + 1]!);
    let i = 0;
    let j = 0;
    while (i < a.length || j < b.length) {
      if (i < a.length && j < b.length && a[i] === b[j]) ops.push({ k: "context", t: a[i]!, o: ++i, n: ++j });
      // removals before additions, as git draws a replaced line
      else if (i < a.length && (j >= b.length || L[(i + 1) * w + j]! >= L[i * w + j + 1]!)) ops.push({ k: "remove", t: a[i]!, o: ++i, n: j });
      else ops.push({ k: "add", t: b[j]!, o: i, n: ++j });
    }
  }
  const rows: DiffRow[] = [];
  let k = 0;
  while (k < ops.length) {
    if (ops[k]!.k === "context") {
      k += 1;
      continue;
    }
    // one hunk: from `context` lines before this change to `context` after the last change near it
    const start = Math.max(0, k - context);
    let end = k;
    let quiet = 0;
    for (let m = k; m < ops.length; m += 1) {
      if (ops[m]!.k === "context") {
        quiet += 1;
        if (quiet > context * 2) break;
      } else {
        quiet = 0;
        end = m;
      }
    }
    const stop = Math.min(ops.length, end + context + 1);
    const slice = ops.slice(start, stop);
    const first = slice[0]!;
    const oldLines = slice.filter((x) => x.k !== "add").length;
    const newLines = slice.filter((x) => x.k !== "remove").length;
    // an add carries the old lines before it (`o`), a remove the new ones (`n`): +1 is the first line it touches
    const oldStart = first.k === "add" ? first.o + (oldLines ? 1 : 0) : first.o;
    const newStart = first.k === "remove" ? first.n + (newLines ? 1 : 0) : first.n;
    rows.push({ n: "", sign: "@", kind: "hunk", text: `@@ -${oldStart},${oldLines} +${newStart},${newLines} @@` });
    for (const x of slice) {
      if (x.k === "context") rows.push({ n: String(x.n), sign: " ", kind: "context", text: x.t });
      else if (x.k === "add") rows.push({ n: String(x.n), sign: "+", kind: "add", text: x.t });
      else rows.push({ n: String(x.o), sign: "-", kind: "remove", text: x.t });
    }
    k = stop;
  }
  return rows;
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
  imports: [IconComponent, KjButtonComponent, KjSkeletonComponent, OrreryTranscriptItemComponent],
  host: { class: "sc", role: "region", "aria-label": "Changes", "[attr.data-orrery-theme]": "theme()", "(keydown)": "onKey($event)" },
  template: `
    <header class="sc-bar">
      <kj-button kjVariant="outline" kjSize="sm" data-testid="sc-back" (click)="back.emit()" title="Back to the conversation (Esc)">
        <app-icon name="chat" size="sm" /> Back to chat
      </kj-button>
      <app-icon name="diff" size="sm" />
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
        <div class="sc-list" role="listbox" aria-label="Changed files" tabindex="0" data-testid="sc-list">
          @for (c of changes(); track c.path) {
            <button type="button" role="option" class="sc-file" data-testid="sc-file" [attr.aria-selected]="c.path === selected()" [attr.data-kind]="c.kind" (click)="path.set(c.path)">
              <span class="sc-dot" aria-hidden="true"></span>
              <span class="p" [title]="c.path">{{ c.path }}</span>
              @if (c.binary) { <span class="m">binary</span> } @else { <span class="add tnum">+{{ c.add }}</span>@if (c.del > 0) { <span class="del tnum">−{{ c.del }}</span> } }
            </button>
          }
        </div>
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
      .sc-list { overflow-y: auto; background: var(--panel); border-right: 1px solid var(--hair); padding: var(--sp-2) 0; outline: none; }
      .sc-list:focus-visible { box-shadow: inset 0 0 0 1px var(--ui-focus); }
      .sc-file { width: 100%; display: flex; align-items: center; gap: var(--sp-4); min-height: var(--tree-row-h); padding: var(--sp-1) var(--sp-6); border: 0; background: transparent; color: var(--ink-2); font-family: var(--font-mono); font-size: var(--fs-badge); text-align: left; cursor: pointer; transition: background-color 120ms ease; }
      .sc-file:hover { background: var(--panel-2); }
      .sc-file[aria-selected="true"] { background: var(--panel-3); color: var(--ink); }
      .sc-dot { width: var(--sp-3); height: var(--sp-3); border-radius: 50%; background: var(--vcs-modified); flex: none; }
      .sc-file[data-kind="added"] .sc-dot { background: var(--vcs-added); }
      .sc-file[data-kind="deleted"] .sc-dot { background: var(--vcs-deleted); }
      .sc-file[data-kind="deleted"] .p { color: var(--vcs-deleted); text-decoration: line-through; }
      .sc-file .p { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
      .sc-file .m { color: var(--ink-4); }
      .sc-diff { overflow: auto; padding: var(--sp-6); min-width: 0; }
      .sc-empty { margin: 0; padding: var(--sp-7) var(--sp-6); color: var(--ink-3); font-size: var(--fs-meta); line-height: 1.5; }
      .sc-empty code { font-family: var(--font-mono); color: var(--ink-2); }
      @container (max-width: 560px) { .sc-body { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); } .sc-list { max-height: 35%; border-right: 0; border-bottom: 1px solid var(--hair); } }
    `,
  ],
})
export class SessionChangesComponent {
  private readonly ui = inject(UiStore);
  /** The edit card's palette pinned to the ADE's theme, as the chat panel pins the chat's. */
  protected readonly theme = computed<ChatTheme>(() => (this.ui.tweaks().theme === "light" ? "paper" : "graphite"));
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

  protected readonly folded = signal(false);
  protected readonly changes = computed<ChangeRow[]>(() => this.rows() ?? this.state()?.rail().changes ?? []);
  protected readonly total = computed(() => {
    const r = this.rows();
    if (!r) return this.state()?.rail().changesTotal ?? { files: 0, add: 0, del: 0 };
    return { files: r.length, add: r.reduce((n, c) => n + c.add, 0), del: r.reduce((n, c) => n + c.del, 0) };
  });
  protected readonly note = computed<ChangesNote | null>(() => (this.rows() ? null : (this.state()?.rail().changesNote ?? null)));
  protected readonly selected = computed(() => {
    const p = this.path();
    const rows = this.changes();
    return rows.some((c) => c.path === p) ? p : (rows[0]?.path ?? null);
  });
  /** The worktree's diff of the selected file, once read (`key`: path and its live counts). */
  private readonly worktree = signal<{ key: string; path: string; rows: DiffRow[] } | null>(null);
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
  protected readonly item = computed<TranscriptItem | null>(() => {
    const p = this.selected();
    if (!p) return null;
    const w = this.worktree();
    const fromTree = w && w.path === p && w.rows.length > 0 ? w.rows : null;
    const st = this.state();
    const e = fromTree || !st ? null : fileEdits(st.items(), p);
    const rows = fromTree ?? e?.rows;
    if (!rows) return null;
    const add = rows.filter((r) => r.kind === "add").length;
    const del = rows.filter((r) => r.kind === "remove").length;
    return { kind: "edits", key: `changes:${p}`, title: p, add, del, files: [{ name: p, add, del }], diff: rows, open: !this.folded() };
  });

  constructor() {
    effect(() => {
      const read = this.readDiff();
      const key = this.selectedKey();
      const p = this.selected();
      if (!read || !key || !p) return;
      untracked(() => {
        read(p).then(
          (d) => {
            if (this.selectedKey() === key) this.worktree.set({ key, path: p, rows: lineDiffRows(d.old, d.new) });
          },
          () => {
            if (this.selectedKey() === key) this.worktree.set({ key, path: p, rows: [] });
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
