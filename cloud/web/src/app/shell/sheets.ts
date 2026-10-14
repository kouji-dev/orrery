import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { KjSheetRef, SHEET_DATA } from "@kouji-ui/components";
import { type ChatState, type ConsentAnswer, OrrerySessionRailComponent, type TranscriptItem } from "@orrery/chat";
import { OrrDialogActionsDirective, OrrDotComponent, OrrIconComponent, OrrSheetShellComponent } from "@orrery/ui";

import { type DotState, dotPulses, orrDot } from "../lib/views";
import { SessionActivityComponent } from "../ui/session-activity.component";

export type ConsentItem = Extract<TranscriptItem, { kind: "consent" }>;

export interface ConsentSheetData {
  item: ConsentItem;
  /** `cloud-orrery-1 · agent main`. */
  where: string;
  answer: (prompt: string, answer: ConsentAnswer) => void;
}

/**
 * The phone's consent bottom sheet (design/PhoneApp-04, -07): the harness's
 * consent element at thumb reach — Allow once, Always, Deny — answered through
 * the session like any other client; the first answer from any screen wins
 * (platform invariant 3).
 */
@Component({
  selector: "cw-consent-sheet",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSheetShellComponent, OrrDialogActionsDirective, OrrIconComponent],
  template: `
    <orr-sheet-shell>
      <span orrDialogActions class="sheet-eyebrow"><orr-icon name="shield" color="var(--sem-attn)" /><span class="eyebrow attn">Run a command?</span></span>
      <div class="cs-what">
        <h2 class="cs-title">{{ data.item.title }}</h2>
        <span class="cs-meta">{{ data.where }}</span>
      </div>
      <div class="cs-cmd">{{ data.item.cmd }}<div class="cs-detail">{{ data.item.detail }}</div></div>
      @if (data.item.queued > 0) { <p class="cs-key">+{{ data.item.queued }} queued</p> }
      <div class="cs-answers">
        <button type="button" class="o-btn o-btn--default o-btn--tap o-btn--block" (click)="pick('allow-once')">Allow once</button>
        <button type="button" class="o-btn o-btn--outline o-btn--tap o-btn--block" (click)="pick('allow-always')">Always</button>
        <button type="button" class="o-btn o-btn--destructive o-btn--tap o-btn--block" (click)="pick('deny')">Deny</button>
      </div>
      <p class="cs-foot">Also asked on every other screen with this session open. The first answer wins.</p>
    </orr-sheet-shell>
  `,
})
export class ConsentSheetComponent {
  protected readonly data = inject(SHEET_DATA) as ConsentSheetData;
  protected readonly ref = inject(KjSheetRef, { optional: true });

  protected pick(answer: ConsentAnswer): void {
    this.data.answer(this.data.item.prompt.id, answer);
    this.ref?.close();
  }
}

export interface InfoSheetData {
  state: ChatState | null;
  openIn: string[];
  /** For the activity under the rail. */
  machine?: string;
  session?: string;
  live?: boolean;
  /** The header (design/PhoneApp-09): the session's dot and id. */
  id?: string;
  dot?: DotState;
}

/** The phone's session details (design/PhoneApp-09): the same rail as the desktop, in a sheet. */
@Component({
  selector: "cw-info-sheet",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSheetShellComponent, OrrDialogActionsDirective, OrrDotComponent, OrrerySessionRailComponent, SessionActivityComponent],
  template: `
    <orr-sheet-shell [heading]="data.id ?? 'Session'">
      @if (data.dot; as d) { <span orrDialogActions class="sheet-eyebrow"><orr-dot [state]="dot(d)" [pulse]="pulses(d)" /></span> }
      <orrery-session-rail [state]="data.state" [openIn]="data.openIn" />
      @if (data.machine && data.session) {
        <cw-session-activity [machine]="data.machine" [session]="data.session" [live]="!!data.live" />
      }
    </orr-sheet-shell>
  `,
})
export class InfoSheetComponent {
  protected readonly data = inject(SHEET_DATA) as InfoSheetData;
  protected readonly dot = orrDot;
  protected readonly pulses = dotPulses;
}
