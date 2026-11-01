/**
 * The review card of the Agent-mode thread (`design/App-00-Agent-mode-prototype`, `rv.has`): the host's
 * queue of line comments, shown above the composer — "Review · N comments in M files · sent as one
 * turn", one editable row per comment, an overall note, `Send review to <agent>` and `Discard`.
 *
 * The chat owns no queue (the ADE's is `ReviewStore`); the host hands it in as a view model and
 * answers the outputs. Nothing is sent from here: `send` carries the note, the host sends the turn.
 */

import { ChangeDetectionStrategy, Component, computed, input, output } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";
import { OrrIconComponent } from "@getorrery/ui";

/** One queued comment: where (`L12`, `L12-14`) and what was said. */
export interface ChatReviewRow {
  id: string;
  line: string;
  text: string;
}

/** The comments of one file, in the order they were queued. */
export interface ChatReviewFile {
  path: string;
  rows: ChatReviewRow[];
}

/** The review queue a host shows in the thread. */
export interface ChatReview {
  /** Who the review goes to: `Send review to <agent>`. */
  agent: string;
  files: ChatReviewFile[];
  /** The overall note typed so far. */
  note: string;
}

/** The card's title: `Review · 3 comments in 2 files`. */
export function reviewTitle(files: readonly ChatReviewFile[]): string {
  const n = files.reduce((k, f) => k + f.rows.length, 0);
  return `Review · ${n} ${n === 1 ? "comment" : "comments"} in ${files.length} ${files.length === 1 ? "file" : "files"}`;
}

@Component({
  selector: "orrery-review-card",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, OrrIconComponent],
  host: { "data-testid": "review-card" },
  template: `
    @if (shown()) {
      <section class="rv" [attr.aria-label]="title()">
        <div class="head">
          <orr-icon name="message" [size]="13" />
          <span class="title">{{ title() }}</span>
          <span class="sub">sent as one turn</span>
        </div>
        <div class="files">
          @for (f of review()!.files; track f.path) {
            <div class="file"><orr-icon name="file" [size]="13" />{{ f.path }}</div>
            @for (r of f.rows; track r.id) {
              <div class="row">
                <span class="ln">{{ r.line }}</span>
                <input
                  class="field"
                  [value]="r.text"
                  [attr.aria-label]="'Comment on line ' + r.line.replace('L', '')"
                  (change)="edit.emit({ id: r.id, text: $any($event.target).value })"
                />
                <button type="button" class="rm" title="Remove" aria-label="Remove comment" (click)="remove.emit(r.id)"><orr-icon name="x" [size]="13" /></button>
              </div>
            }
          }
        </div>
        <input
          #note
          class="field note"
          placeholder="overall note (optional)"
          aria-label="Overall note"
          [value]="review()!.note"
          (change)="noteChange.emit(note.value)"
        />
        <div class="acts">
          <kj-button kjVariant="default" kjSize="sm" (click)="send.emit(note.value)"><orr-icon name="corner-down-left" [size]="13" />Send review to {{ review()!.agent }}</kj-button>
          <kj-button kjVariant="outline" kjSize="sm" (click)="discard.emit()">Discard</kj-button>
        </div>
      </section>
    }
  `,
  styles: [
    `
      :host { display: block; min-width: 0; }
      .rv { box-sizing: border-box; padding: 9px 12px; border: 1px solid var(--ui-line); border-radius: 8px; background: var(--panel); display: flex; flex-direction: column; gap: 7px; max-height: 30vh; overflow-y: auto; overflow-x: hidden; min-width: 0; }
      .head { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; color: var(--ink-2); font-size: 13px; }
      .title { color: var(--ink); }
      .sub { color: var(--ink-4); font-size: 12px; }
      .files { display: flex; flex-direction: column; gap: 4px; }
      .file { display: flex; align-items: center; gap: 6px; color: var(--ink-2); font: 12px var(--font-mono); }
      .row { display: flex; align-items: center; gap: 7px; padding-left: 16px; font-size: 12px; }
      .ln { color: var(--ink-4); font: 12px var(--font-mono); font-variant-numeric: tabular-nums; }
      .field { box-sizing: border-box; flex: 1 1 0; min-width: 0; height: 26px; padding: 0 8px; border: 1px solid var(--hair); border-radius: 5px; background: var(--panel-2); color: var(--ink); font: 13px var(--font-ui); cursor: text; }
      .field:focus { outline: none; border-color: var(--accent); }
      .rm { box-sizing: border-box; display: flex; align-items: center; justify-content: center; width: 17px; height: 17px; padding: 3px; border: 0; border-radius: 4px; background: transparent; color: var(--ink-3); cursor: pointer; }
      .rm:hover { background: var(--panel-3); color: var(--ink); }
      .acts { display: flex; gap: 8px; }
    `,
  ],
})
export class OrreryReviewCardComponent {
  readonly review = input<ChatReview | null>(null);
  /** A row's text was edited. */
  readonly edit = output<{ id: string; text: string }>();
  /** A row was removed from the queue. */
  readonly remove = output<string>();
  /** The overall note was edited. */
  readonly noteChange = output<string>();
  /** `Send review to <agent>`, with the overall note as typed. */
  readonly send = output<string>();
  readonly discard = output<void>();

  protected readonly shown = computed(() => this.review()?.files.some((f) => f.rows.length > 0) ?? false);
  protected readonly title = computed(() => reviewTitle(this.review()?.files ?? []));
}
