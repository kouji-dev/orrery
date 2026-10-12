/**
 * `orrery-transcript-item`: one item of the transcript, as the design draws
 * it — a message (Tier 1 `message`), the reasoning fold, a tool card, the
 * edited files with their diff, an event line, the consent card, the working
 * line with the mark, a surface, or a node the host left in the thread.
 */

import { ChangeDetectionStrategy, Component, computed, input, output } from "@angular/core";
import type { UiDoc } from "@orrery/protocol";
import type { AnimDef } from "@orrery/protocol";

import type { ConsentAnswer } from "./connection";
import { OrreryConsentComponent } from "./consent.component";
import { OrreryMarkComponent } from "./mark.component";
import { OrreryMarkdownComponent } from "./markdown.component";
import { OrrerySurfaceComponent } from "./surface.component";
import type { TranscriptItem } from "./transcript";
import { OrreryUiNodeComponent, type UiAction } from "./ui-node.component";

@Component({
  selector: "orrery-transcript-item",
  standalone: true,
  imports: [OrreryConsentComponent, OrreryMarkComponent, OrreryMarkdownComponent, OrrerySurfaceComponent, OrreryUiNodeComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[attr.data-kind]": "item().kind" },
  template: `
    @let it = item();
    @switch (it.kind) {
      @case ("meta") {
        <div class="meta">{{ it.text }}</div>
      }
      @case ("user") {
        <article class="msg user" aria-label="You">
          <div class="who"><span class="name">you</span>@if (it.via) {<span class="via">{{ it.via }}</span>}</div>
          <div class="bubble">{{ it.text }}</div>
        </article>
      }
      @case ("asst") {
        <article class="msg asst" aria-label="Assistant">
          <div class="who"><span class="badge" aria-hidden="true">✳</span><span class="name">{{ agentLabel() }}</span>@if (it.cancelled) {<span class="via">stopped</span>}</div>
          <div class="bubble"><orrery-markdown [source]="it.markdown" [streaming]="it.streaming" /></div>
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
              }
            </div>
          }
        </section>
      }
      @case ("edits") {
        <section class="card" aria-label="Edited files">
          <button type="button" class="card-head" [attr.aria-expanded]="it.open" (click)="toggle.emit(it.key)">
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5" /></svg>
            <span class="title">{{ it.title }}</span>
            <span class="add">+{{ it.add }}</span><span class="del">−{{ it.del }}</span>
            <span class="open-changes">{{ it.open ? "hide changes" : "open changes →" }}</span>
            <span class="chev" aria-hidden="true">{{ it.open ? "▾" : "▸" }}</span>
          </button>
          <div class="rows">
            @for (f of it.files; track f.name) {
              <div class="file"><span class="dot"></span><span class="fname">{{ f.name }}</span><span class="add">+{{ f.add }}</span><span class="del">@if (f.del > 0) {−{{ f.del }}}</span></div>
            }
          </div>
          @if (it.open) {
            <div class="diff">
              @for (d of it.diff; track $index) {
                <div class="dl" [attr.data-kind]="d.kind"><span class="n">{{ d.n }}</span><span class="s">{{ d.sign === "@" ? "" : d.sign }}</span><span class="t">{{ d.text }}</span></div>
              }
            </div>
          }
        </section>
      }
      @case ("event") {
        <div class="event" [attr.data-tone]="it.tone">
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h4m6 0h4M9 12a3 3 0 106 0 3 3 0 00-6 0z" /></svg>
          <span>{{ it.text }}</span>
        </div>
      }
      @case ("consent") {
        <orrery-consent [item]="it" [keys]="consentKeys()" (answer)="answer.emit($event)" />
      }
      @case ("working") {
        <div class="working" role="status" aria-live="polite">
          <orrery-mark [def]="markDef()" [state]="it.state" [theme]="animTheme()" [size]="16" [mono]="mono()" label="Working" />
          <span>working · {{ it.text }}</span><span class="cursor" aria-hidden="true">▋</span>
        </div>
      }
      @case ("surface") {
        <orrery-surface [surface]="it.surface" (intent)="intent.emit($event)" />
      }
      @case ("node") {
        @if (doc(); as d) {
          <orrery-ui-node [doc]="d" [id]="it.id" (act)="act.emit($event)" (intent)="intent.emit($event)" />
        }
      }
    }
  `,
  styles: [
    `
      :host { display: block; }
      .meta { padding: 8px 0 2px; text-align: center; font: 12px var(--oc-font-mono); color: var(--oc-ink-4); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .msg { display: flex; flex-direction: column; gap: 3px; margin: 0; }
      .who { display: flex; align-items: center; gap: 7px; font: 12px var(--oc-font-mono); color: var(--oc-ink-4); }
      .who .name { color: var(--oc-ink-3); }
      .who .via { margin-left: auto; }
      .badge { width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--oc-tool), transparent 84%); border: 1px solid color-mix(in oklch, var(--oc-tool), transparent 64%); color: var(--oc-tool); font-size: 8.7px; line-height: 8.7px; }
      .bubble { padding: 8px 11px; border-radius: var(--oc-r-md); line-height: 21.7px; overflow-wrap: anywhere; }
      .user .bubble { background: var(--oc-panel-2); border: 1px solid var(--oc-hair-2); white-space: pre-wrap; }
      .asst .bubble { background: var(--oc-panel); border: 1px solid var(--oc-hair); }
      .reason { display: flex; flex-direction: column; gap: 6px; }
      .fold { align-self: flex-start; display: inline-flex; align-items: center; gap: 6px; padding: 2px 0; border: 0; background: transparent; color: var(--oc-ink-3); font: 12px var(--oc-font-mono); cursor: pointer; }
      .fold:focus-visible, .card-head:focus-visible { outline: none; box-shadow: 0 0 0 3px color-mix(in oklch, var(--oc-accent), transparent 84%); border-radius: var(--oc-r-sm); }
      .reason-text { padding: 2px 0 2px 12px; border-left: 2px solid var(--oc-hair); color: var(--oc-ink-3); font-size: 13px; line-height: 22.1px; white-space: pre-wrap; }
      .card { background: var(--oc-panel); border: 1px solid var(--oc-hair); border-radius: var(--oc-r-md); overflow: hidden; }
      .card-head { width: 100%; display: flex; align-items: center; gap: 8px; padding: 7px 11px; border: 0; background: transparent; color: var(--oc-ink-2); font: 13px var(--oc-font-ui); cursor: pointer; text-align: left; }
      .card-head svg { flex-shrink: 0; }
      .title { font-weight: 500; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .meta-r { margin-left: auto; font: 12px var(--oc-font-mono); color: var(--oc-ink-4); }
      .chev { font: 12px var(--oc-font-mono); color: var(--oc-ink-4); }
      .rows { border-top: 1px solid var(--oc-hair); padding: 4px 0; }
      .tool { display: grid; grid-template-columns: 18px 56px minmax(0, 1fr) auto; align-items: center; gap: 8px; padding: 3px 11px; font: 12px var(--oc-font-mono); }
      .tool .g { color: var(--oc-add); }
      .tool[data-tone="live"] .g { color: var(--oc-live); }
      .tool[data-tone="err"] .g { color: var(--oc-del); }
      .tool[data-tone="muted"] .g { color: var(--oc-ink-4); }
      .pulse { animation: oc-pulse 1.4s ease-in-out infinite; }
      .tool .label { color: var(--oc-ink-3); overflow: hidden; text-overflow: ellipsis; }
      .tool .cmd { color: var(--oc-ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .tool .m { color: var(--oc-ink-4); max-width: 22ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .add { font: 12px var(--oc-font-mono); color: var(--oc-code-add-ink); }
      .del { font: 12px var(--oc-font-mono); color: var(--oc-code-del-ink); }
      .open-changes { margin-left: auto; color: var(--oc-accent-ink); font-size: 12px; }
      .file { display: flex; align-items: center; gap: 8px; padding: 3px 11px; font: 12px var(--oc-font-mono); }
      .file .dot { width: 5px; height: 5px; border-radius: 50%; background: var(--oc-change); flex-shrink: 0; }
      .file .fname { color: var(--oc-ink-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .file .add { margin-left: auto; }
      .diff { border-top: 1px solid var(--oc-hair); background: var(--oc-code-bg); padding: 6px 0; font: 12px/18px var(--oc-font-mono); overflow-x: auto; }
      .dl { display: grid; grid-template-columns: 34px 14px minmax(0, 1fr); padding: 0 11px; }
      .dl .n { color: var(--oc-ink-4); }
      .dl .t { white-space: pre; }
      .dl[data-kind="add"] { background: color-mix(in oklch, var(--oc-add), transparent 88%); color: var(--oc-code-add-ink); }
      .dl[data-kind="remove"] { background: color-mix(in oklch, var(--oc-del), transparent 88%); color: var(--oc-code-del-ink); }
      .dl[data-kind="hunk"] { color: var(--oc-ink-3); }
      .event { display: flex; align-items: center; gap: 7px; padding: 2px 0; font: 12px var(--oc-font-mono); color: var(--oc-ink-3); }
      .event[data-tone="ok"] { color: var(--oc-add); }
      .event[data-tone="err"] { color: var(--oc-del); }
      .event[data-tone="warn"] { color: var(--oc-attn); }
      .event svg { flex-shrink: 0; }
      .working { display: flex; align-items: center; gap: 8px; font: 12px var(--oc-font-mono); color: var(--oc-ink-3); }
      .cursor { color: var(--oc-accent-ink); animation: oc-blink 1s steps(1) infinite; }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
      @keyframes oc-blink { 50% { opacity: 0 } }
      @media (max-width: 480px) { .tool { grid-template-columns: 18px minmax(0, 1fr) auto; } .tool .label { display: none; } .open-changes { display: none; } }
    `,
  ],
})
export class OrreryTranscriptItemComponent {
  readonly item = input.required<TranscriptItem>();
  readonly doc = input<UiDoc | undefined>(undefined);
  readonly markDef = input<AnimDef | undefined>(undefined);
  readonly animTheme = input("graphite");
  readonly mono = input(false);
  /** Who answers: `claude · sonnet-4.6`, from the footer's model. */
  readonly agent = input<string | null>(null);
  readonly consentKeys = input(true);

  readonly toggle = output<string>();
  readonly answer = output<{ prompt: string; answer: ConsentAnswer }>();
  readonly intent = output<{ surface: string; value: unknown }>();
  readonly act = output<UiAction>();

  protected readonly agentLabel = computed(() => this.agent() ?? "assistant");
}
