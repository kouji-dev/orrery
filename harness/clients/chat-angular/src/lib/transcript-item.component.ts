/**
 * `orrery-transcript-item`: one item of the transcript, as the design draws
 * it — a message (Tier 1 `message`), the reasoning fold, a tool card, the
 * edited files with their diff, an event line, the consent card, the working
 * line with the mark, a surface, or a node the host left in the thread.
 *
 * Two looks, one set of items: `session` is the Cloud session
 * (`design/CloudApp-00`, the phone's `PhoneApp-00`): tool and edit cards,
 * the consent card with its attention head. `agent` is Agent mode
 * (`design/App-00`): a head line over each bubble, one 19 px row per tool
 * call, the edits card with its file chips, the flat consent card. Both
 * carry the per-message actions (Copy; Edit and resend on what you wrote;
 * Retry on an answer) and draw diffs with `orr-diff` (syntax, `--well`).
 */

import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input, output } from "@angular/core";
import type { UiDoc } from "@getorrery/protocol";
import type { AnimDef } from "@getorrery/protocol";
import { OrrDiffComponent } from "@getorrery/ui";

import type { ConsentAnswer } from "./connection";
import { OrreryAttachedComponent } from "./attached.component";
import { OrreryConsentComponent } from "./consent.component";
import { OrreryMarkComponent } from "./mark.component";
import { OrreryMarkdownComponent } from "./markdown.component";
import { OrrerySurfaceComponent } from "./surface.component";
import type { FileChange, TranscriptItem } from "./transcript";
import { OrreryUiNodeComponent, type UiAction } from "./ui-node.component";

/** Which design the chat draws (`orrery-chat`'s `variant`). */
export type ChatVariant = "agent" | "session" | "phone";

/** A per-message action: Copy, Edit and resend (a message you wrote), Retry (an answer). */
export interface MessageAction {
  action: "copy" | "edit" | "retry";
  /** The turn the message belongs to. */
  turn: string;
  /** The message's text: what is copied, put back in the composer, or sent again. */
  text: string;
}

/** The chips under an edits card (App-00): the first four files, then `show all N`. */
export const EDIT_CHIPS = 4;

@Component({
  selector: "orrery-transcript-item",
  standalone: true,
  imports: [OrreryAttachedComponent, OrreryConsentComponent, OrreryMarkComponent, OrreryMarkdownComponent, OrrerySurfaceComponent, OrreryUiNodeComponent, OrrDiffComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-kind]": "item().kind", "[attr.data-variant]": "variant()" },
  template: `
    @let it = item();
    @switch (it.kind) {
      @case ("meta") {
        <div class="meta">{{ it.text }}</div>
      }
      @case ("user") {
        <article class="msg user o-turn o-turn--user" aria-label="You">
          <div class="o-turn__line">
            <div class="o-turn__main">
          @if (it.text) {<div class="bubble o-bubble o-bubble--user">{{ it.text }}</div>}
          @if (it.files?.length) {
            <div class="o-attachments o-attachments--sent" aria-label="Attached files">
              @for (f of it.files; track $index) {<span class="o-filechip" [title]="f">{{ f }}</span>}
            </div>
          }
          <div class="who o-who">
            @if (it.via) {<span class="via o-who__via">{{ it.via }}</span>}
            <span class="o-who__acts">
              <button type="button" class="o-who__act" aria-label="Copy" title="Copy" (click)="act2('copy', it.turn, it.text)">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h10v10H9zM5 15V5h10" /></svg>
              </button>
              <button type="button" class="o-who__act" aria-label="Edit and resend" title="Edit and resend — puts this message back in the composer" (click)="act2('edit', it.turn, it.text)">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16M4 16l9-9 3 3-9 9H4v-3zM13 7l3 3" /></svg>
              </button>
            </span>
          </div>
            </div>
            <span class="o-avatar o-avatar--sm o-turn__avatar" role="img" [attr.aria-label]="you() || 'You'" [title]="you() || 'You'">
              @if (youInitial(); as i) {{{ i }}} @else {<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="8" r="4" /><path d="M4 21c1.5-4 4.5-6 8-6s6.5 2 8 6" /></svg>}
            </span>
          </div>
        </article>
      }
      @case ("asst") {
        <article class="msg asst o-turn" aria-label="Assistant">
          <div class="who o-who">
            <span class="badge" aria-hidden="true">✳</span>
            @if (!agentLook()) {<span class="name">{{ agentLabel() }}</span>}
            @if (it.cancelled) {<span class="via o-who__via">stopped</span>}
            <span class="o-who__acts">
              <button type="button" class="o-who__act" aria-label="Copy" title="Copy" (click)="act2('copy', it.turn, it.markdown)">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h10v10H9zM5 15V5h10" /></svg>
              </button>
              @if (prompt()) {
                <button type="button" class="o-who__act" aria-label="Retry" title="Retry — sends this turn's message again" (click)="act2('retry', it.turn, prompt()!)">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 11a8 8 0 0114-5l2 2M20 13a8 8 0 01-14 5l-2-2M18 4v4h-4M6 20v-4h4" /></svg>
                </button>
              }
            </span>
          </div>
          <div class="bubble o-bubble"><orrery-markdown [source]="it.markdown" [streaming]="it.streaming" /></div>
          @if (doc() && it.site) {
            <orrery-attached [doc]="doc()!" place="after.message" [site]="it.site" (act)="act.emit($event)" />
          }
        </article>
      }
      @case ("reason") {
        <div class="reason">
          <button type="button" class="fold" [attr.aria-expanded]="it.open" (click)="toggle.emit(it.key)"><span aria-hidden="true">{{ it.open ? "▾" : "▸" }}</span>{{ it.label }}</button>
          @if (it.open) {
            <div class="reason-text">{{ it.text }}</div>
          }
        </div>
      }
      @case ("tools") {
        @if (agentLook()) {
          <!-- App-00: one 19 px row per call (orr-tool-call compact) -->
          <div class="rowlist" aria-label="Tool calls" role="group">
            @for (r of it.rows; track r.id) {
              <div class="o-tool o-tool--row" [attr.data-open]="openRows().has(r.id) || null">
                <button type="button" class="o-tool__head tool" [attr.aria-expanded]="openRows().has(r.id)" (click)="toggle.emit(it.key + '#' + r.id)">
                  <span class="o-tool__dot" [attr.data-state]="r.tone === 'err' ? 'error' : r.running ? 'running' : 'ok'" aria-hidden="true"></span>
                  <span class="o-tool__name label">{{ r.label }}</span>
                  <code class="o-tool__arg cmd" [title]="r.cmd">{{ r.cmd }}</code>
                  <span class="o-tool__meta m">{{ r.meta }}</span>
                  <svg class="o-tool__chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
                </button>
                @if (openRows().has(r.id) && r.result) {
                  <div class="o-tool__body">{{ r.result }}</div>
                }
                @if (openRows().has(r.id) && r.note) {
                  <div class="o-tool__body">{{ r.note }}</div>
                }
                @if (doc() && r.site) {
                  <orrery-attached [doc]="doc()!" place="after.tool" [site]="r.site" (act)="act.emit($event)" />
                }
              </div>
            }
          </div>
        } @else {
          <section class="card" aria-label="Tool calls">
            <button type="button" class="card-head" [attr.aria-expanded]="it.open" (click)="toggle.emit(it.key)">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16v14H4zM7 9l3 3-3 3M12 15h5" /></svg>
              <span class="title">{{ it.title }}</span>
              <span class="meta-r">{{ it.meta }}</span>
              <span class="chev" aria-hidden="true">{{ it.open ? "▾" : "▸" }}</span>
            </button>
            @if (it.open) {
              <div class="rows">
                @for (r of it.rows; track r.id) {
                  <div class="tool" [attr.data-tone]="r.tone">
                    <span class="g" [class.pulse]="r.running">{{ r.glyph }}</span>
                    <span class="label">{{ r.label }}</span>
                    <span class="cmd" [title]="r.cmd">{{ r.cmd }}</span>
                    <span class="m">{{ r.meta }}</span>
                  </div>
                  @if (doc() && r.site) {
                    <orrery-attached [doc]="doc()!" place="after.tool" [site]="r.site" (act)="act.emit($event)" />
                  }
                }
              </div>
            } @else if (doc()) {
              <!-- folded: what is attached under its rows still shows, under the head -->
              @for (r of it.rows; track r.id) {
                @if (r.site) {
                  <orrery-attached [doc]="doc()!" place="after.tool" [site]="r.site" (act)="act.emit($event)" />
                }
              }
            }
          </section>
        }
      }
      @case ("edits") {
        @if (agentLook()) {
          <!-- App-00: the 31 px head opens the changes; the chips open one file -->
          <section class="o-edits" aria-label="Edited files">
            <button type="button" class="o-edits__head card-head" title="Open changes · ⌥C" [attr.aria-expanded]="changesView() ? null : it.open" (click)="openEdits(it.key, null)">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4v12M9 8H4m5 4H4M15 20V8m0 8h5m-5-4h5" /></svg>
              <span class="o-edits__title title">{{ it.title }}</span>
              <span class="o-edits__stat">+{{ it.add }} −{{ it.del }}</span>
              <span class="o-edits__open open-changes">{{ !changesView() && it.open ? "hide changes" : "open changes →" }}</span>
            </button>
            <div class="o-edits__chips">
              @for (f of chips(); track f.name) {
                <button type="button" class="o-filechip fname-chip" [title]="f.name" (click)="openEdits(it.key, f.name)">{{ base(f.name) }}<span class="o-filechip__stat">{{ stat(f) }}</span></button>
              }
              <button type="button" class="o-filechip o-filechip--more" (click)="openEdits(it.key, null)">show all {{ it.files.length }}</button>
            </div>
            @if (!changesView() && it.open) {
              <div class="o-edits__diff">
                @for (f of it.files; track f.name) {
                  <orr-diff [lines]="f.lines" [file]="f.name" [keys]="false" />
                }
              </div>
            }
          </section>
        } @else {
          <section class="card" aria-label="Edited files">
            <button type="button" class="card-head" [attr.aria-expanded]="changesView() ? null : it.open" (click)="openEdits(it.key, null)">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5" /></svg>
              <span class="title">{{ it.title }}</span>
              <span class="add">+{{ it.add }}</span><span class="del">−{{ it.del }}</span>
              <span class="open-changes">{{ !changesView() && it.open ? "hide changes" : "open changes →" }}</span>
              <span class="chev" aria-hidden="true">{{ !changesView() && it.open ? "▾" : "▸" }}</span>
            </button>
            <div class="rows">
              @for (f of it.files; track f.name) {
                <button type="button" class="file" [title]="'Open ' + f.name" (click)="openEdits(it.key, f.name)"><span class="dot"></span><span class="fname">{{ f.name }}</span><span class="add">+{{ f.add }}</span><span class="del">@if (f.del > 0) {−{{ f.del }}}</span></button>
              }
            </div>
            @if (!changesView() && it.open) {
              <div class="diff">
                @for (f of it.files; track f.name) {
                  <orr-diff [lines]="f.lines" [file]="f.name" [keys]="false" />
                }
              </div>
            }
          </section>
        }
      }
      @case ("event") {
        <div class="event" [attr.data-tone]="it.tone">
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z" /></svg>
          <span>{{ it.text }}</span>
        </div>
      }
      @case ("consent") {
        <orrery-consent [item]="it" [keys]="consentKeys()" [flat]="agentLook()" [alwaysLabel]="variant() === 'phone' ? 'Always' : 'Always allow'" (answer)="answer.emit($event)" />
      }
      @case ("working") {
        @if (agentLook()) {
          <div class="o-turn o-working" role="status" aria-live="polite">
            <div class="o-who"><span class="badge" aria-hidden="true">✳</span><span class="o-who__via">working</span></div>
            <div class="o-bubble">{{ it.text }}<span class="o-bubble__cursor" aria-hidden="true">▋</span></div>
          </div>
        } @else {
          <div class="working" role="status" aria-live="polite">
            <orrery-mark [def]="markDef()" [state]="it.state" [theme]="animTheme()" [size]="16" [mono]="mono()" label="Working" />
            <span>working · {{ it.text }}</span><span class="cursor" aria-hidden="true">▋</span>
          </div>
        }
      }
      @case ("surface") {
        <orrery-surface [surface]="it.surface" (intent)="intent.emit($event)" />
      }
      @case ("segment") {
        <!-- an extension's model call or agent (decision 0076 §3): nested, labelled, folded once finished -->
        <section class="segment" [attr.data-state]="it.state" [attr.aria-label]="it.label">
          <button type="button" class="fold seg-head" [attr.aria-expanded]="it.open" (click)="toggle.emit(it.key)">
            <span aria-hidden="true">{{ it.open ? "▾" : "▸" }}</span><span class="seg-label">{{ it.label }}</span>
            @if (it.state === "running") {<span class="seg-meta">running</span>}
            @else if (it.state === "error") {<span class="seg-meta">✗ {{ it.error }}</span>}
            @else if (it.usage) {<span class="seg-meta">{{ it.usage }}</span>}
          </button>
          @if (it.open) {
            <div class="seg-body">
              @if (it.prompt) {<div class="seg-prompt">{{ it.prompt }}</div>}
              @if (it.answer) {<orrery-markdown [source]="it.answer" [streaming]="it.state === 'running'" />}
              @for (c of it.calls; track c.id) {
                <orrery-surface [surface]="c" (intent)="intent.emit($event)" />
              }
            </div>
          }
        </section>
      }
      @case ("node") {
        @if (doc(); as d) {
          <orrery-ui-node [doc]="d" [id]="it.id" [open]="it.open === true" (act)="act.emit($event)" (intent)="intent.emit($event)" (fill)="fill.emit($event)" (fold)="toggle.emit(it.key)" />
        }
      }
    }
  `,
  styles: [
    `
      :host { display: block; }
      .meta { padding: 8px 0 2px; text-align: center; font: 12px var(--font-mono); color: var(--ink-4); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      /* the session look (CloudApp-00): who line in mono, the name, the bubble */
      .msg { margin: 0; }
      :host(:not([data-variant="agent"])) .who { gap: 7px; font: 12px var(--font-mono); color: var(--ink-4); }
      :host(:not([data-variant="agent"])) .who .name { color: var(--ink-3); }
      :host(:not([data-variant="agent"])) .who .via { margin-left: auto; }
      :host(:not([data-variant="agent"])) .who .via + .o-who__acts { margin-left: 4px; }
      .badge { width: 14px; height: 14px; box-sizing: border-box; flex-shrink: 0; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.68px; line-height: 8.68px; }
      .reason { display: flex; flex-direction: column; gap: 6px; }
      .segment { display: flex; flex-direction: column; gap: 6px; margin-left: 12px; }
      .seg-label { color: var(--ink-2); }
      .segment[data-state="error"] .seg-label, .segment[data-state="error"] .seg-meta { color: var(--sem-del); }
      .seg-meta { color: var(--ink-4); }
      .seg-body { display: flex; flex-direction: column; gap: 6px; padding: 2px 0 2px 12px; border-left: 2px solid var(--hair); font-size: 13px; }
      .seg-prompt { color: var(--ink-3); white-space: pre-wrap; }
      .fold { align-self: flex-start; display: inline-flex; align-items: center; gap: 6px; padding: 2px 0; border: 0; background: transparent; color: var(--ink-3); font: 12px var(--font-mono); cursor: pointer; }
      .fold:focus-visible, .card-head:focus-visible, .file:focus-visible { outline: none; box-shadow: 0 0 0 3px color-mix(in oklch, var(--accent), transparent 84%); border-radius: var(--r-sm); }
      .reason-text { padding: 2px 0 2px 12px; border-left: 2px solid var(--hair); color: var(--ink-3); font-size: 13px; line-height: 22.1px; white-space: pre-wrap; }
      .card { background: var(--panel); border: 1px solid var(--hair); border-radius: var(--r-md); overflow: hidden; }
      .card-head:not(.o-edits__head) { width: 100%; display: flex; align-items: center; gap: 8px; padding: 7px 11px; border: 0; background: transparent; color: var(--ink-2); font: 13px var(--font-ui); cursor: pointer; text-align: left; }
      .card-head svg { flex-shrink: 0; }
      .card .title { font-weight: 500; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .meta-r { margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4); }
      .chev { font: 12px var(--font-mono); color: var(--ink-4); }
      .rows { border-top: 1px solid var(--hair); padding: 4px 0; }
      .card .tool { display: grid; grid-template-columns: 18px 56px minmax(0, 1fr) auto; align-items: center; gap: 8px; padding: 3px 11px; font: 12px var(--font-mono); }
      .card .tool .g { color: var(--sem-add); }
      .card .tool[data-tone="live"] .g { color: var(--sem-live); }
      .card .tool[data-tone="err"] .g { color: var(--sem-del); }
      .card .tool[data-tone="muted"] .g { color: var(--ink-4); }
      .pulse { animation: oc-pulse 1.4s ease-in-out infinite; }
      .card .tool .label { color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; }
      .card .tool .cmd { color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .card .tool .m { color: var(--ink-4); max-width: 22ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .add { font: 12px var(--font-mono); color: var(--code-add-ink); }
      .del { font: 12px var(--font-mono); color: var(--code-del-ink); }
      .card .open-changes { margin-left: auto; color: var(--accent-ink); font-size: 12px; }
      .file { width: 100%; display: flex; align-items: center; gap: 8px; padding: 3px 11px; border: 0; background: transparent; font: 12px var(--font-mono); text-align: left; cursor: pointer; color: inherit; }
      .file:hover .fname { color: var(--ink); }
      .file .dot { width: 5px; height: 5px; border-radius: 50%; background: var(--sem-change); flex-shrink: 0; }
      .file .fname { color: var(--ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .file .add { margin-left: auto; }
      .diff, .o-edits__diff { border-top: 1px solid var(--hair); display: flex; flex-direction: column; max-height: 420px; overflow: auto; }
      .diff orr-diff, .o-edits__diff orr-diff { overflow: visible; font-size: 12px; }
      .event { display: flex; align-items: center; gap: 7px; padding: 2px 0; font: 12px var(--font-mono); color: var(--ink-3); }
      .event[data-tone="ok"] { color: var(--sem-add); }
      .event[data-tone="err"] { color: var(--sem-del); }
      .event[data-tone="warn"] { color: var(--sem-attn); }
      .event svg { flex-shrink: 0; }
      .working { display: flex; align-items: center; gap: 8px; font: 12px var(--font-mono); color: var(--ink-3); }
      .cursor { color: var(--accent-ink); animation: oc-blink 1s steps(1) infinite; }
      .rowlist { display: flex; flex-direction: column; }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
      @keyframes oc-blink { 50% { opacity: 0 } }
      @media (max-width: 480px) { .card .tool { grid-template-columns: 18px minmax(0, 1fr) auto; } .card .tool .label { display: none; } .card .open-changes { display: none; } }
    `,
  ],
})
export class OrreryTranscriptItemComponent {
  readonly item = input.required<TranscriptItem>();
  readonly doc = input<UiDoc | undefined>(undefined);
  readonly markDef = input<AnimDef | undefined>(undefined);
  readonly animTheme = input("graphite");
  /** The person's name, for their avatar beside their messages (its initial); none: a person glyph. */
  readonly you = input<string | null>(null);
  protected readonly youInitial = computed(() => this.you()?.trim().charAt(0).toUpperCase() || null);
  readonly mono = input(false);
  /** Who answers: `claude · sonnet-4.6`, from the footer's model. */
  readonly agent = input<string | null>(null);
  readonly consentKeys = input(true);
  /** Which design: `agent` (App-00), `session` (CloudApp-00), `phone` (PhoneApp-00). */
  readonly variant = input<ChatVariant>("session");
  /** The host has a changes view: the edits card opens it (`openChanges`) instead of folding its diff open. */
  readonly changesView = input(false, { transform: booleanAttribute });
  /** The message of the turn this item is in, for Retry on an answer. */
  readonly prompt = input<string | null>(null);
  /** Tool rows a person opened (App-00 rows fold one by one). */
  readonly openRows = input<ReadonlySet<string>>(new Set());

  readonly toggle = output<string>();
  readonly answer = output<{ prompt: string; answer: ConsentAnswer }>();
  readonly intent = output<{ surface: string; value: unknown }>();
  readonly act = output<UiAction>();
  /** Text for the composer (a welcome suggestion picked). */
  readonly fill = output<string>();
  /** An edits card asked for the changes view: a file's path, or null for all of them. */
  readonly openChanges = output<string | null>();
  readonly message = output<MessageAction>();

  protected readonly agentLabel = computed(() => this.agent() ?? "assistant");
  protected readonly agentLook = computed(() => this.variant() === "agent");
  protected readonly chips = computed((): FileChange[] => {
    const it = this.item();
    return it.kind === "edits" ? it.files.slice(0, EDIT_CHIPS) : [];
  });

  protected base(path: string): string {
    return path.split("/").pop() || path;
  }

  protected stat(f: FileChange): string {
    return `+${f.add}${f.del ? ` −${f.del}` : ""}`;
  }

  protected openEdits(key: string, path: string | null): void {
    if (this.changesView()) this.openChanges.emit(path);
    else this.toggle.emit(key);
  }

  protected act2(action: MessageAction["action"], turn: string, text: string): void {
    this.message.emit({ action, turn, text });
  }
}
