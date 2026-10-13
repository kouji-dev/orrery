import { ChangeDetectionStrategy, Component, inject } from "@angular/core";
import { KjButtonComponent, KjSheetComponent, KjSheetRef, SHEET_DATA } from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";
import { type ChatState, type ConsentAnswer, OrrerySessionRailComponent, type TranscriptItem } from "@orrery/chat";

import type { DotState } from "../lib/views";
import { DotComponent } from "../ui/dot.component";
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
  imports: [KjSheetComponent, KjButtonComponent, KjIconDirective],
  template: `
    <kj-sheet-shell>
      <div class="sheet-body consent-sheet">
        <div class="cs-top">
          <i kjIcon="shield" class="ico-15 attn"></i>
          <span class="eyebrow attn">Run a command?</span>
          <kj-button class="push sheet-close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close" (click)="ref?.close()"><i kjIcon="x" class="ico-15"></i></kj-button>
        </div>
        <div class="col gap4">
          <h2 class="cs-title">{{ data.item.title }}</h2>
          <span class="cs-meta">{{ data.where }}</span>
        </div>
        <div class="cs-cmd mono">{{ data.item.cmd }}<div class="cs-detail">{{ data.item.detail }}</div></div>
        @if (data.item.queued > 0) { <p class="mono small faint">+{{ data.item.queued }} queued</p> }
        <div class="col gap8">
          <kj-button kjVariant="default" class="full big" (click)="pick('allow-once')">Allow once</kj-button>
          <kj-button kjVariant="outline" class="full big" (click)="pick('allow-always')">Always</kj-button>
          <kj-button kjVariant="danger-soft" class="full big" (click)="pick('deny')">Deny</kj-button>
        </div>
        <p class="small faint center">Also asked on every other screen with this session open. The first answer wins.</p>
      </div>
    </kj-sheet-shell>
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
  /** Pinned like the desktop rail (Paper's code ground). */
  theme?: "graphite" | "paper";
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
  imports: [KjSheetComponent, KjButtonComponent, KjIconDirective, OrrerySessionRailComponent, SessionActivityComponent, DotComponent],
  template: `
    <kj-sheet-shell>
      <div class="sheet-body">
        <div class="cs-top">
          @if (data.dot) { <cw-dot [state]="data.dot" /> }
          <h2 class="cs-head">{{ data.id ?? 'Session' }}</h2>
          <kj-button class="push sheet-close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close" (click)="ref?.close()"><i kjIcon="x" class="ico-15"></i></kj-button></div>
        <orrery-session-rail [theme]="data.theme ?? 'inherit'" [state]="data.state" [openIn]="data.openIn" />
        @if (data.machine && data.session) {
          <cw-session-activity [machine]="data.machine" [session]="data.session" [live]="!!data.live" />
        }
      </div>
    </kj-sheet-shell>
  `,
})
export class InfoSheetComponent {
  protected readonly data = inject(SHEET_DATA) as InfoSheetData;
  protected readonly ref = inject(KjSheetRef, { optional: true });
}
