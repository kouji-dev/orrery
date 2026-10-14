import {
  ChangeDetectionStrategy,
  Component,
  computed,
  EventEmitter,
  inject,
  Input,
  Output,
  signal,
} from "@angular/core";
import { OrrBadgeComponent, OrrDialogActionsDirective, OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent } from "@orrery/ui";
import { isBlock, ReviewComment, ReviewStore } from "../../agents/review.store";
import { AgentReviewService } from "../../agents/agent-review.service";
import { fileName, fileDir } from "../../utils";
import { KjButtonComponent, KjDialogService, KjTextareaComponent } from "@kouji-ui/components";

function refLines(c: { fromLine: number; toLine: number }): string {
  return c.fromLine === c.toLine ? `${c.fromLine}` : `${c.fromLine}-${c.toLine}`;
}

export interface FileGroup {
  file: string;
  items: ReviewComment[];
}

/** Pure: bucket comments by file, files in first-comment order — shared by the
 *  per-pane Send review modal and the top-bar Feedback popover so both list
 *  the same queue the same way. */
export function groupByFile(comments: ReviewComment[]): FileGroup[] {
  const byFile: Record<string, FileGroup> = {};
  const order: string[] = [];
  for (const c of comments) {
    if (!byFile[c.file]) {
      byFile[c.file] = { file: c.file, items: [] };
      order.push(c.file);
    }
    byFile[c.file].items.push(c);
  }
  return order.map((f) => byFile[f]);
}

// ─── Modal ───────────────────────────────────────────────────────────────────

/**
 * SendReviewModalComponent — pending comments grouped by file + global note +
 * send, on `orr-dialog-shell` (`.o-dialog--md`). Opened through kouji's dialog
 * service by {@link SendReviewButtonComponent}: the overlay gives the scrim,
 * focus trap, Esc and outside-click; × / Cancel / Send emit `close`.
 * Inputs use decorator @Input backed by signals (vitest JIT / NG0950 workaround).
 */
@Component({
  selector: "app-send-review-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrBadgeComponent, OrrDialogShellComponent, OrrDialogActionsDirective, OrrDialogFootDirective, KjButtonComponent, KjTextareaComponent],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Send review" },
  template: `
    <orr-dialog-shell heading="Send review" icon="chat" size="md" [sub]="subline()" (closed)="close.emit()">
      <orr-badge orrDialogActions tone="accent">→ {{ agentName() || agent() }}</orr-badge>

      <!-- grouped comment list -->
      <div class="sr-list">
        @if (groups().length === 0) {
          <div class="o-hint">no comments yet — hover a line and click the + to add one</div>
        } @else {
          @for (g of groups(); track g.file) {
            <div>
              <div class="sr-file">
                <orr-icon name="file" size="sm" />
                <span class="dir">{{ dirOf(g.file) }}</span><span class="nm">{{ nameOf(g.file) }}</span>
                <span class="n tnum">{{ g.items.length }}</span>
              </div>
              @for (c of g.items; track c.id) {
                <div class="sr-row">
                  <span class="ln tnum">:{{ linesOf(c) }}</span>
                  <div class="bd">
                    <div class="q trunc">
                      @if (blockComment(c)) { <span class="dim">{{ c.lines.length }} lines · </span> }
                      {{ c.snippet || '(blank line)' }}
                    </div>
                    <div class="note"><span class="arr">→</span><span>{{ c.note }}</span></div>
                  </div>
                  <kj-button kjVariant="ghost" kjSize="icon" title="Delete comment" kjAriaLabel="Delete comment" (click)="removeComment(c.id)">
                    <orr-icon name="trash" size="sm" />
                  </kj-button>
                </div>
              }
            </div>
          }
        }
      </div>

      <!-- global note -->
      <div class="o-field">
        <span class="o-label">Global note <span class="o-hint sr-note-sub">· applies to the whole review</span></span>
        <kj-textarea
          [kjValue]="global()"
          (input)="onGlobalInput($event)"
          kjRows="2"
          kjResize="none"
          kjPlaceholder="Overall direction for this pass — e.g. tighten error handling and keep the public API stable…"
        />
      </div>

      <span orrDialogFoot class="o-hint">delivered to the agent as one structured message</span>
      <kj-button orrDialogFoot kjVariant="outline" (click)="close.emit()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="default" (click)="send()" [kjDisabled]="!comments().length">
        <orr-icon name="enter" size="sm" />Send to agent
      </kj-button>
    </orr-dialog-shell>
  `,
  styles: [
    `
      .sr-list { display: flex; flex-direction: column; gap: var(--sp-2); }
      .sr-file {
        display: flex; align-items: center; gap: var(--sp-3); padding: var(--sp-3) 0;
        position: sticky; top: 0; z-index: 1; background: var(--panel);
        font-size: var(--fs-badge); color: var(--ink-4);
      }
      .sr-file orr-icon { color: var(--ink-3); flex: none; }
      .sr-file .nm { color: var(--ink); margin-left: calc(-1 * var(--sp-3)); }
      .sr-file .n { margin-left: auto; font-size: var(--fs-micro); }
      .sr-row { display: flex; gap: var(--sp-5); padding: var(--sp-3) 0 var(--sp-4); }
      .sr-row .ln { flex: none; width: calc(var(--sp-11) + var(--sp-8)); padding-top: var(--sp-1); font-size: var(--fs-micro); color: var(--ink-3); text-align: right; }
      .sr-row .bd { flex: 1; min-width: 0; }
      .sr-row .q { font-family: var(--font-mono); font-size: var(--fs-badge); color: var(--ink-3); background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); padding: var(--sp-2) var(--sp-4); }
      .sr-row .q .dim { color: var(--ink-4); }
      .sr-row .note { display: flex; gap: var(--sp-3); margin-top: var(--sp-3); font-size: var(--fs-badge); color: var(--ink); line-height: 1.5; white-space: pre-wrap; word-break: break-word; }
      .sr-row .arr { color: var(--ui-ink); flex: none; }
      .sr-note-sub { text-transform: none; letter-spacing: normal; font-weight: var(--fw-normal); }
    `,
  ],
})
export class SendReviewModalComponent {
  readonly review = inject(ReviewStore);
  readonly agentReview = inject(AgentReviewService);

  // Decorator @Input backed by signals — vitest JIT / NG0950 workaround.
  readonly agent = signal("");
  readonly agentName = signal("");

  @Input("agent") set agentInput(v: string) { this.agent.set(v); }
  @Input("agentName") set agentNameInput(v: string) { this.agentName.set(v); }

  @Output() close = new EventEmitter<void>();

  readonly global = signal("");

  readonly comments = computed(() => this.review.list(this.agent()));

  readonly groups = computed(() => groupByFile(this.comments()));

  /** Head sub-title: "3 comments · 2 files". */
  readonly subline = computed(() => {
    const n = this.comments().length;
    const f = this.groups().length;
    return `${n} comment${n !== 1 ? "s" : ""} · ${f} file${f !== 1 ? "s" : ""}`;
  });

  nameOf(path: string): string { return fileName(path); }
  dirOf(path: string): string { return fileDir(path); }
  linesOf(c: { fromLine: number; toLine: number }): string { return refLines(c); }
  blockComment(c: { fromLine: number; toLine: number }): boolean { return isBlock(c); }

  onGlobalInput(e: Event): void {
    this.global.set((e.target as HTMLTextAreaElement).value);
  }

  removeComment(id: string): void {
    this.review.remove(this.agent(), id);
  }

  send(): void {
    const payload = this.review.buildPayload(this.agent(), this.global());
    this.agentReview.sendReview(this.agent(), payload);
    this.review.clear(this.agent());
    this.close.emit();
  }
}

// ─── Button ──────────────────────────────────────────────────────────────────

/**
 * SendReviewButtonComponent — toolbar button; hidden when count===0. Opens
 * {@link SendReviewModalComponent} through kouji's dialog service.
 */
@Component({
  selector: "app-send-review-button",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrBadgeComponent, KjButtonComponent],
  template: `
    @if (count() > 0) {
      <kj-button kjVariant="outline" [kjPressed]="open()" (click)="openModal()" title="Review all pending comments and send them to this agent">
        <orr-icon name="chat" size="sm" />Send review
        <orr-badge tone="accent" solid>{{ count() }}</orr-badge>
      </kj-button>
    }
  `,
})
export class SendReviewButtonComponent {
  readonly review = inject(ReviewStore);
  private readonly dialog = inject(KjDialogService);

  // Decorator @Input backed by signals — vitest JIT / NG0950 workaround.
  readonly agent = signal("");
  readonly agentName = signal("");

  @Input("agent") set agentInput(v: string) { this.agent.set(v); }
  @Input("agentName") set agentNameInput(v: string) { this.agentName.set(v); }

  readonly open = signal(false);

  readonly count = computed(() => this.review.count(this.agent()));

  openModal(): void {
    if (this.open()) return;
    const ref = this.dialog.open<SendReviewModalComponent>(SendReviewModalComponent);
    ref.instance.agent.set(this.agent());
    ref.instance.agentName.set(this.agentName());
    ref.instance.close.subscribe(() => ref.close());
    this.open.set(true);
    ref.afterClosed$.subscribe(() => this.open.set(false));
  }
}
