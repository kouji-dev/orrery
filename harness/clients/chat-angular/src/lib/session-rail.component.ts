/**
 * `orrery-session-rail`: the session's side panel (the prototype's
 * `<aside aria-label="Session">`) — the plan and its todos, the live changes,
 * the agents, the context meter and where else the session is open. It reads
 * the same [`ChatState`] the chat draws from; put it inside `orrery-chat` (it
 * is projected beside the transcript) or anywhere else.
 */

import { ChangeDetectionStrategy, Component, computed, input, output } from "@angular/core";
import { KjProgressBarComponent } from "@kouji-ui/components";

import type { ChatState } from "./chat-state";
import { type RailModel, rail } from "./rail";
import { type ChatTheme, TOKENS_CSS, hostTheme } from "./theme";

const EMPTY: RailModel = {
  todos: [],
  done: 0,
  changes: [],
  changesTotal: { files: 0, add: 0, del: 0 },
  changesNote: null,
  pr: null,
  streamed: false,
  setup: null,
  agents: [],
  context: null,
  tokens: null,
  cost: null,
  model: null,
  live: false,
};

@Component({
  selector: "orrery-session-rail",
  standalone: true,
  imports: [KjProgressBarComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "complementary", "aria-label": "Session", "[attr.data-theme]": "hostTheme(theme())" },
  template: `
    @let r = model();
    @if (r.setup; as su) {
      <section aria-label="Setting up" class="setup" [attr.data-state]="su.state" [attr.data-phase]="su.phase">
        <div class="head"><h2>Setting up</h2>
          @if (su.busy) {
            <span class="live"><span class="dot"></span>{{ su.label }}</span>
          } @else {
            <span class="count sstate">{{ su.label }}</span>
          }
        </div>
        @if (su.busy) {
          <kj-progress-bar kjSize="xs" kjAriaLabel="Setting up the session" />
        }
        @if (su.steps.length > 0 || su.lines.length > 0) {
          <ul class="steps">
            @for (st of su.steps; track $index) {
              <li [class.bad]="!st.ok"><span class="g">{{ st.ok ? "✓" : "✗" }}</span><span class="cmd">{{ st.cmd }}</span>@if (!st.ok) {<span class="exit">exit {{ st.exitCode }}</span>}</li>
            }
            @for (l of su.lines; track $index) {
              <li class="line"><span class="cmd">{{ l }}</span></li>
            }
          </ul>
        }
        @if (su.brief) {
          <p class="brief">{{ su.brief }}</p>
        }
        @if (su.error) {
          <p class="error" role="alert">{{ su.error }}</p>
        }
      </section>
    }
    <section aria-label="Plan">
      <div class="head"><h2>Plan</h2><span class="count">{{ r.todos.length > 0 ? r.done + " of " + r.todos.length : "" }}</span></div>
      @if (r.todos.length > 0) {
        <kj-progress-bar kjSize="xs" [kjValue]="r.done" [kjMax]="r.todos.length" kjAriaLabel="Plan progress" />
        <ul class="todos">
          @for (t of r.todos; track $index) {
            <li [attr.data-status]="t.status"><span class="g">{{ t.glyph }}</span>{{ t.label }}</li>
          }
        </ul>
      } @else {
        <p class="empty">No plan yet. It shows here when the agent writes one.</p>
      }
    </section>
    <section aria-label="Live changes">
      <div class="head"><h2>Live changes · {{ r.changes.length }} file{{ r.changes.length === 1 ? "" : "s" }}</h2>
        @if (r.changesNote; as n) {
          @if (n.tone === "ok") {
            @if (r.pr?.url; as url) {
              <a class="live ok" [href]="url" target="_blank" rel="noopener">{{ n.text }}</a>
            } @else {
              <span class="live ok">{{ n.text }}</span>
            }
          } @else {
            <span class="live"><span class="dot"></span>{{ n.text }}</span>
          }
        } @else if (r.live) {
          <span class="live"><span class="dot"></span>live</span>
        }
      </div>
      @if (r.changes.length > 0) {
        <div class="totals"><span class="add">+{{ r.changesTotal.add }}</span>@if (r.changesTotal.del > 0) {<span class="del">−{{ r.changesTotal.del }}</span>}</div>
      }
      @for (c of r.changes; track c.path) {
        <button type="button" class="change" [attr.data-kind]="c.kind" [attr.aria-label]="'Open the diff of ' + c.path" (click)="open(c.path)">
          <span class="o-state" [attr.data-state]="letter(c.kind)" [attr.title]="c.kind">{{ letter(c.kind) }}</span><span class="path" [title]="c.path">{{ c.path }}</span>
          @if (c.binary) {
            <span class="bin">binary</span>
          } @else {
            <span class="add">+{{ c.add }}</span><span class="del">@if (c.del > 0) {−{{ c.del }}}</span>
          }
        </button>
      } @empty {
        <p class="empty">No changes yet.</p>
      }
      <p class="note">Streamed from the session's worktree as the agent edits. Leaves by git, per the permissions.</p>
    </section>
    <section aria-label="Agents">
      <div class="head"><h2>Agents</h2></div>
      @for (a of r.agents; track a.name) {
        <div class="agent" [class.child]="a.child" [attr.data-state]="a.state">
          @if (a.child) {<span class="tree" aria-hidden="true">└</span>}
          <span class="state-dot" aria-hidden="true"></span>
          <span class="aname">{{ a.name }}</span>
          <span class="astate">{{ a.child ? a.state : (r.model ?? a.state) }}</span>
        </div>
      }
    </section>
    <section aria-label="Context">
      <div class="head"><h2>Context</h2><span class="count">{{ r.context ? r.context.pct + "%" : "—" }}</span></div>
      <kj-progress-bar kjSize="xs" [kjValue]="r.context?.pct ?? 0" [kjMax]="100" [kjVariant]="(r.context?.pct ?? 0) >= 85 ? 'warning' : 'primary'" kjAriaLabel="Context window used" />
      <div class="facts"><span>{{ r.tokens ?? "0" }} tok</span><span>{{ r.cost ?? "" }}</span></div>
    </section>
    @if (openIn().length > 0) {
      <section aria-label="Open in">
        <div class="head"><h2>Open in</h2></div>
        <div class="chips">
          @for (o of openIn(); track o; let last = $last) {
            <span class="chip" [class.here]="last">{{ o }}</span>
          }
        </div>
      </section>
    }
  `,
  styles: [
    TOKENS_CSS,
    `
      :host { display: flex; flex-direction: column; width: 300px; flex-shrink: 0; border-left: 1px solid var(--hair); background: var(--panel); overflow: auto; }
      section { padding: 14px 16px; display: flex; flex-direction: column; gap: 8px; border-bottom: 1px solid var(--hair); }
      section:last-child { border-bottom: 0; }
      .head { display: flex; align-items: center; gap: 6px; }
      h2 { margin: 0; font-size: 10.5px; font-weight: 400; letter-spacing: 1.26px; text-transform: uppercase; color: var(--ink-4); }
      .count { margin-left: auto; font: 12px var(--font-mono); color: var(--ink-3); }
      ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
      .todos li { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--ink-2); }
      .todos li[data-status="done"] { color: var(--ink-3); }
      .todos .g { width: 14px; font: 12px var(--font-mono); color: var(--ink-4); }
      .todos li[data-status="done"] .g { color: var(--sem-add); }
      .todos li[data-status="running"] .g { color: var(--sem-live); }
      .todos li[data-status="failed"] .g { color: var(--sem-del); }
      .empty, .note { margin: 0; font-size: 12px; color: var(--ink-4); }
      .live { margin-left: auto; display: inline-flex; align-items: center; gap: 5px; font: 11px var(--font-mono); color: var(--sem-live); }
      .live .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--sem-live); animation: oc-pulse 1.4s ease-in-out infinite; }
      .change { display: flex; align-items: center; gap: 7px; width: 100%; padding: 1px 0; border: 0; background: transparent; color: inherit; text-align: left; font: 12px var(--font-mono); cursor: pointer; border-radius: 4px; }
      .change:hover .path, .change:focus-visible .path { color: var(--ink); text-decoration: underline; }
      .change:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
      .bin { margin-left: auto; color: var(--ink-4); }
      .totals { display: flex; gap: 6px; font: 12px var(--font-mono); }
      .totals .add { margin-left: 0; }
      a.live { text-decoration: none; }
      .live.ok { color: var(--sem-add); }
      .setup .sstate { font-size: 11px; }
      .setup[data-state="err"] .sstate { color: var(--sem-del); }
      .setup[data-state="ok"] .sstate { color: var(--sem-add); }
      .steps li { display: flex; align-items: center; gap: 6px; font: 12px var(--font-mono); color: var(--ink-3); min-width: 0; }
      .steps .g { width: 12px; color: var(--sem-add); flex-shrink: 0; }
      .steps li.bad .g, .steps .exit { color: var(--sem-del); }
      .steps .exit { margin-left: auto; flex-shrink: 0; }
      .steps .cmd { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .steps li.line { color: var(--ink-4); }
      .brief { margin: 0; font-size: 12px; color: var(--sem-attn); }
      .error { margin: 0; font-size: 12px; color: var(--sem-del); }
      .path { color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .add { margin-left: auto; color: var(--code-add-ink); }
      .del { color: var(--code-del-ink); }
      .agent { display: flex; align-items: center; gap: 8px; font-size: 13px; }
      .agent.child { padding-left: 16px; color: var(--ink-3); }
      .tree { color: var(--ink-4); }
      .state-dot { width: 8px; height: 8px; box-sizing: border-box; border-radius: 50%; border: 1.5px solid var(--ink-4); flex-shrink: 0; }
      .agent[data-state="thinking"] .state-dot, .agent[data-state="executing"] .state-dot, .agent[data-state="running"] .state-dot, .agent[data-state="loading"] .state-dot { background: var(--sem-live); border-color: var(--sem-live); animation: oc-pulse 1.4s ease-in-out infinite; }
      .agent[data-state="waiting"] .state-dot { background: var(--sem-attn); border-color: var(--sem-attn); }
      .agent[data-state="failed"] .state-dot, .agent[data-state="error"] .state-dot { background: var(--sem-del); border-color: var(--sem-del); }
      .agent[data-state="done"] .state-dot { border-color: var(--sem-add); }
      .aname { font-weight: 500; }
      .child .aname { font-weight: 400; }
      .astate { margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4); }
      .facts { display: flex; justify-content: space-between; font: 12px var(--font-mono); color: var(--ink-3); }
      .chips { display: flex; flex-wrap: wrap; gap: 6px; }
      .chip { padding: 2px 7px; border-radius: var(--r-pill); border: 1px solid var(--hair); background: var(--panel-2); color: var(--ink-2); font-size: 12px; }
      .chip.here { border-color: color-mix(in oklch, var(--accent), transparent 55%); background: color-mix(in oklch, var(--accent), transparent 88%); color: var(--accent-ink); }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
    `,
  ],
})
export class OrrerySessionRailComponent {
  /** The chat's state (`orrery-chat`'s `ready` output, or one the host made). */
  readonly state = input<ChatState | null>(null);
  /** Where else the session is open, the last being this screen: `["cloud-orrery-1 · tmux", "this browser"]`. */
  readonly openIn = input<readonly string[]>([]);
  readonly theme = input<ChatTheme>("inherit");
  protected readonly hostTheme = hostTheme;
  /** The VCS letter a changed file shows (`.o-state` in @orrery/styles): A, M or D. */
  protected letter(kind: "added" | "modified" | "deleted"): "A" | "M" | "D" {
    return kind === "added" ? "A" : kind === "deleted" ? "D" : "M";
  }
  /**
   * The machine the session runs on, for "streaming from …"; `null` for
   * none (a local session). Unset, it is read off `openIn` (its first entry,
   * before ` · `) when that names somewhere besides this screen.
   */
  readonly machine = input<string | null | undefined>(undefined);
  /** A file in "Live changes" was clicked: its path. The rail has already asked the chat to open its diff. */
  readonly openChange = output<string>();

  protected readonly machineName = computed((): string | null => {
    const m = this.machine();
    if (m !== undefined) return m;
    const o = this.openIn();
    return o.length >= 2 ? (o[0]!.split(" · ")[0] ?? null) : null;
  });

  protected readonly model = computed((): RailModel => {
    const s = this.state();
    return s ? rail(s.state(), { machine: this.machineName(), setup: s.setup() }) : EMPTY;
  });

  protected open(path: string): void {
    this.state()?.revealFile(path);
    this.openChange.emit(path);
  }
}
