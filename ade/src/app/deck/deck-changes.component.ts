import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal, untracked, viewChild } from "@angular/core";
import { type DiffComment, type DiffLine, OrrChangesPanelComponent, OrrDotComponent, OrrIconComponent, type ReviewFile, fileLines, sameLines, sameReviewFiles } from "@orrery/ui";

import { HARNESS_REVIEW_PREFIX } from "../agents/agent-review.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { ReviewStore } from "../agents/review.store";
import { AgentsStore } from "../stores/agents.store";
import { UiStore } from "../ui/ui.store";
import { DeckDialogsService } from "./deck-dialogs.service";
import { type DeckCard, agentReviewFiles, notesByPath, reviewComment } from "./deck-model";
import { DeckService } from "./deck.service";

/** Files read ahead of the one the Expand review shows, so N / P find the next change across files. */
const READ_AHEAD = 3;

/** A read diff: the file's lines (null when the worktree could not be read), and what they were read for. */
export interface ReadDiff {
  /** `fileSig` when read: a later signature means the file moved, so it is read again (the old lines stay up meanwhile). */
  sig: string;
  lines: DiffLine[] | null;
  /** Both sides as read: the panel shows IDE mode's Monaco diff for them. */
  text?: { old: string; new: string };
}

/** What a file's content is read against: its letter, its counts and the worktree's scan count. */
export function fileSig(f: ReviewFile, rev: number): string {
  return `${f.status ?? ""}|${f.add ?? 0}|${f.del ?? 0}|${rev}`;
}

/**
 * The files with their lines: the worktree's when read (an older read stays up while a newer one is
 * in flight: a scan never blanks the diff), else what the conversation holds.
 */
export function withReadLines(base: readonly ReviewFile[], read: ReadonlyMap<string, ReadDiff>, inFlight: ReadonlyMap<string, string> = new Map()): ReviewFile[] {
  return base.map((f) => {
    const r = read.get(f.path);
    if (!r?.lines?.length) return inFlight.has(f.path) ? { ...f, reading: true } : f;
    return r.text ? { ...f, lines: r.lines, before: r.text.old, after: r.text.new } : { ...f, lines: r.lines };
  });
}

/** Store a finished read; the map is kept as is when nothing moved (no re-render). */
export function adoptRead(
  read: ReadonlyMap<string, ReadDiff>,
  path: string,
  sig: string,
  lines: DiffLine[] | null,
  text?: { old: string; new: string },
): ReadonlyMap<string, ReadDiff> {
  const prev = read.get(path);
  const same = !!prev && (prev.lines === lines || (!!prev.lines && !!lines && sameLines(prev.lines, lines)));
  if (prev && same && prev.sig === sig) return read;
  return new Map(read).set(path, { sig, lines: same ? prev!.lines : lines, text: same ? (prev!.text ?? text) : text });
}

/**
 * Agent mode's changes column (T00 `section Changes`): `orr-changes-panel`
 * beside the conversation — collapsed, the changed files, or the files with
 * the selected one's diff — and its Expand review. One component for both
 * kinds of card: an external agent's worktree (git status, `agent_diff`), or a
 * harness session's live changes (its worktree diff when the session is on
 * this machine, else the diffs its conversation holds).
 *
 * A click on a line number queues a comment in the same review queue as IDE
 * mode (`ReviewStore`): the top bar's Feedback sends it as one turn.
 */
@Component({
  selector: "app-deck-changes",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrChangesPanelComponent, OrrDotComponent, OrrIconComponent],
  host: { class: "deck-changes", "[attr.data-state]": "deck.changes()" },
  template: `
    <orr-changes-panel
      data-testid="deck-changes"
      [files]="files()"
      [(state)]="deck.changes"
      [(selected)]="deck.changesPath"
      [mode]="ui.diffTreeMode() ? 'tree' : 'flat'"
      (modeChange)="ui.diffTreeMode.set($event === 'tree')"
      [reviewTitle]="'Review · ' + card().name"
      commentable
      [commentLabel]="'Comment for ' + card().name + ' on'"
      [notes]="notes()"
      [openable]="!!card().agentId"
      [emptyTextFor]="emptyFor"
      cycleKey="⌥C"
      (comment)="onComment($event)"
      (openFile)="dialogs.openFiles(card(), $event)"
    >
      <button orrPanelHead type="button" class="dc-wt" data-testid="deck-changes-wt" [disabled]="!card().agentId" [title]="wtTitle()" (click)="dialogs.openFiles(card())">
        <orr-dot [state]="card().status" [pulse]="card().status === 'running'" />
        <span class="dc-wt-name">{{ wtName() }}</span>
        <orr-icon name="chevron-down" [size]="9" />
      </button>
    </orr-changes-panel>
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      :host([data-state="collapsed"]) { display: none; }
      orr-changes-panel { flex: 1; }
      .dc-wt { display: inline-flex; align-items: center; gap: var(--sp-3); min-width: 0; height: var(--ctl-h-sm); padding: 0 var(--sp-3) 0 round(calc(7px * var(--density)), 1px); border: 1px solid var(--hair); border-radius: var(--r-sm); background: var(--panel-2); color: var(--ink-2); font: var(--fs-badge) var(--font-mono); cursor: pointer; }
      .dc-wt:hover:not(:disabled) { border-color: var(--hair-2); color: var(--ink); }
      .dc-wt:disabled { cursor: default; }
      .dc-wt:focus-visible { outline: none; box-shadow: var(--ui-ring); }
      .dc-wt-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .dc-wt orr-icon { color: var(--ink-4); flex: none; }
    `,
  ],
})
export class DeckChangesComponent {
  readonly card = input.required<DeckCard>();

  protected readonly deck = inject(DeckService);
  protected readonly ui = inject(UiStore);
  protected readonly dialogs = inject(DeckDialogsService);
  private readonly work = inject(AgentWorkStore);
  private readonly agents = inject(AgentsStore);
  private readonly review = inject(ReviewStore);
  private readonly panel = viewChild(OrrChangesPanelComponent);

  /** The harness session's chat, when it is the one the detail pane shows. */
  private readonly live = computed(() => {
    const l = this.deck.chatLive();
    const a = this.chatAddress();
    return l && a && l.address === a ? l : null;
  });

  /**
   * The changed files before their diffs are read: the worktree's, or the session's (with the diffs
   * its conversation holds). Held while equal: the session's chat rebuilds its list on every frame.
   */
  private readonly base = computed<ReviewFile[]>(
    () => {
      const id = this.agentId();
      if (id) return agentReviewFiles(this.work.changesFor(id).data);
      return this.live()?.state.changes() ?? [];
    },
    { equal: sameReviewFiles },
  );
  /** Bumps when the content may have moved with unchanged counts (a worktree scan). */
  private readonly rev = computed(() => {
    const id = this.agentId();
    return id ? this.work.scanSeqFor(id) : 0;
  });
  /** Where diffs come from: the worktree (an agent, or a session on this machine), else none. */
  private readonly reader = computed<((f: ReviewFile) => Promise<{ old: string; new: string }>) | null>(() => {
    const id = this.agentId();
    if (id) return (f) => this.agents.diff(id, f.path, f.from);
    const read = this.live()?.readDiff;
    return read ? (f) => read(f.path) : null;
  });

  /** Read diffs, by path, for this card: the whole file's lines, or null when the worktree could not be read. */
  private readonly read = signal<ReadonlyMap<string, ReadDiff>>(new Map());
  /** Reads in flight: path to the signature being read. */
  private readonly reading = signal<ReadonlyMap<string, string>>(new Map());

  /** The files with their lines: the worktree's whole file when read, else what the conversation holds. */
  readonly files = computed<ReviewFile[]>(() => withReadLines(this.base(), this.read(), this.reading()), { equal: sameReviewFiles });

  /** Commented line numbers per file, from the review queue (shown as "in review"). */
  protected readonly notes = computed(() => {
    const k = this.queueKey();
    return k ? notesByPath(this.review.list(k)) : {};
  });

  private readonly queueKey = computed(() => {
    const c = this.card();
    return c.agentId ?? (c.chat ? HARNESS_REVIEW_PREFIX + c.chat.address : null);
  });

  protected readonly wtName = computed(() => {
    const c = this.card();
    if (c.agentId) return this.worktree().split(/[\\/]/).filter(Boolean).pop() || c.name;
    return c.chat?.branch ?? c.name;
  });
  protected readonly wtTitle = computed(() => (this.card().agentId ? `${this.worktree() || this.card().name} · open any file` : "A harness session: its files open from its own workspace"));
  private readonly worktree = computed(() => this.dialogs.worktreeOf(this.card()) ?? "");

  /** What the diff says for a file it has no lines of. */
  protected readonly emptyFor = (path: string): string | null => {
    const f = this.base().find((x) => x.path === path);
    if (!f) return null;
    // only a file never read says so: a re-read keeps the last diff up
    const r = this.read().get(path);
    if (this.reader() && !r) return "Reading the diff…";
    if (this.reader() && r && r.lines === null) return "No diff: the worktree could not be read.";
    if (!this.reader() && !f.lines.length) return "No diff: the conversation holds none, and the session's worktree is on another machine.";
    return "No line changes";
  };

  private readonly agentId = computed(() => this.card().agentId ?? null);
  /** The card's id: the card object itself is rebuilt on every fleet poll and stream frame. */
  private readonly cardId = computed(() => this.card().id);
  private readonly chatAddress = computed(() => this.card().chat?.address ?? null);

  constructor() {
    // An external agent's worktree: pinned while shown (never LRU-evicted), read once if never read.
    effect((onCleanup) => {
      const id = this.agentId();
      if (!id) return;
      onCleanup(this.work.pin(id));
      untracked(() => {
        if (this.work.changesFor(id).status === "idle") this.work.loadChanges(id);
      });
    });
    // Read diffs only where they show: the file beside the list, and in the
    // Expand review its file and the next few (a worktree can hold hundreds).
    effect(() => {
      const state = this.deck.changes();
      const reviewing = this.panel()?.reviewing() ?? null;
      const read = this.reader();
      const files = this.base();
      const shown = this.deck.changesPath();
      const rev = this.rev();
      if (!read || !files.length) return;
      untracked(() => {
        const want = new Set<string>();
        if (state === "expanded") want.add(files.some((f) => f.path === shown) ? shown! : (this.panel()?.current()?.path ?? files[0]!.path));
        for (const p of reviewing?.slice(0, READ_AHEAD + 1) ?? []) want.add(p);
        for (const f of files) if (want.has(f.path)) this.load(f, fileSig(f, rev), read);
      });
    });
    // E (the command): the Expand review, from anywhere in Agent mode.
    let asked = this.deck.expandAsk();
    effect(() => {
      const n = this.deck.expandAsk();
      if (n === asked) return;
      asked = n;
      untracked(() => {
        if (!this.base().length) this.ui.flash("No changes to review");
        else this.panel()?.openExpand();
      });
    });
    // Another card: drop what was read for the last one.
    let shownCard: string | null = null;
    effect(() => {
      const id = this.cardId();
      if (shownCard === null || shownCard === id) {
        shownCard = id; // the first card (its first reads may be in flight already)
        return;
      }
      shownCard = id;
      untracked(() => {
        this.read.set(new Map());
        this.reading.set(new Map());
      });
    });
  }

  private load(f: ReviewFile, sig: string, read: (f: ReviewFile) => Promise<{ old: string; new: string }>): void {
    const path = f.path;
    if (this.read().get(path)?.sig === sig || this.reading().get(path) === sig) return;
    this.reading.set(new Map(this.reading()).set(path, sig));
    const card = this.cardId();
    const done = (lines: DiffLine[] | null, text?: { old: string; new: string }) => {
      if (this.cardId() !== card || this.reading().get(path) !== sig) return; // another card, or a newer read
      const rest = new Map(this.reading());
      rest.delete(path);
      this.reading.set(rest);
      this.read.set(adoptRead(this.read(), path, sig, lines, text));
    };
    read(f).then(
      (d) => done(fileLines(d.old, d.new), d),
      () => done(null),
    );
  }

  /** A line comment: into the review queue, as in IDE mode. */
  protected onComment(c: DiffComment): void {
    const k = this.queueKey();
    if (!k) return;
    this.review.add(k, reviewComment(c));
    const n = this.review.count(k);
    this.ui.flash(`Added to the review · ${n} comment${n === 1 ? "" : "s"}, sent as one turn`);
  }
}
