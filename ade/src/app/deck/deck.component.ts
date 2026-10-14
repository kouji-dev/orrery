import { OrrIconComponent, OrrDotComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, effect, ElementRef, inject, viewChild } from "@angular/core";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { HarnessChatPanelComponent } from "../harness-chat/harness-chat-panel.component";
import { UiStore } from "../ui/ui.store";
import { AgentActionsService } from "../agents/agent-actions.service";
import { fmtDur, fmtSince } from "../utils";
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
  imports: [OrrIconComponent, OrrDotComponent, OrrToolBadgeComponent, KjButtonComponent, KjSkeletonComponent, TerminalComponent, HarnessChatPanelComponent, AgentChangesComponent],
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
              <orr-dot [state]="c.status" [pulse]="(c.status) === 'running'" />
              <span class="deck-body">
                <span class="deck-top">
                  <span class="deck-name trunc">{{ c.name }}</span>
                  <span class="deck-machine" [title]="c.machine === 'local' ? 'local · this machine' : c.machine + ' · through the relay'">
                    <orr-icon [name]="c.machine === 'local' ? 'cpu' : 'globe'" size="sm" />
                    @if (c.machine !== 'local') { <span class="trunc">{{ c.machine }}</span> }
                  </span>
                  <orr-tool-badge [tool]="c.tool" [size]="13" />
                </span>
                <span class="deck-meta">
                  <span class="trunc">{{ c.model }}</span>
                  <span class="deck-fill"></span>
                  @if (c.setup) {
                    <span class="chip chip-sm deck-setup" data-testid="deck-setup" [attr.data-failed]="c.setup === 'setup failed' ? '' : null">{{ c.setup }}</span>
                  }
                  @if (deck.totals(c); as t) {
                    @if (t.files > 0) {
                      @if (c.source === 'harness') {
                        <span class="chip chip-sm deck-files" data-testid="deck-files" [title]="t.files + (t.files === 1 ? ' file changed' : ' files changed')">{{ t.files }}</span>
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
            <span>No agents yet. Spawn one, or start a harness session.</span>
            <kj-button kjVariant="outline" kjSize="sm" (click)="ui.openChat()"><orr-icon name="chat" size="sm" /> New harness session</kj-button>
          </div>
        }
      </div>
      <div class="deck-foot">
        <kj-button kjVariant="default" kjSize="sm" class="deck-spawn" data-testid="deck-spawn" (click)="deck.spawn()"><orr-icon name="plus" size="sm" /> Spawn</kj-button>
        <span class="deck-hint">j / k walk · {{ altN }} next blocked</span>
      </div>
    </aside>

    <section class="deck-detail" aria-label="Conversation">
      @if (deck.current(); as c) {
        <header class="deck-head" data-testid="deck-head">
          <orr-dot [state]="c.status" [pulse]="(c.status) === 'running'" />
          <b class="deck-state">{{ label[c.status] }}</b>
          <span class="trunc deck-where">{{ c.group }}@if (c.branch) { · {{ c.branch }} }</span>
          <span class="tnum deck-el">{{ elapsed(c) }}</span>
          @if (headOf(c); as h) {
            <!-- the chat's banner, drawn here: one header for a harness session (App-01) -->
            @if (h.cost) { <span class="tnum deck-cost" data-testid="deck-cost">{{ h.cost }}</span> }
            @if (h.ctxPct !== null) { <span class="tnum deck-ctx">ctx {{ h.ctxPct }}%</span> }
            <span class="chip chip-sm deck-harness" data-testid="deck-harness" [title]="h.workspace ?? ''">{{ h.title }}</span>
            @if (!h.trusted) { <span class="chip chip-sm deck-untrusted" data-testid="deck-untrusted" title="This workspace's own configuration is not in force">untrusted</span> }
            @if (h.stateLabel === "connecting" || h.stateLabel === "disconnected" || h.stateLabel === "refused") {
              <span class="deck-link" data-testid="deck-link" [attr.data-state]="h.stateLabel">{{ h.stateLabel }}</span>
            }
          }
          @if (c.setup) { <span class="chip chip-sm deck-setup" [attr.data-failed]="c.setup === 'setup failed' ? '' : null">{{ c.setup }}</span> }
          <span class="chip chip-sm deck-at" [title]="c.machine === 'local' ? 'local · this machine' : c.machine + ' · through the relay'">
            <orr-icon [name]="c.machine === 'local' ? 'cpu' : 'globe'" size="sm" />{{ c.machine === 'local' ? 'local' : c.machine }}
          </span>
        </header>
        <div class="deck-tools" role="toolbar" aria-label="Agent actions">
          @if (c.agentId) {
            @let t = deck.totals(c);
            <kj-button kjVariant="outline" kjSize="sm" data-testid="deck-open-changes" [attr.aria-pressed]="deck.showsAgentChanges(c)" (click)="deck.showsAgentChanges(c) ? deck.closeAgentChanges() : deck.openAgentChanges(c)" title="Review this agent's changes here">
              <orr-icon name="diff" size="sm" /> Changes @if (t) { <span class="chip chip-sm">{{ t.files }}</span> }
            </kj-button>
          } @else if (c.chat) {
            @let t = deck.totals(c);
            <kj-button kjVariant="outline" kjSize="sm" data-testid="deck-open-changes" (click)="deck.openChanges(c.chat)" title="Review this session's changes here">
              <orr-icon name="diff" size="sm" /> Changes @if (t) { <span class="chip chip-sm">{{ t.files }}</span> }
            </kj-button>
          }
          <!-- T00 pane actions: edit, continue, run / pause (primary). The mode switch lives only in the top bar. -->
          @if (agentOf(c); as ag) {
            @if (ag.tool !== 'shell') {
              <button type="button" class="o-btn o-btn--ghost o-btn--sm o-btn--icon" data-testid="deck-edit-agent" (click)="ui.openEditAgent(ag.id)" [title]="'Edit agent · ' + ag.tool + ' / ' + ag.model" aria-label="Edit agent"><orr-icon name="edit" [size]="13" /></button>
            }
            @if (ag.sessionId && ag.status !== 'running') {
              <button type="button" class="o-btn o-btn--ghost o-btn--sm o-btn--icon" data-testid="deck-continue" (click)="actions.act(ag.id, 'continueSession')" [title]="'Continue last session · ' + ag.tool + ' (' + ag.sessionId + ')'" aria-label="Continue last session"><orr-icon name="refresh" [size]="13" /></button>
            }
            <button type="button" class="o-btn o-btn--sm deck-run" data-testid="deck-run" [disabled]="ag.status === 'done'" (click)="actions.toggleRun(ag)" [title]="ag.status === 'running' ? 'Pause agent' : ag.started ? 'Resume agent' : 'Start agent'" [attr.aria-label]="ag.status === 'running' ? 'Pause agent' : 'Run agent'"><orr-icon [name]="ag.status === 'running' ? 'pause' : 'play'" [size]="13" /></button>
          }
        </div>
        <div class="deck-conv">
          @if (agentOf(c); as ag) {
            @if (deck.showsAgentChanges(c)) {
              <app-agent-changes [agentId]="ag.id" [path]="deck.agentChanges()?.path ?? null" (back)="deck.closeAgentChanges()" data-testid="deck-agent-changes" />
            }
            <app-terminal [agent]="ag" [autofocus]="false" [hidden]="deck.showsAgentChanges(c)" />
          } @else if (c.chat) {
            @defer (on immediate) {
              <app-harness-chat-panel [session]="c.chat" />
            } @loading (minimum 0ms) {
              <div class="deck-wait" aria-busy="true" [attr.aria-label]="'Opening ' + c.name"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="4" /></div>
            }
          }
        </div>
      } @else {
        <div class="deck-empty deck-none">
          <span>Pick an agent on the rail: its terminal, or its harness conversation, opens here.</span>
        </div>
      }
    </section>
  `,
  styles: [
    `
      :host { display: grid; grid-template-columns: var(--sidebar-w) minmax(0, 1fr); min-height: 0; min-width: 0; overflow: hidden; background: var(--bg); }
      .deck-rail { display: flex; flex-direction: column; min-height: 0; min-width: 0; background: var(--panel); border-right: 1px solid var(--hair); }
      .deck-scroll { flex: 1; min-height: 0; }
      .deck-group { position: sticky; top: 0; z-index: 1; display: flex; align-items: center; gap: var(--sp-3); padding: var(--sp-3) var(--sp-6) var(--sp-1); background: var(--bg); color: var(--ink-2); font-size: var(--fs-badge); white-space: nowrap; }
      .deck-group b { font-weight: var(--fw-medium); min-width: 0; }
      .deck-group i { flex: 1 1 var(--sp-4); min-width: var(--sp-2); height: 1px; background: var(--hair); }
      .deck-card { all: unset; box-sizing: border-box; display: grid; grid-template-columns: auto minmax(0, 1fr); gap: var(--sp-3); align-items: center; width: 100%; min-height: round(calc(42px * var(--density)), 1px); padding: var(--sp-2) var(--sp-5) var(--sp-2) var(--sp-4); border-left: 2px solid transparent; border-bottom: 1px solid var(--hair); cursor: pointer; color: var(--ink-2); transition: background-color 120ms ease; }
      .deck-card:hover { background: var(--panel-2); }
      .deck-card.sel { background: var(--panel-3); }
      .deck-card:focus-visible { outline: 2px solid var(--ui-focus); outline-offset: -2px; }
      .deck-card[data-status="blocked"] { border-left-color: var(--st-blocked); }
      .deck-card[data-status="running"] { border-left-color: var(--st-running); }
      .deck-card[data-status="waiting"] { border-left-color: var(--st-waiting); }
      .deck-card[data-status="done"] { border-left-color: var(--st-done); }
      .deck-setup { color: var(--st-running); }
      .deck-setup[data-failed] { color: var(--sem-del); }
      .deck-body { min-width: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
      .deck-top { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; }
      .deck-name { flex: 1; min-width: 0; color: var(--ink); font-size: var(--fs-body); }
      .deck-machine { display: inline-flex; align-items: center; gap: var(--sp-1); flex: none; max-width: 40%; color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-micro); }
      .deck-meta { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-badge); white-space: nowrap; }
      .deck-fill { flex: 1; }
      .add { color: var(--code-add-ink); }
      .del { color: var(--code-del-ink); }
      .deck-el { color: var(--ink-4); }
      .deck-foot { display: flex; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3) var(--sp-4); border-top: 1px solid var(--hair); flex: none; }
      .deck-spawn { display: flex; width: 100%; }
      .deck-hint { color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-micro); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .deck-detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .deck-head { display: flex; align-items: center; gap: var(--sp-1) var(--sp-5); min-height: round(calc(26px * var(--density)), 1px); padding: var(--sp-2) var(--sp-6); background: var(--bg); border-bottom: 1px solid var(--hair); color: var(--ink-3); font-size: var(--fs-badge); flex: none; min-width: 0; }
      .deck-state { color: var(--ink-2); font-weight: var(--fw-medium); }
      .deck-where { min-width: 0; font-family: var(--font-mono); }
      .deck-head .deck-el { font-family: var(--font-mono); color: var(--ink-3); }
      .deck-at { margin-left: auto; }
      .deck-cost, .deck-ctx { font-family: var(--font-mono); color: var(--ink-3); }
      .deck-harness { font-family: var(--font-mono); }
      .deck-untrusted { color: var(--st-waiting); }
      .deck-link { color: var(--ink-3); }
      .deck-link[data-state="disconnected"], .deck-link[data-state="refused"] { color: var(--sem-del); }
      .deck-run { width: round(calc(26px * var(--density)), 1px); height: round(calc(24px * var(--density)), 1px); padding: 0; }
      .deck-tools { display: flex; align-items: center; justify-content: flex-end; gap: var(--sp-4); min-height: round(calc(34px * var(--density)), 1px); padding: 0 var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); flex: none; }
      .deck-conv { flex: 1; min-height: 0; display: flex; flex-direction: column; }
      .deck-conv > * { flex: 1; min-height: 0; }
      .deck-conv > [hidden] { display: none; }
      .deck-empty { display: flex; flex-direction: column; gap: var(--sp-4); align-items: flex-start; padding: var(--sp-8) var(--sp-6); color: var(--ink-3); }
      .deck-none { margin: auto; max-width: round(calc(420px * var(--density)), 1px); align-items: center; text-align: center; }
      .deck-wait { padding: var(--sp-8) var(--sp-10); }
      @media (max-width: 720px) { :host { grid-template-columns: minmax(0, 1fr); } .deck-detail { display: none; } }
    `,
  ],
})
export class DeckComponent {
  readonly deck = inject(DeckService);
  readonly ui = inject(UiStore);
  readonly actions = inject(AgentActionsService);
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

  /** The chat banner's facts for a harness card, once its panel has them. */
  headOf(c: DeckCard) {
    const h = this.deck.chatHead();
    return c.chat && h && h.address === c.chat.address ? h.head : null;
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
    return fmtSince(c.startedMs, this.runtime.now());
  }
}
