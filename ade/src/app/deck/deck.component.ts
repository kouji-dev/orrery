import { OrrBadgeComponent, OrrDotComponent, OrrEmptyActionDirective, OrrEmptyComponent, OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, effect, ElementRef, inject, viewChild } from "@angular/core";
import { KjOptionComponent, KjSelectComponent, KjSkeletonComponent } from "@kouji-ui/components";

import { CloudService } from "../cloud/cloud.service";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { HarnessChatPanelComponent } from "../harness-chat/harness-chat-panel.component";
import { HarnessInstallComponent } from "../harness-chat/harness-install.component";
import { HarnessMissingService } from "../harness-chat/harness-missing";
import { HarnessVersionBannerComponent } from "../harness-chat/harness-version-banner.component";
import { fmtSince } from "../utils";
import { type DeckCard, type RowUsage, STATUS_LABEL, rowUsage } from "./deck-model";
import { DeckChangesComponent } from "./deck-changes.component";
import { DeckDialogsService } from "./deck-dialogs.service";
import { DeckService } from "./deck.service";
import { HarnessFleetService } from "./harness-fleet.service";

/**
 * Agent mode (design T00 / App-01): the rail of sessions on the left — one card
 * per Orrery harness session, on any machine, grouped by project, blocked
 * first — and the selected one's chat on the right, its changes in a column
 * beside it. No terminal and no CLI agent here (decision 0011): those are IDE mode.
 *
 * Keys come from the command registry (ADE-10): `j` / `k` walk the rail,
 * ⌥N jumps to the next card that needs you, ⌥C cycles the changes column,
 * E opens the Expand review, O opens a file; only while Agent mode shows and
 * nothing is being typed.
 */
@Component({
  selector: "app-deck",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrIconComponent,
    OrrDotComponent,
    OrrBadgeComponent,
    OrrEmptyComponent,
    OrrEmptyActionDirective,
    KjSkeletonComponent,
    KjOptionComponent,
    KjSelectComponent,
    HarnessChatPanelComponent,
    HarnessInstallComponent,
    HarnessVersionBannerComponent,
    DeckChangesComponent,
  ],
  host: { class: "deck", "data-testid": "deck" },
  template: `
    <aside class="deck-rail" aria-label="Sessions">
      <div class="deck-scroll scroll-y" role="listbox" aria-label="Sessions" #rail [attr.aria-activedescendant]="deck.selected()">
        @for (g of deck.order().groups; track g.key) {
          <div class="deck-group">
            <b class="trunc">{{ g.name }}</b><i aria-hidden="true"></i>
          </div>
          @for (c of g.cards; track c.id) {
            @let sel = c.id === deck.selected();
            <button
              type="button"
              role="option"
              class="o-item deck-card"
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
              <orr-dot [state]="c.status" [pulse]="c.status === 'running'" />
              <span class="deck-body">
                <span class="deck-top">
                  <span class="deck-name trunc">{{ c.name }}</span>
                  <span class="deck-host" [title]="hostTitle(c)"><orr-icon [name]="c.machine === 'local' ? 'cpu' : 'server'" [size]="11" /></span>
                </span>
                <span class="deck-meta">
                  <span class="trunc" data-testid="deck-row-meta">{{ c.machine === 'local' ? 'local' : c.machine }} · {{ label[c.status] }}</span>
                  @if (rowHead(c); as h) {
                    @if (h.cost) { <span class="tnum" data-testid="deck-row-cost">{{ h.cost }}</span> }
                    @if (h.ctxPct !== null) { <span class="tnum" data-testid="deck-row-ctx">ctx {{ h.ctxPct }}%</span> }
                  }
                  @if (deck.totals(c); as t) {
                    @if (t.add || t.del) {
                      <span class="tnum deck-counts" data-testid="deck-counts"><span class="add">+{{ t.add }}</span><span class="del">−{{ t.del }}</span></span>
                    }
                  }
                </span>
              </span>
            </button>
          }
        } @empty {
          <orr-empty class="deck-empty" icon="bot" heading="No sessions yet">
            Start an Orrery harness session.
            <button orrEmptyAction type="button" class="o-btn o-btn--outline o-btn--sm" data-testid="deck-empty-new" (click)="deck.newSession()"><orr-icon name="chat" size="sm" />New session</button>
          </orr-empty>
        }
      </div>
      @if (deck.order().flat.length) {
        <div class="deck-foot">
          <button type="button" class="o-btn o-btn--default deck-spawn" data-testid="deck-new" title="Start a harness session" (click)="deck.newSession()"><orr-icon name="plus" [size]="15" />New session</button>
        </div>
      }
    </aside>

    <section class="deck-detail" aria-label="Conversation">
      <app-harness-version-banner />
      @if (deck.current(); as c) {
        <header class="deck-head" data-testid="deck-head">
          <orr-dot [state]="c.status" [pulse]="c.status === 'running'" />
          <b class="deck-state">{{ label[c.status] }}</b>
          <span class="trunc deck-mono deck-where">{{ c.group }}@if (c.branch) { · {{ c.branch }} }</span>
          <span class="tnum deck-mono deck-el">{{ elapsed(c) }}</span>
          @if (headOf(c); as h) {
            <!-- the chat's banner, drawn here: one header for a harness session (App-01) -->
            @if (h.cost) { <span class="tnum deck-mono" data-testid="deck-cost">{{ h.cost }}</span> }
            @if (h.ctxPct !== null) { <span class="tnum deck-mono">ctx {{ h.ctxPct }}%</span> }
            <span class="deck-mono deck-harness" data-testid="deck-harness" [title]="h.workspace ?? ''">{{ h.title }}</span>
            @if (!h.trusted) { <span class="deck-untrusted" data-testid="deck-untrusted" title="This workspace's own configuration is not in force">untrusted</span> }
            @if (h.stateLabel === "connecting" || h.stateLabel === "disconnected" || h.stateLabel === "refused") {
              <span class="deck-link" data-testid="deck-link" [attr.data-state]="h.stateLabel">{{ h.stateLabel }}</span>
            }
          }
          @if (c.setup) { <span class="deck-setup" data-testid="deck-setup" [attr.data-failed]="c.setup === 'setup failed' ? '' : null">{{ c.setup }}</span> }
          <span class="deck-fill"></span>
          <orr-badge class="deck-at" tone="neutral" square mono [title]="hostTitle(c)">
            <orr-icon [name]="c.machine === 'local' ? 'cpu' : 'server'" [size]="10" />{{ c.machine === 'local' ? 'local' : c.machine }}
          </orr-badge>
        </header>
        <div class="deck-tools" role="toolbar" aria-label="Session actions">
          <span class="deck-fill"></span>
          @if (deck.chatLive()?.move && moveTargets(c).length) {
            <!-- "Move to…" (platform decision 0014 §9): the session's /handoff; its steps show in the transcript. -->
            <kj-select class="deck-move" data-testid="deck-move" aria-label="Move this session to another machine" placeholder="Move to…" [value]="null" (valueChange)="moveTo($any($event))">
              @for (m of moveTargets(c); track m.id) {
                <kj-option [value]="m.id" [kjLabel]="m.name">{{ m.name }} · {{ m.presence }}</kj-option>
              }
            </kj-select>
          }
          @let files = fileCount(c);
          <button type="button" class="o-btn o-btn--outline o-btn--sm deck-tool" data-testid="deck-open-file" [disabled]="!canWork(c)" (click)="dialogs.openFiles(c)">
            <orr-icon name="file" [size]="11" />Open file
          </button>
          <button type="button" class="o-btn o-btn--outline o-btn--sm deck-tool" data-testid="deck-commit" [disabled]="!canWork(c) || files === 0" [title]="files === 0 ? 'Nothing to commit yet: no file has changed' : ''" (click)="dialogs.openCommit(c)">
            <orr-icon name="git-commit" [size]="11" />Commit
          </button>
          <button type="button" class="o-btn o-btn--outline o-btn--sm deck-tool" data-testid="deck-push" [disabled]="!canWork(c)" (click)="dialogs.openPush(c)">
            <orr-icon name="arrow-up" [size]="11" />Push
          </button>
          <button type="button" class="o-btn o-btn--outline o-btn--sm deck-tool" data-testid="deck-open-changes" [attr.aria-pressed]="deck.changes() !== 'collapsed'" [title]="'Changed files · ' + files + ' · ⌥C'" (click)="deck.toggleChanges()">
            <orr-icon name="diff" [size]="11" />Changes<span class="deck-count tnum">{{ files }}</span>
          </button>
        </div>
        <div class="deck-body-grid" [attr.data-changes]="deck.changes()">
          <div class="deck-conv">
            @if (c.chat) {
              @defer (on immediate) {
                <app-harness-chat-panel [session]="c.chat" />
              } @loading (minimum 0ms) {
                <div class="deck-wait" aria-busy="true" [attr.aria-label]="'Opening ' + c.name"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="4" /></div>
              }
            }
          </div>
          <app-deck-changes [card]="c" />
        </div>
      } @else if (missing.missing() !== null) {
        <app-harness-install />
      } @else if (deck.order().flat.length) {
        <!-- with no session at all, the rail's empty state (New session) is the only one -->
        <orr-empty class="deck-none" icon="bot">Pick a session on the rail: its conversation opens here.</orr-empty>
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
      .deck-card.o-item { display: grid; grid-template-columns: 10px minmax(0, 1fr); gap: var(--sp-3); align-items: center; width: 100%; height: round(calc(42px * var(--density)), 1px); padding: var(--sp-2) var(--sp-5) var(--sp-2) var(--sp-4); border: 0; border-left: 2px solid transparent; border-bottom: 1px solid var(--hair); border-radius: 0; background: transparent; color: var(--ink-2); font-weight: var(--fw-normal); text-align: left; cursor: pointer; }
      .deck-card.o-item:hover { background: var(--panel-2); color: var(--ink-2); }
      .deck-card.o-item[aria-selected="true"] { background: var(--panel-3); color: var(--ink-2); font-weight: var(--fw-normal); }
      .deck-card[data-status="blocked"] { border-left-color: var(--st-blocked); }
      .deck-card[data-status="running"] { border-left-color: var(--st-running); }
      .deck-card[data-status="waiting"] { border-left-color: var(--st-waiting); }
      .deck-card[data-status="done"] { border-left-color: var(--st-done); }
      .deck-body { min-width: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
      .deck-top { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; }
      .deck-name { min-width: 0; color: var(--ink); font-size: var(--fs-body); }
      .deck-host { display: inline-flex; flex: none; color: var(--ink-4); }
      .deck-meta { display: flex; align-items: center; gap: var(--sp-3); min-width: 0; color: var(--ink-4); font-family: var(--font-mono); font-size: var(--fs-badge); white-space: nowrap; }
      .deck-counts { flex: none; }
      .add { color: var(--sem-add); }
      .del { color: var(--sem-del); margin-left: 0.5ch; }
      .deck-foot { display: flex; flex-direction: column; gap: var(--sp-3); padding: var(--sp-3) var(--sp-4); border-top: 1px solid var(--hair); flex: none; }
      .deck-spawn { width: 100%; height: round(calc(29px * var(--density)), 1px); }
      .deck-empty { padding: var(--sp-9) var(--sp-6); }
      .deck-detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
      .deck-move { min-width: round(calc(120px * var(--density)), 1px); }
      .deck-head { display: flex; align-items: center; flex-wrap: wrap; gap: var(--sp-1) var(--sp-5); padding: var(--sp-2) var(--sp-6); background: var(--bg); border-bottom: 1px solid var(--hair); color: var(--ink-3); font-size: var(--fs-badge); flex: none; min-width: 0; }
      .deck-state { color: var(--ink-2); font-weight: var(--fw-medium); }
      .deck-mono { font-family: var(--font-mono); }
      .deck-where { min-width: 0; }
      .deck-fill { flex: 1; min-width: 0; }
      .deck-at { font-size: var(--fs-micro); height: auto; padding: var(--sp-1) var(--sp-3); gap: var(--sp-2); line-height: 1; color: var(--ink-3); }
      .deck-untrusted { color: var(--st-waiting); }
      .deck-link { color: var(--ink-3); }
      .deck-link[data-state="disconnected"], .deck-link[data-state="refused"], .deck-setup[data-failed] { color: var(--sem-del); }
      .deck-setup { color: var(--st-running); }
      .deck-tools { display: flex; align-items: center; gap: var(--sp-4); height: round(calc(34px * var(--density)), 1px); padding: 0 var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); flex: none; overflow: hidden; }
      .deck-tool { padding: 0 round(calc(7px * var(--density)), 1px); gap: round(calc(5px * var(--density)), 1px); }
      .deck-tool:disabled { opacity: 0.4; cursor: default; }
      .deck-count { display: inline-flex; align-items: center; padding: 1px var(--sp-2); border: 1px solid var(--hair); border-radius: 4px; color: var(--ink-3); font: var(--fs-micro) / 1 var(--font-mono); }
      .deck-sep { width: 1px; height: var(--sp-7); background: var(--hair); flex: none; }
      .deck-act { color: var(--ink-3); }
      .deck-run { width: round(calc(26px * var(--density)), 1px); height: round(calc(24px * var(--density)), 1px); padding: 0; }
      .deck-body-grid { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
      .deck-body-grid[data-changes="column"] { grid-template-columns: minmax(0, 1fr) round(calc(340px * var(--density)), 1px); }
      .deck-body-grid[data-changes="expanded"] { grid-template-columns: minmax(round(calc(320px * var(--density)), 1px), 1fr) min(round(calc(716px * var(--density)), 1px), 62%); }
      .deck-conv { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
      .deck-conv > * { flex: 1; min-height: 0; }
      .deck-none { margin: auto; max-width: round(calc(420px * var(--density)), 1px); }
      .deck-wait { padding: var(--sp-8) var(--sp-10); }
      @media (max-width: 720px) { :host { grid-template-columns: minmax(0, 1fr); } .deck-detail { display: none; } }
    `,
  ],
})
export class DeckComponent {
  readonly deck = inject(DeckService);
  readonly dialogs = inject(DeckDialogsService);
  readonly missing = inject(HarnessMissingService);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly fleet = inject(HarnessFleetService);
  private readonly cloud = inject(CloudService);
  /**
   * Each card's cost and context, by card id, off the fleet's rows. Rebuilt only when a row moved:
   * the fleet holds its sessions while equal, so an unchanged poll redraws no row.
   */
  private readonly usage = computed(() => {
    const out = new Map<string, RowUsage>();
    for (const s of this.fleet.sessions()) {
      const u = rowUsage(s);
      if (u) out.set(`harness:${s.key}`, u);
    }
    return out;
  });
  private readonly rail = viewChild<ElementRef<HTMLElement>>("rail");

  readonly label = STATUS_LABEL;

  /** The account's machines a session can move to: every one but where it runs. */
  protected moveTargets(c: DeckCard): { id: string; name: string; presence: string }[] {
    return this.cloud
      .machines()
      // every online machine of the account (decision 0023 §4), own computers too
      .filter((m) => m.id !== c.machine && m.name !== c.machine && m.presence !== "offline")
      .map((m) => ({ id: m.id, name: m.name, presence: m.presence }));
  }

  /** "Move to…" picked a machine: the session's `/handoff` there. */
  protected moveTo(to: string): void {
    void this.deck.chatLive()?.move?.(to);
  }

  constructor() {
    // Agent mode is the harness: its node comes up when Agent mode shows.
    void this.fleet.wake();
    // Keep the selected card in view as j/k walk the rail.
    effect(() => {
      const id = this.deck.selected();
      const rail = this.rail()?.nativeElement;
      if (!id || !rail) return;
      queueMicrotask(() => rail.querySelector<HTMLElement>(`[id="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "nearest" }));
    });
  }

  /** Open file / Commit / Push act on a harness session's node, or an agent's worktree. */
  canWork(c: DeckCard): boolean {
    return !!c.chat || !!c.agentId;
  }

  /** The chat banner's facts for a harness card, once its panel has them. */
  headOf(c: DeckCard) {
    const h = this.deck.chatHead();
    return c.chat && h && h.address === c.chat.address ? h.head : null;
  }

  /**
   * Cost and context on the rail row, for every session: the one whose chat is
   * up reads them live off its banner; every other one off its row — the
   * node's `sessions.list`, or Orrery Cloud's (the heartbeat) for a relayed one.
   */
  rowHead(c: DeckCard): RowUsage | null {
    const h = this.headOf(c);
    if (h) return h;
    return this.usage().get(c.id) ?? (c.cost ? { cost: c.cost, ctxPct: null } : null);
  }

  /** Changed files: the session's live totals. */
  fileCount(c: DeckCard): number {
    return this.deck.totals(c)?.files ?? 0;
  }

  hostTitle(c: DeckCard): string {
    return c.machine === "local" ? "local · this machine" : `${c.machine} · through the relay`;
  }

  /** Since the session started. */
  elapsed(c: DeckCard): string {
    return fmtSince(c.startedMs, this.runtime.now());
  }
}
