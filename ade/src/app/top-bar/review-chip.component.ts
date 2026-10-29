import { OrrBadgeComponent, OrrDialogFootDirective, OrrDialogShellComponent, OrrDotComponent, OrrIconComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, effect, inject, signal, untracked } from "@angular/core";
import { KjButtonComponent, KjDialogRef, KjDialogService } from "@kouji-ui/components";
import { Agent } from "../models";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentReviewService } from "../agents/agent-review.service";
import { isBlock, ReviewComment, ReviewStore } from "../agents/review.store";
import { UiStore } from "../ui/ui.store";
import { fileDir, fileName } from "../utils";
import { FileGroup, groupByFile } from "../workspace/review/send-review.component";

interface AgentGroup {
  agentId: string;
  /** Undefined when the agent was removed after its comments were queued —
   *  the queue still shows (and can be discarded), it just has no live row. */
  agent: Agent | undefined;
  comments: ReviewComment[];
  files: FileGroup[];
}

/**
 * The cross-agent review queue (T09 `Feedback`): every queued comment, grouped
 * agent → file → row, with a single OK that delivers each agent its own
 * message. An `orr-dialog-shell` (`.o-dialog--sm`) opened through kouji's
 * dialog service by {@link ReviewChipComponent}; Cancel / × close it and the
 * comments stay queued.
 */
@Component({
  selector: "app-feedback-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, OrrIconComponent, OrrDotComponent, OrrBadgeComponent, OrrToolBadgeComponent, OrrDialogShellComponent, OrrDialogFootDirective],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Feedback" },
  template: `
    <orr-dialog-shell class="fbd" heading="Feedback" icon="chat" size="sm" [sub]="subline()">
      @for (g of groups(); track g.agentId) {
        <div class="fbd-agent">
          <div class="fbd-ahead">
            <orr-dot [state]="g.agent?.status ?? 'idle'" [pulse]="(g.agent?.status ?? 'idle') === 'running'" />
            <span class="nm">{{ g.agent?.name ?? g.agentId }}</span>
            @if (g.agent) { <orr-tool-badge [tool]="g.agent.tool" [size]="14" /> }
            <orr-badge class="tnum">{{ g.comments.length }}</orr-badge>
            <span class="fbd-discard">
              <kj-button kjVariant="ghost" kjSize="xs" title="Discard this agent's comments" (click)="review.clear(g.agentId)">
                <orr-icon name="trash" size="sm" />Discard
              </kj-button>
            </span>
          </div>
          @for (f of g.files; track f.file) {
            <div class="fbd-file">
              <orr-icon name="file" size="sm" />
              <span>{{ dirOf(f.file) }}</span><span class="nm">{{ nameOf(f.file) }}</span>
            </div>
            @for (c of f.items; track c.id) {
              <div class="fbd-row">
                <span class="ln tnum">:{{ linesOf(c) }}</span>
                <span class="q">{{ quoteOf(c) }}</span>
                <span class="note"><span class="arr">→</span><span>{{ c.note }}</span></span>
              </div>
            }
          }
        </div>
      }

      <span orrDialogFoot class="o-hint">OK sends each agent its comments as one message</span>
      <kj-button orrDialogFoot kjVariant="outline" title="Close — comments stay queued" (click)="ref?.close()">
        <orr-icon name="x" size="sm" />Cancel
      </kj-button>
      <kj-button orrDialogFoot kjVariant="default" [kjDisabled]="!groups().length" (click)="sendAll()">
        <orr-icon name="enter" size="sm" />OK
      </kj-button>
    </orr-dialog-shell>
  `,
})
export class FeedbackDialogComponent {
  readonly review = inject(ReviewStore);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly agentReview = inject(AgentReviewService);
  private readonly ui = inject(UiStore);
  readonly ref = inject(KjDialogRef, { optional: true });

  readonly total = computed(() => this.review.totalCount());

  readonly groups = computed<AgentGroup[]>(() => {
    const agents = this.runtime.agents();
    return this.review.allByAgent().map((g) => ({
      agentId: g.agentId,
      agent: agents.find((a) => a.id === g.agentId),
      comments: g.comments,
      files: groupByFile(g.comments),
    }));
  });

  /** "2 comments · 1 agent". */
  readonly subline = computed(() => {
    const n = this.total();
    const a = this.groups().length;
    return `${n} comment${n !== 1 ? "s" : ""} · ${a} agent${a !== 1 ? "s" : ""}`;
  });

  constructor() {
    // Discarding the last agent's queue leaves nothing to review: close.
    effect(() => {
      if (!this.groups().length) untracked(() => this.ref?.close());
    });
  }

  nameOf(path: string): string { return fileName(path); }
  dirOf(path: string): string { return fileDir(path); }
  linesOf(c: { fromLine: number; toLine: number }): string {
    return c.fromLine === c.toLine ? `${c.fromLine}` : `${c.fromLine}–${c.toLine}`;
  }
  /** Block comments summarise as a line count; single-line ones quote the text. */
  quoteOf(c: ReviewComment): string {
    if (isBlock(c)) return `${c.lines.length} lines`;
    return `“${c.quote || c.snippet || "(blank)"}”`;
  }

  /** One message per agent, then the queue empties and the dialog closes. */
  sendAll(): void {
    const groups = this.groups();
    for (const g of groups) {
      this.agentReview.sendReview(g.agentId, this.review.buildPayload(g.agentId, ""));
      this.review.clear(g.agentId);
    }
    this.ref?.close();
    this.ui.flash(`sent feedback to ${groups.length} agent${groups.length !== 1 ? "s" : ""}`);
  }
}

/**
 * ReviewChipComponent — top-bar "Feedback" chip (T09: outline button, chat
 * icon, solid accent count). The per-pane Send review button only sees ONE
 * agent's queue; this opens the cross-agent {@link FeedbackDialogComponent}.
 * Hidden while nothing is queued so the right cluster keeps its usual width.
 */
@Component({
  selector: "app-review-chip",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, OrrIconComponent, OrrBadgeComponent],
  template: `
    @if (total() > 0) {
      <kj-button
        kjVariant="outline"
        [kjPressed]="open()"
        [attr.aria-expanded]="open()"
        (click)="toggle()"
        [title]="'Feedback · ' + total() + ' comment' + (total() !== 1 ? 's' : '') + ' queued'"
        kjAriaLabel="Feedback"
      >
        <orr-icon name="chat" size="sm" />
        <orr-badge class="tnum" tone="accent" solid>{{ total() }}</orr-badge>
      </kj-button>
    }
  `,
})
export class ReviewChipComponent {
  readonly review = inject(ReviewStore);
  private readonly dialog = inject(KjDialogService);
  private ref: KjDialogRef<FeedbackDialogComponent> | null = null;

  readonly open = signal(false);
  readonly total = computed(() => this.review.totalCount());

  toggle(): void {
    if (this.ref) {
      this.ref.close();
      return;
    }
    const ref = this.dialog.open<FeedbackDialogComponent>(FeedbackDialogComponent);
    this.ref = ref;
    this.open.set(true);
    ref.afterClosed$.subscribe(() => {
      this.ref = null;
      this.open.set(false);
    });
  }
}
