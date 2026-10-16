import { ChangeDetectionStrategy, Component, computed, effect, inject, signal, untracked } from "@angular/core";
import { KjDialogRef } from "@kouji-ui/components";
import {
  type ChangedFile,
  type DiffComment,
  type DiffLine,
  OrrBadgeComponent,
  OrrCodeComponent,
  OrrDiffComponent,
  OrrDialogShellComponent,
  OrrDialogTitleDirective,
  OrrFileTreeComponent,
  fileLines,
} from "@orrery/ui";

import { AgentWorkStore } from "../agents/agent-work.store";
import { ReviewStore } from "../agents/review.store";
import { WorkspaceFilesService } from "../commands/workspace-files.service";
import { AgentsStore } from "../stores/agents.store";
import { UiStore } from "../ui/ui.store";
import { notesByPath, reviewComment } from "./deck-model";
import type { HarnessWorkspaceOps } from "./harness-workspace-ops";

/** Rows drawn at once: a filter narrows a big worktree. */
const MAX_ROWS = 400;

/** What the dialog shows: an agent's worktree, read-only. */
export interface OpenFileContext {
  agentId: string;
  /** The agent's name (comments: "Comment for <name> on …"). */
  name: string;
  /** The project, the dialog's title. */
  project: string;
  /** The worktree's folder name. */
  worktree: string;
  /** The file to show first. */
  path: string | null;
  /** A harness session's workspace: its changed files, and files read through its node (`workspace.read`). */
  harness?: HarnessWorkspaceOps;
}

/** The repo's files as the list draws them: changed files carry their letter, the rest none. */
export function browseRows(paths: readonly string[], changed: ReadonlyMap<string, string>, q: string): { rows: ChangedFile[]; more: number } {
  const needle = q.trim().toLowerCase();
  const all = needle ? paths.filter((p) => p.toLowerCase().includes(needle)) : paths;
  const rows = all.slice(0, MAX_ROWS).map((p) => ({ path: p, status: changed.get(p) ?? "" }));
  return { rows, more: Math.max(0, all.length - MAX_ROWS) };
}

/**
 * Open a file (T00 `Open a file`, `.o-dialog--lg`): any file of the agent's
 * worktree, read-only, without leaving Agent mode. Left, a filter and the
 * files (`orr-filetree`, changed ones with their VCS letter); right, the file:
 * a changed file as its whole diff (a click on a line number comments, into
 * the same review queue as IDE mode), any other as `orr-code`.
 */
@Component({
  selector: "app-open-file-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDialogShellComponent, OrrDialogTitleDirective, OrrFileTreeComponent, OrrCodeComponent, OrrDiffComponent, OrrBadgeComponent],
  host: { "data-testid": "open-file-dialog" },
  template: `
    @if (ctx(); as c) {
      <orr-dialog-shell icon="file" size="lg" [heading]="c.project">
        <span orrDialogTitle class="of-sub">{{ c.harness ? "session " + c.name + " · read-only" : "worktree " + c.worktree + " · read-only" }}</span>
        <div class="of-body">
          <div class="of-list">
            <div class="of-filter">
              <input class="o-input" aria-label="Filter files" placeholder="Filter files" data-testid="of-filter" [value]="q()" (input)="q.set($any($event.target).value)" (keydown.enter)="openTyped()" />
            </div>
            <orr-filetree mode="flat" [head]="false" [toggle]="false" label="Files" [files]="list().rows" [selected]="sel()"
              [emptyText]="emptyText()" (fileOpen)="sel.set($event)" />
            @if (list().more) { <div class="o-hint of-more">{{ list().more }} more · narrow the filter</div> }
          </div>
          <div class="of-file">
            @if (sel(); as p) {
              <div class="of-head">
                <span class="of-path" [title]="p">{{ p }}</span>
                <orr-badge>read-only</orr-badge>
                <span class="of-note" data-testid="of-note">{{ note() }}</span>
              </div>
              @if (text() === null) {
                <div class="o-hint of-wait">{{ failed() ? (failMsg() ?? "This file could not be read.") : "Reading " + p + "…" }}</div>
              } @else if (diff(); as d) {
                <orr-diff class="of-view" [lines]="d" [file]="p" whole [fileHead]="false" commentable [commentLabel]="'Comment for ' + c.name + ' on'"
                  [notes]="notesFor(p)" (comment)="onComment($event)" />
              } @else {
                <orr-code class="of-view" flat [text]="text() ?? ''" [lang]="p" />
              }
            }
          </div>
        </div>
      </orr-dialog-shell>
    }
  `,
  styles: [
    `
      .of-sub { font-size: var(--fs-meta); color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; }
      .of-body { display: grid; grid-template-columns: 300px minmax(0, 1fr); height: min(66vh, 600px); margin: 0 round(calc(-18px * var(--density)), 1px) round(calc(-14px * var(--density)), 1px); /* the dialog body has no top padding (the head is symmetric): cancel the sides and bottom only */ border-top: 1px solid var(--hair); }
      .of-list { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--hair); }
      .of-filter { padding: var(--sp-4); flex: none; }
      .of-list > orr-filetree { flex: 1; min-height: 0; }
      .of-more { padding: var(--sp-3) var(--sp-6); flex: none; }
      .of-file { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .of-head { display: flex; align-items: center; gap: var(--sp-4); padding: var(--sp-4) var(--sp-6); border-bottom: 1px solid var(--hair); flex: none; min-width: 0; }
      .of-path { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: var(--fs-meta) var(--font-mono); color: var(--ink); }
      .of-note { margin-left: auto; font-size: var(--fs-badge); color: var(--ink-3); white-space: nowrap; }
      .of-view { flex: 1; min-height: 0; overflow: auto; }
      orr-code.of-view { background: var(--bg); }
      .of-wait { padding: var(--sp-7) var(--sp-6); }
    `,
  ],
})
export class OpenFileDialogComponent {
  private readonly files = inject(WorkspaceFilesService);
  private readonly agents = inject(AgentsStore);
  private readonly work = inject(AgentWorkStore);
  private readonly review = inject(ReviewStore);
  private readonly ui = inject(UiStore);
  readonly ref = inject(KjDialogRef, { optional: true });

  readonly ctx = signal<OpenFileContext | null>(null);
  readonly q = signal("");
  readonly sel = signal<string | null>(null);
  private readonly paths = signal<string[]>([]);
  readonly loading = signal(true);

  /** Changed paths → their letter (git status of the worktree). */
  private readonly changed = computed(() => {
    const h = this.ctx()?.harness;
    const rows: readonly { path: string; state: string }[] = h ? h.changes() : this.work.changesFor(this.ctx()?.agentId ?? "").data;
    return new Map(rows.map((f) => [f.path, f.state as string]));
  });
  readonly list = computed(() => {
    const changed = this.changed();
    // changed files are listed even before (or without) the worktree walk
    const all = [...new Set([...this.paths(), ...changed.keys()])].sort();
    return browseRows(all, changed, this.q());
  });

  /** The shown file: its text (null while reading) and, changed, its whole diff. */
  readonly text = signal<string | null>(null);
  readonly failed = signal(false);
  /** Why a harness session's file could not be read, in words that say what to do. */
  readonly failMsg = signal<string | null>(null);
  readonly emptyText = computed(() => {
    if (this.loading()) return "Reading the worktree…";
    if (this.ctx()?.harness) return "No changed file yet. Type a path in the filter and press Enter to open it.";
    return "No file matches. Clear the filter to see every file.";
  });
  readonly diff = signal<DiffLine[] | null>(null);
  readonly note = computed(() => {
    const st = this.changed().get(this.sel() ?? "");
    return st === "A" ? "added in this worktree" : st === "D" ? "deleted in this worktree" : st ? "modified in this worktree" : "unchanged";
  });
  readonly notes = computed(() => notesByPath(this.review.list(this.ctx()?.agentId ?? "")));

  protected notesFor(path: string): readonly number[] {
    return this.notes()[path] ?? [];
  }

  constructor() {
    effect(() => {
      const c = this.ctx();
      const p = this.sel();
      if (!c || !p) return;
      const st = untracked(() => this.changed().get(p));
      this.text.set(null);
      this.diff.set(null);
      this.failed.set(false);
      this.failMsg.set(null);
      if (c.harness) {
        c.harness.read(p).then(
          (t) => {
            if (this.sel() !== p) return;
            this.diff.set(null);
            this.text.set(t);
          },
          (e: unknown) => {
            if (this.sel() !== p) return;
            this.failMsg.set(e instanceof Error ? e.message : String(e));
            this.failed.set(true);
          },
        );
        return;
      }
      this.agents.diff(c.agentId, p).then(
        (d) => {
          if (this.sel() !== p) return;
          this.diff.set(st ? fileLines(d.old, d.new) : null);
          this.text.set(d.new);
        },
        () => {
          if (this.sel() === p) this.failed.set(true);
        },
      );
    });
  }

  bind(c: OpenFileContext): void {
    this.ctx.set(c);
    if (c.harness) {
      // A node lists no files: the session's changes, and any path typed in the filter.
      this.loading.set(false);
      this.sel.set(c.path ?? this.list().rows[0]?.path ?? null);
      return;
    }
    this.files.filesFor(c.agentId).then(
      (ps) => {
        this.paths.set(ps.map((p) => p.replace(/\\/g, "/")));
        this.loading.set(false);
        if (!this.sel()) this.sel.set(c.path ?? this.list().rows[0]?.path ?? null);
      },
      () => this.loading.set(false),
    );
    if (c.path) this.sel.set(c.path);
  }

  /** A harness session: Enter opens the typed path, listed or not (the node answers or says why not). */
  protected openTyped(): void {
    if (!this.ctx()?.harness) return;
    const typed = this.q().trim().replaceAll("\\", "/");
    if (typed) this.sel.set(typed);
  }

  protected onComment(c: DiffComment): void {
    const id = this.ctx()?.agentId;
    if (!id) return;
    this.review.add(id, reviewComment(c));
    const n = this.review.count(id);
    this.ui.flash(`Added to the review · ${n} comment${n === 1 ? "" : "s"}, sent as one turn`);
  }
}
