import { ChangeDetectionStrategy, Component, computed, effect, ElementRef, inject, viewChild } from "@angular/core";
import { KjButtonComponent, KjSpinnerComponent } from "@kouji-ui/components";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { HarnessChatPanelComponent } from "../harness-chat/harness-chat-panel.component";
import { IconComponent } from "../shared/icon.component";
import { StatusDotComponent } from "../shared/status-dot.component";
import { ToolBadgeComponent } from "../shared/tool-badge.component";
import { UiStore } from "../ui/ui.store";
import { fmtDur } from "../utils";
import { TerminalComponent } from "../workspace/terminal.component";
import { type DeckCard, STATUS_LABEL } from "./deck-model";
import { AgentChangesComponent } from "./agent-changes.component";
import { DeckService } from "./deck.service";

/**
 * The deck (design App-01): the rail of agents on the left — one card per
 * agent, whatever runs it, grouped by project, blocked first — and the
 * selected one's conversation on the right: an external agent's terminal, or
 * the harness chat on its session (local or relayed, drawn the same).
 *
 * Keys come from the command registry (ADE-10): `j` / `k` walk the rail,
 * ⌥N jumps to the next card that needs you; both only while the deck shows
 * and nothing is being typed.
 */
@Component({
  selector: "app-deck",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [IconComponent, StatusDotComponent, ToolBadgeComponent, KjButtonComponent, KjSpinnerComponent, TerminalComponent, HarnessChatPanelComponent, AgentChangesComponent],
  host: { class: "deck", "data-testid": "deck" },
  template: `
    <aside class="deck-rail" aria-label="Agents">
      <div class="deck-scroll scroll-y" role="listbox" aria-label="Agent deck" #rail [attr.aria-activedescendant]="deck.selected()">
        @for (g of deck.order().groups; track g.key) {
          <div class="deck-group">
            <b class="trunc">{{ g.name }}</b><i aria-hidden="true"></i>
          </div>
          @for (c of g.cards; track c.id) {
            @let sel = c.id === deck.selected();
            <button
              type="button"
              role="option"
              class="deck-card"
              [id]="c.id"
              [attr.aria-selected]="sel"
              [attr.data-status]="c.status"
              [attr.data-source]="c.source"
              [class.sel]="sel"
              [title]="c.title ?? c.name"
              data-testid="deck-card"
              (click)="deck.select(c.id)"
              (dblclick)="deck.openInIde(c)"
            >
              <app-status-dot [status]="c.status" />
              <span class="deck-body">
                <span class="deck-top">
                  <span class="deck-name trunc">{{ c.name }}</span>
                  <span class="deck-machine" [title]="c.machine === 'local' ? 'local · this machine' : c.machine + ' · through the relay'">
                    <app-icon [name]="c.machine === 'local' ? 'cpu' : 'globe'" size="sm" />
                    @if (c.machine !== 'local') { <span class="trunc">{{ c.machine }}</span> }
                  </span>
                  <app-tool-badge [tool]="c.tool" [size]="13" />
                </span>
                <span class="deck-meta">
                  <span class="trunc">{{ c.model }}</span>
                  <span class="deck-fill"></span>
                  @if (c.setup) {
                    <span class="chip deck-setup" data-testid="deck-setup" [attr.data-failed]="c.setup === 'setup failed' ? '' : null">{{ c.setup }}</span>
                  }
                  @if (deck.totals(c); as t) {
                    @if (t.files > 0) {
                      @if (c.source === 'harness') {
                        <span class="chip tnum deck-files" data-testid="deck-files" [title]="t.files + (t.files === 1 ? ' file changed' : ' files changed')">{{ t.files }}</span>
                      }
                      <span class="add tnum">+{{ t.add }}</span><span class="del tnum">−{{ t.del }}</span>
                    }
                  }
                  <span class="tnum deck-el">{{ elapsed(c) }}</span>
                </span>
              </span>
            </button>
          }
        } @empty {
          <div class="deck-empty">
            <b>No agents yet</b>
            <span>Spawn one, or start a harness session.</span>
            <kj-button kjVariant="outline" kjSize="sm" (click)="ui.openChat()"><app-icon name="chat" size="sm" /> New harness session</kj-button>
          </div>
        }
      </div>
      <div class="deck-foot">
        <kj-button kjVariant="default" kjSize="sm" data-testid="deck-spawn" (click)="deck.spawn()"><app-icon name="plus" size="sm" /> Spawn</kj-button>
        <span class="deck-hint"><span class="kbd">j</span>/<span class="kbd">k</span> walk · <span class="kbd">{{ altN }}</span> next blocked</span>
      </div>
    </aside>

    <section class="deck-detail" aria-label="Conversation">
      @if (deck.current(); as c) {
        <header class="deck-head" data-testid="deck-head">
          <app-status-dot [status]="c.status" />
          <span class="deck-state">{{ label[c.status] }}</span>
          <span class="trunc deck-where">{{ c.group }}@if (c.branch) { · {{ c.branch }} }</span>
          <span class="tnum deck-el">{{ elapsed(c) }}</span>
          <span class="chip">{{ c.machine === 'local' ? 'local' : c.machine }}</span>
          @if (c.setup) { <span class="chip deck-setup" [attr.data-failed]="c.setup === 'setup failed' ? '' : null">{{ c.setup }}</span> }
          @if (c.agentId) {
            @let t = deck.totals(c);
            <kj-button kjVariant="ghost" kjSize="sm" data-testid="deck-open-changes" [attr.aria-pressed]="deck.showsAgentChanges(c)" (click)="deck.showsAgentChanges(c) ? deck.closeAgentChanges() : deck.openAgentChanges(c)" title="Review this agent's changes here">
              <app-icon name="diff" size="sm" /> Changes @if (t) { <span class="chip tnum">{{ t.files }}</span> }
            </kj-button>
          } @else if (c.chat) {
            @let t = deck.totals(c);
            <kj-button kjVariant="ghost" kjSize="sm" data-testid="deck-open-changes" (click)="deck.openChanges(c.chat)" title="Review this session's changes here">
              <app-icon name="diff" size="sm" /> Changes @if (t) { <span class="chip tnum">{{ t.files }}</span> }
            </kj-button>
          }
          <kj-button kjVariant="outline" kjSize="sm" class="deck-ide" data-testid="deck-open-ide" (click)="deck.openInIde(c)">
            <app-icon name="columns" size="sm" /> Full IDE
          </kj-button>
        </header>
        <div class="deck-conv">
          @if (agentOf(c); as ag) {
            @if (deck.showsAgentChanges(c)) {
              <app-agent-changes [agentId]="ag.id" [path]="deck.agentChanges()?.path ?? null" (back)="deck.closeAgentChanges()" data-testid="deck-agent-changes">
                <kj-button scActions kjVariant="ghost" kjSize="sm" data-testid="sc-open-ide" (click)="deck.openInIde(c, 'diff')" title="Blame, commits and inline review in the Full IDE">
                  <app-icon name="columns" size="sm" /> Open in Full IDE
                </kj-button>
              </app-agent-changes>
            }
            <app-terminal [agent]="ag" [autofocus]="false" [hidden]="deck.showsAgentChanges(c)" />
          } @else if (c.chat) {
            @defer (on immediate) {
              <app-harness-chat-panel [session]="c.chat" />
            } @loading (minimum 0ms) {
              <p class="deck-wait" aria-busy="true"><kj-spinner kjSize="sm" /> Opening {{ c.name }}…</p>
            }
          }
        </div>
      } @else {
        <div class="deck-empty deck-none">
          <b>The fleet at a glance</b>
          <span>Every agent shows here — Claude Code, Codex and the rest in their terminals, harness sessions on this machine or any other.</span>
        </div>
      }
    </section>
  `,
  styles: [
    `
      :host { display: grid; grid-template-columns: round(calc(252px * var(--density)), 1px) minmax(0, 1fr); min-height: 0; min-width: 0; overflow: hidden; background: var(--bg); }
      .deck-rail { display: flex; flex-direction: column; min-height: 0; min-width: 0; background: var(--panel); border-right: 1px solid var(--hair); }
      .deck-scroll { flex: 1; min-height: 0; }
      .deck-group { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: var(--sp-3); padding: var(--sp-3) var(--sp-6) var(--sp-1); background: var(--bg); color: var(--ink-2); font-size: var(--fs-meta); white-space: nowrap; }
      .deck-group b { font-weight: var(--fw-medium); min-width: 0; }
      .deck-group i { flex: 1 1 8px; min-width: var(--sp-2); height: 1px; background: var(--hair); }
      .deck-card { all: unset; box-sizing: border-box; display: grid; grid-template-columns: auto minmax(0, 1fr); gap: var(--sp-3); align-items: center; width: 100%; min-height: round(calc(42px * var(--density)), 1px); padding: var(--sp-2) var(--sp-5) var(--sp-2) var(--sp-4); border-left: 2px solid transparent; border-bottom: 1px solid var(--hair); cursor: pointer; color: var(--ink-2); }
      .deck-card:hover { background: var(--panel-2); }
      .deck-files { padding: 0 5px; font-size: 10.5px; }
      .deck-setup { font-size: 10.5px; color: var(--st-running); }
      .deck-setup[data-failed] { color: var(--err, #e5484d); }
      .deck-card.sel { background: var(--panel-3); }
      .deck-card:focus-visible { outline: 2px solid var(--ui-focus); outline-offset: -2px; }
      .deck-card[data-status="blocked"] { border-left-color: var(--st-blocked); }
      .deck-card[data-status="running"] { border-left-color: var(--st-running); }
      .deck-card[data-status="waiting"] { border-left-color: var(--st-waiting); }
      .deck-card[data-status="done"] { border-left-color: var(--st-done); }
      .deck-body { min-width: 0; display: flex; flex-direction: column; gap: 1px; }
      .deck-top { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; }
      .deck-name { flex: 1; min-width: 0; color: var(--ink); font-size: var(--fs-sm); }
      .deck-machine { display: inline-flex; align-items: center; gap: var(--sp-1); flex: none; max-width: 40%; color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-3xs); }
      .deck-meta { display: flex; gap: var(--sp-3); min-width: 0; color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-meta); white-space: nowrap; }
      .deck-fill { flex: 1; }
      .add { color: var(--code-add-ink); }
      .del { color: var(--code-del-ink); }
      .deck-el { color: var(--ink-4); }
      .deck-foot { display: flex; flex-wrap: wrap; align-items: center; gap: var(--sp-3) var(--sp-4); padding: var(--sp-4) var(--sp-5); border-top: 1px solid var(--hair); flex: none; }
      .deck-hint { margin-left: auto; color: var(--ink-4); font-size: var(--fs-3xs); display: inline-flex; align-items: center; gap: var(--sp-1); white-space: nowrap; }
      .deck-detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .deck-head { display: flex; align-items: center; gap: var(--sp-4); height: var(--row-h); padding: 0 var(--sp-6); border-bottom: 1px solid var(--hair); color: var(--ink-3); flex: none; min-width: 0; }
      .deck-state { color: var(--ink); }
      .deck-where { min-width: 0; }
      .deck-ide { display: flex; margin-left: auto; }
      .deck-conv { flex: 1; min-height: 0; display: flex; flex-direction: column; }
      .deck-conv > * { flex: 1; min-height: 0; }
      .deck-conv > [hidden] { display: none; }
      .deck-empty { display: flex; flex-direction: column; gap: var(--sp-3); align-items: flex-start; padding: var(--sp-8) var(--sp-6); color: var(--ink-3); }
      .deck-empty b { color: var(--ink); }
      .deck-none { margin: auto; max-width: round(calc(420px * var(--density)), 1px); align-items: center; text-align: center; }
      .deck-wait { display: flex; gap: var(--sp-3); align-items: center; padding: var(--sp-8); color: var(--ink-3); margin: 0; }
      @media (max-width: 720px) { :host { grid-template-columns: minmax(0, 1fr); } .deck-detail { display: none; } }
    `,
  ],
})
export class DeckComponent {
  readonly deck = inject(DeckService);
  readonly ui = inject(UiStore);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly rail = viewChild<ElementRef<HTMLElement>>("rail");

  readonly label = STATUS_LABEL;
  readonly altN = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? "") ? "⌥N" : "Alt N";
  private readonly agents = computed(() => new Map(this.runtime.agents().map((a) => [a.id, a])));

  constructor() {
    // Keep the selected card in view as j/k walk the rail.
    effect(() => {
      const id = this.deck.selected();
      const rail = this.rail()?.nativeElement;
      if (!id || !rail) return;
      queueMicrotask(() => rail.querySelector<HTMLElement>(`[id="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "nearest" }));
    });
  }

  agentOf(c: DeckCard) {
    return c.agentId ? (this.agents().get(c.agentId) ?? null) : null;
  }

  /** Live for agents (the runtime's clock), since start for harness sessions. */
  elapsed(c: DeckCard): string {
    if (c.agentId) {
      const s = this.runtime.elapsedFor(c.agentId);
      return s ? fmtDur(s) : "—";
    }
    if (!c.startedMs) return "—";
    return fmtDur(Math.max(0, Math.round((this.runtime.now() - c.startedMs) / 1000)));
  }
}
