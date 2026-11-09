/**
 * A session read from Orrery Cloud while its machine is offline (platform
 * decision 0013 §7, plan 12 step 2): the kept log, drawn with the chat's own
 * transcript items, read-only. Above it, what the person needs to know and can
 * do: since when the node is away, what it had not pushed yet, and "Move to
 * cloud", which asks for `session.handoff` (decision 0014) through `handoff`.
 *
 * Designs: CloudApp-00-Prototype (the offline session), App-00-Agent-mode
 * (an offline session in Agent mode), PhoneApp-00-Prototype.
 */

import { ChangeDetectionStrategy, Component, computed, input, output } from "@angular/core";
import { KjButtonComponent, KjOptionComponent, KjSelectComponent } from "@kouji-ui/components";
import { type KeptEntry, keptTranscript } from "@getorrery/client";
import { OrrIconComponent } from "@getorrery/ui";

import type { ChatVariant } from "./transcript-item.component";
import { OrreryTranscriptItemComponent } from "./transcript-item.component";
import type { ToolRow, TranscriptItem } from "./transcript";

/** The request "Move to cloud" asks for (decision 0014): the handoff names the session and where to. */
export const HANDOFF_REQUEST = "session.handoff";

/** What a kept log reads as, in the live transcript's items: the person, the answer, reasoning, tool calls. */
export function keptItems(entries: readonly KeptEntry[]): TranscriptItem[] {
  const out: TranscriptItem[] = [];
  let tools: Extract<TranscriptItem, { kind: "tools" }> | null = null;
  for (const k of keptTranscript(entries)) {
    if (k.role !== "tool") tools = null;
    switch (k.role) {
      case "user":
        out.push({ kind: "user", key: k.key, turn: k.key, text: k.text, via: null, steer: false });
        break;
      case "assistant":
        out.push({ kind: "asst", key: k.key, turn: k.key, markdown: k.text, streaming: false, cancelled: false });
        break;
      case "thinking":
        out.push({ kind: "reason", key: k.key, label: "Thought", text: k.text, open: false, streaming: false });
        break;
      case "tool": {
        if (!tools) {
          tools = { kind: "tools", key: k.key, title: "", meta: "", rows: [], open: false };
          out.push(tools);
        }
        const row: ToolRow = {
          note: null,
          // A kept session draws its rows only: nothing is attached under them.
          site: null,
          id: k.call,
          glyph: k.ok === null ? "·" : k.ok ? "✓" : "✗",
          tone: k.ok === null ? "muted" : k.ok ? "ok" : "err",
          label: k.name,
          cmd: "",
          meta: k.ok === null ? "no result kept" : "",
          running: false,
          result: "",
        };
        tools.rows.push(row);
        tools.title = `${tools.rows.length} tool call${tools.rows.length === 1 ? "" : "s"}`;
        break;
      }
    }
  }
  return out;
}

/** `14:02`, or `Oct 17, 14:02` when not today. */
function when(at: number): string {
  const d = new Date(at * 1000);
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return d.toDateString() === new Date().toDateString() ? time : `${d.toLocaleDateString(undefined, { month: "short", day: "numeric" })}, ${time}`;
}

@Component({
  selector: "orrery-kept-session",
  standalone: true,
  imports: [KjButtonComponent, KjOptionComponent, KjSelectComponent, OrrIconComponent, OrreryTranscriptItemComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "kept", role: "region", "aria-label": "Session kept in Orrery Cloud" },
  template: `
    <div class="kept-bar" role="status">
      <orr-icon name="cloud" [size]="14" />
      <span class="kept-line">
        <strong>{{ offlineLine() }}</strong>
        @if (unsynced(); as n) { <span class="kept-sep">·</span><span class="kept-unsynced">{{ n }} not synced</span> }
        <span class="kept-sep">·</span><span class="kept-ro">read-only, kept in Orrery Cloud</span>
        @if (status(); as s) { <span class="kept-sep">·</span><span class="kept-moving">{{ s }}</span> }
      </span>
      @if (canContinue()) {
        <kj-button class="kept-continue" kjVariant="outline" kjSize="sm" [kjAriaLabel]="'Start its machine and continue the session there'" [kjDisabled]="!!status()" (click)="continued.emit()">
          <orr-icon name="play" [size]="13" />Start &amp; continue
        </kj-button>
      }
      @if (targets(); as ts) {
        <!-- Move to… (platform decision 0023 §4): every online machine of the account. -->
        @if (ts.length) {
          <kj-select class="kept-move" aria-label="Move this session to another machine" placeholder="Move to…" [value]="null" (valueChange)="handoff.emit({ request: handoffRequest, to: $any($event) })">
            @for (m of ts; track m.id) {
              <kj-option [value]="m.id" [kjLabel]="m.name">{{ m.name }}</kj-option>
            }
          </kj-select>
        } @else {
          <kj-button class="kept-move" kjVariant="outline" kjSize="sm" [kjDisabled]="true" [kjAriaLabel]="'No other machine is online to move it to'">
            <orr-icon name="upload" [size]="13" />Move to…
          </kj-button>
        }
      } @else {
        <kj-button class="kept-move" kjVariant="outline" kjSize="sm" [kjAriaLabel]="'Move this session to the cloud'" [kjDisabled]="!!status()" (click)="handoff.emit({ request: handoffRequest, to: 'cloud' })">
          <orr-icon name="upload" [size]="13" />Move to cloud
        </kj-button>
      }
    </div>
    @if (note(); as n) { <p class="kept-note" data-testid="kept-note">{{ n }}</p> }
    @if (unsynced()) {
      <p class="kept-note">The last {{ unsynced() }} {{ unsynced() === 1 ? "entry is" : "entries are" }} still only on {{ machine() ?? "its machine" }}; they appear here when it is back.</p>
    }
    <div class="kept-thread" role="log" aria-label="Transcript">
      @for (it of items(); track it.key) {
        <orrery-transcript-item [item]="it" [you]="you()" [variant]="variant()" />
      } @empty {
        <p class="kept-empty">{{ loading() ? "Reading the session from Orrery Cloud…" : error() ?? "Nothing was kept for this session yet." }}</p>
      }
    </div>
    @if (error() && items().length) { <p class="kept-note kept-err" role="alert">{{ error() }}</p> }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; min-height: 0; flex: 1; }
      .kept-bar { display: flex; align-items: center; gap: 8px; padding: 8px 14px; border-bottom: 1px solid var(--line); background: var(--surface-2, var(--bg-2)); color: var(--ink-2); font-size: 12.5px; flex-wrap: wrap; }
      .kept-line { flex: 1; min-width: 0; }
      .kept-line strong { color: var(--ink-1); font-weight: 600; }
      .kept-sep { margin: 0 6px; color: var(--ink-4); }
      .kept-unsynced { color: var(--warn-ink, var(--ink-2)); }
      .kept-ro { color: var(--ink-3); }
      .kept-note { margin: 8px 14px 0; font-size: 12px; color: var(--ink-3); }
      .kept-err { color: var(--err-ink, var(--ink-2)); }
      .kept-thread { display: flex; flex-direction: column; gap: 10px; padding: 14px; overflow: auto; min-height: 0; flex: 1; }
      .kept-empty { color: var(--ink-3); font-size: 13px; }
      @media (max-width: 480px) { .kept-ro, .kept-ro + .kept-sep { display: none; } }
    `,
  ],
})
export class OrreryKeptSessionComponent {
  /** The kept log so far (`readKept`), in order. */
  readonly entries = input<readonly KeptEntry[]>([]);
  /** The machine's name. */
  readonly machine = input<string | null>(null);
  /** When Cloud last heard from it (Unix seconds). */
  readonly offlineSince = input<number | null>(null);
  /** Entries its node had not pushed when it went away. */
  readonly unsynced = input<number | null>(null);
  readonly loading = input(false);
  readonly error = input<string | null>(null);
  /** A move in progress ("Moving to cloud-1 · uploading…"); the button waits while it is set. */
  readonly status = input<string | null>(null);
  readonly you = input<string | null>(null);
  readonly variant = input<ChatVariant>("session");
  /**
   * Where it can move (decision 0023 §4): every online machine but its own. Given, "Move to…" picks
   * one (empty: none online, said so); absent, the one "Move to cloud" button.
   */
  readonly targets = input<readonly { id: string; name: string }[] | null>(null);
  /** Offer "Start & continue" (`POST /sessions/:id/continue`, decision 0023 §4). */
  readonly canContinue = input(false);
  /** A line under the bar: what to do to bring its machine back ("Start Orrery on …"). */
  readonly note = input<string | null>(null);
  /** "Move to cloud" or "Move to…": the host sends `session.handoff` (decision 0014); `to` is a machine id, or `cloud`. */
  readonly handoff = output<{ request: typeof HANDOFF_REQUEST; to: string }>();
  /** "Start & continue" was asked. */
  readonly continued = output<void>();

  protected readonly handoffRequest = HANDOFF_REQUEST;
  protected readonly items = computed(() => keptItems(this.entries()));
  protected readonly offlineLine = computed(() => {
    const at = this.offlineSince();
    return at ? `Node offline since ${when(at)}` : "Node offline";
  });
}
