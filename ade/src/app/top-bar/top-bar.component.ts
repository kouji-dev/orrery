import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  signal,
} from "@angular/core";
import { OrrDotComponent, OrrIconComponent, OrrSearchPillComponent } from "@orrery/ui";
import { Agent, MenuItem, Tab } from "../models";
import { AgentActionsService } from "../agents/agent-actions.service";
import { CommandRegistryService } from "../commands/command-registry.service";
import { NavHistoryService } from "../commands/nav-history.service";
import { kbdLabel } from "../commands/fuzzy";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { ProjectActionsService } from "../projects/project-actions.service";
import { SettingsStore } from "../settings/settings.store";
import { ExtensionsStore } from "../extensions/extensions.store";
import { DragService } from "../shared/drag.service";
import { UiStore } from "../ui/ui.store";
import { treeAgentIds } from "../workspace/pane-model";
import { TabCloseGuardService } from "../workspace/tab-close-guard.service";
import { LogoComponent } from "./logo.component";
import { ReviewChipComponent } from "./review-chip.component";
import { WindowControlsComponent } from "./window-controls.component";
import { VersionBadgeComponent } from "../shared/version-badge.component";
import { TicketsStore } from "../stores/tickets.store";
import { KjButtonComponent } from "@kouji-ui/components";
import { mix } from "../utils";
import { DeckService } from "../deck/deck.service";
import { NeedsYouPillComponent } from "../needs-you/needs-you-pill.component";
import { NeedsYouService } from "../needs-you/needs-you.service";

@Component({
  selector: "app-top-bar",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [LogoComponent, OrrIconComponent, OrrDotComponent, OrrSearchPillComponent, ReviewChipComponent, WindowControlsComponent, VersionBadgeComponent, KjButtonComponent, NeedsYouPillComponent],
  template: `
    <header
      data-tauri-drag-region
      style="display:flex;align-items:stretch;background:var(--panel);border-bottom:1px solid var(--hair);height:var(--topbar-h);position:relative;z-index:5;min-width:0"
    >
      <!-- brand (also a window drag handle). Pinned to the OPEN sidebar width
           (--sidebar-w) so it lines up with the sidebar column and keeps that
           width even when the sidebar is collapsed to the compact rail. -->
      <div data-tauri-drag-region style="display:flex;align-items:center;gap:var(--sp-5);padding:0 round(calc(14px * var(--density)), 1px);flex:none;width:var(--sidebar-w);box-sizing:border-box">
        <app-logo style="pointer-events:none" />
        <div style="display:flex;flex-direction:column;line-height:1.12;pointer-events:none">
          <!-- spec 06/App-02: the wordmark is the UI face at 600, 16px in the shell -->
          <span class="disp" style="display:flex;align-items:center;gap:var(--sp-4);font-size:var(--fs-sm);font-weight:var(--fw-strong);letter-spacing:0.005em">
            <span><span style="color:var(--ui-ink)">O</span>rrery</span>
            <!-- the version pill is a tag, not a button (design/app.html:4228
                 renders a clickable <span>): a kj-button host dragged in the
                 whole button recipe — primary ground, control height, hover
                 lift — for what is a label that happens to open the changelog. -->
            <app-version-badge
              style="pointer-events:auto;cursor:pointer"
              (click)="settings.openWhatsNew()"
            />
          </span>
          <!-- App-02: 12px (--fs-badge) under the wordmark -->
          <span class="trunc" style="font-size:var(--fs-badge);color:var(--ink-3);letter-spacing:0.04em">
            {{ projects.all().length }} projects · {{ runtime.agents().length }} agents
          </span>
        </div>
      </div>

      <div class="vdiv"></div>

      @if (deck.face() === 'deck') {
        <!-- T00: in Agent mode the strip is a crumb — the mode, its agents, who needs you -->
        <div class="tab-strip tb-crumb" data-tauri-drag-region data-testid="deck-crumb">
          <orr-icon name="layers" [size]="13" />
          <span class="tb-mode">Agent mode</span>
          <span class="mono tnum trunc">{{ deck.cards().length }} agents<span class="tb-sep">·</span>{{ needsCount() }} need you</span>
        </div>
      } @else {
      <!-- tabs (empty area drags the window). Overflowing tabs scroll sideways —
           the scrollbar is hidden (this is the titlebar) and the wheel pans. -->
      <div class="tab-strip scroll-hide" data-tauri-drag-region (wheel)="onTabWheel($event)" style="display:flex;align-items:stretch;flex:1;min-width:0;overflow-x:auto">
        @for (tab of ui.tabs(); track tab.id) {
          @let isOrch = tab.kind === 'orchestrator';
          @let active = ui.activeTab() === tab.id;
          @let ids = tabAgentIds(tab);
          @let tas = tabAgents(ids);
          @let isGroup = ids.length > 1;
          @let dz = drop()?.id === tab.id ? drop()!.zone : null;
          @let proj = !isGroup && tas[0] ? projects.projectOf(tas[0].projectId) : null;
          <div
            [attr.data-tab-id]="tab.id"
            [attr.data-tab-kind]="tab.kind ?? 'agent'"
            (click)="onTabClick(tab.id)"
            (pointerdown)="onPointerDown($event, tab)"
            (pointermove)="onPointerMove($event)"
            (pointerup)="onPointerUp($event)"
            (pointercancel)="cancelPointerDrag()"
            (dragover)="onDragOver($event, tab)"
            (dragleave)="onDragLeave(tab)"
            (drop)="onDrop($event, tab)"
            (contextmenu)="onTabContext($event, tab)"
            [style.opacity]="dragId() === tab.id ? 0.45 : 1"
            [style.cursor]="dragId() ? 'grabbing' : 'pointer'"
            [style.touch-action]="isOrch ? null : 'none'"
            [style.box-shadow]="dz === 'merge' ? 'inset 0 0 0 2px var(--ui-line)' : null"
            [style.background]="active ? 'var(--panel-2)' : (isOrch ? 'var(--panel)' : 'transparent')"
            [style.color]="active ? 'var(--ink)' : 'var(--ink-3)'"
            [style.position]="isOrch ? 'sticky' : 'relative'"
            [style.left]="isOrch ? '0' : null"
            [style.z-index]="isOrch ? 2 : null"
            style="display:flex;align-items:center;gap:var(--sp-4);padding:0 var(--sp-6);cursor:pointer;white-space:nowrap;flex:none;border-right:1px solid var(--hair)"
          >
            @if (active) {
              <!-- design/app.html: 2px --ui-ind indicator pinned to the tab's top edge -->
              <span style="position:absolute;left:0;right:0;top:0;height:var(--sp-1);background:var(--ui-ind)"></span>
            }
            @if (dz === 'before') {
              <span style="position:absolute;left:-1px;top:4px;bottom:4px;width:round(calc(3px * var(--density)), 1px);border-radius:2px;background:var(--ui-fill)"></span>
            }
            @if (dz === 'after') {
              <span style="position:absolute;right:-1px;top:4px;bottom:4px;width:round(calc(3px * var(--density)), 1px);border-radius:2px;background:var(--ui-fill)"></span>
            }
            @if (dz === 'merge') {
              <span style="position:absolute;inset:0;background:var(--ui-sel);pointer-events:none"></span>
            }

            @if (isOrch) {
              <orr-icon name="layers" size="sm" [color]="active ? 'var(--ui-ink)' : null" />
              <span>Orchestrator</span>
            } @else if (tab.kind === 'backlog') {
              <orr-icon name="layers" size="sm" [color]="active ? 'var(--ui-ink)' : null" />
              <span>Backlog</span>
            } @else if (tab.kind === 'chat') {
              <!-- platform plan 05: a chat on the harness (local node or relay) -->
              <orr-icon name="chat" size="sm" [color]="active ? 'var(--ui-ink)' : null" />
              <span class="trunc" style="max-width: round(calc(160px * var(--density)), 1px)">{{ tab.chat ? (tab.chat.address === 'new' ? 'New session' : tab.chat.address) : 'Chat' }}</span>
            } @else if (tab.kind === 'ticket') {
              <orr-icon name="file" size="sm" [color]="active ? 'var(--ui-ink)' : null" />
              <span class="trunc" style="max-width: round(calc(140px * var(--density)), 1px)">{{ ticketTabLabel(tab) }}</span>
            } @else if (tab.kind === 'project') {
              <!-- v2 project tab: project chip where an agent tab has a status dot -->
              @let pp = projects.projectOf(tab.projectId ?? '');
              @if (pp) {
                <span [style.background]="mixc(pp.color, 82)" [style.border]="'1px solid ' + mixc(pp.color, 62)" style="width:var(--sp-7);height:var(--sp-7);flex:none;border-radius:4px;display:grid;place-items:center">
                  <orr-icon [name]="pp.icon" size="sm" [color]="pp.color" />
                </span>
              }
              <span>{{ pp?.name ?? 'project' }}</span>
              <span class="chip tnum" style="padding:0 var(--sp-3)">{{ pp?.branch ?? 'main' }}</span>
            } @else if (isGroup) {
              <orr-icon name="columns-3" size="sm" [color]="active ? 'var(--ui-ink)' : 'var(--ink-3)'" />
              <span style="display:flex;gap:var(--sp-1)">
                @for (a of tas.slice(0, 3); track a.id) { <orr-dot [state]="a.status" [pulse]="(a.status) === 'running'" /> }
              </span>
              <span>{{ tas[0]?.name }} <span style="color:var(--ink-4)">+{{ ids.length - 1 }}</span></span>
            } @else {
              <orr-dot [state]="tas[0] ? tas[0].status : 'idle'" [pulse]="(tas[0] ? tas[0].status : 'idle') === 'running'" />
              @if (proj) {
                <span [style.background]="proj.color" [title]="proj.name" style="width:var(--sp-3);height:var(--sp-3);border-radius:2px;flex:none"></span>
              }
              <span>{{ tas[0] ? tas[0].name : '…' }}</span>
            }

            @if (!isOrch && tab.kind !== 'backlog') {
              <button type="button" class="o-btn o-btn--ghost tab-x" (click)="closeTab($event, tab.id)" aria-label="Close tab" title="Close tab">
                <orr-icon name="x" size="xs" />
              </button>
            }
          </div>
        }
      </div>
      }

      <!-- T00: history (Back / Forward) and Search Everywhere, pinned outside
           the scrolling strip so overflowing tabs never push them away -->
      <div class="tb-nav">
        <div class="o-btn-group o-btn-group--sm" role="group" aria-label="History">
          <button type="button" class="o-btn o-btn--ghost" [disabled]="!history.canBack()" (click)="history.back()" [title]="'Back · ' + backKbd" aria-label="Back">
            <orr-icon name="chevron-left" [size]="13" />
          </button>
          <button type="button" class="o-btn o-btn--ghost" [disabled]="!history.canForward()" (click)="history.forward()" [title]="'Forward · ' + forwardKbd" aria-label="Forward">
            <orr-icon name="chevron-right" [size]="13" />
          </button>
        </div>
        <orr-search-pill label="" [keys]="searchKbd()" [title]="'Search Everywhere · ' + searchKbd()" (activate)="commands.open('search')" />
      </div>

      <!-- right cluster: mode switch, feedback, needs you, workspace controls -->
      <div class="tb-right">
        @let running = agentActions.anyRunning();
        <div class="o-seg tb-face" role="radiogroup" aria-label="Mode">
          <button type="button" class="o-seg__opt" role="radio" [attr.aria-checked]="face() === 'deck'" (click)="setFace('deck')" [title]="'Agent mode — the fleet, one thread, the verdict · ' + faceKbd">
            <orr-icon name="layers" [size]="13" /><span>Agent</span>
          </button>
          <button type="button" class="o-seg__opt" role="radio" [attr.aria-checked]="face() === 'ide'" (click)="setFace('ide')" [title]="'IDE mode — tabs, panes, tool windows · ' + faceKbd">
            <orr-icon name="columns-3" [size]="13" /><span>IDE</span>
          </button>
        </div>
        <!-- queued review comments across every agent; renders nothing at 0 -->
        <app-review-chip />
        <app-needs-you-pill />
        <div class="o-btn-group tb-ctl" role="group" aria-label="Workspace controls">
          <button type="button" class="o-btn o-btn--ghost tb-run" (click)="agentActions.toggleRunAll()" [title]="running ? 'Pause all agents' : 'Run all agents'" [attr.aria-label]="running ? 'Pause all' : 'Run all'">
            <orr-icon [name]="running ? 'pause' : 'play'" [size]="13" />
          </button>
          <button type="button" class="o-btn o-btn--ghost" (click)="ui.toggleTheme()" title="Toggle theme · Graphite / Paper" aria-label="Toggle theme">
            <orr-icon [name]="ui.tweaks().theme === 'dark' ? 'sun' : 'moon'" [size]="13" />
          </button>
          <!-- Extensions sits immediately left of the gear. The dot: updates available OR a restart pending. -->
          <button type="button" class="o-btn o-btn--ghost tb-extensions" (click)="extensions.openModal()" [title]="extensionsTitle" aria-label="Extensions">
            <orr-icon name="puzzle" [size]="13" />
            @if (extensions.dot()) { <span class="tb-dot" [title]="extensions.restartPending() ? 'Restart pending' : 'Updates available'"></span> }
          </button>
          <button type="button" class="o-btn o-btn--ghost tb-settings" (click)="settings.openModal()" title="Settings" aria-label="Settings">
            <orr-icon name="settings" [size]="13" />
            @if (settings.updateKnown()) { <span class="tb-dot" title="Update available"></span> }
          </button>
        </div>
      </div>

      <!-- window controls (borderless titlebar) -->
      <div class="vdiv"></div>
      <app-window-controls />
    </header>

    <!-- unsaved-changes guard for closing a whole workspace tab (o-dialog sm) -->
    @if (closeGuard.pending(); as p) {
      <div class="o-scrim tcg-scrim" (mousedown)="closeGuard.cancel()">
        <div class="o-dialog o-dialog--sm" role="alertdialog" aria-labelledby="tcg-title" (mousedown)="$event.stopPropagation()">
          <div class="o-dialog__head">
            <span class="o-dialog__ico o-dialog__ico--danger"><orr-icon name="alert" size="sm" /></span>
            <span class="o-dialog__title" id="tcg-title">Unsaved changes</span>
            <button type="button" class="o-btn o-btn--ghost o-btn--sm o-btn--icon o-dialog__close" aria-label="Close" (click)="closeGuard.cancel()"><orr-icon name="x" size="sm" /></button>
          </div>
          <div class="o-dialog__body">
            <div>
              @for (f of p.files.slice(0, 6); track f.agentId + ':' + f.path) {
                <div class="tcg-path">{{ f.path }}</div>
              }
              @if (p.files.length > 6) {
                <div class="tcg-path">…and {{ p.files.length - 6 }} more</div>
              }
            </div>
            <span>Closing this tab discards edits that were never saved.</span>
          </div>
          <div class="o-dialog__foot">
            <kj-button kjVariant="danger" style="margin-right:auto" (click)="closeGuard.discardAndClose()">Discard all</kj-button>
            <kj-button kjVariant="outline" (click)="closeGuard.cancel()">Cancel</kj-button>
            <kj-button kjVariant="default" (click)="closeGuard.saveAndClose()">Save all & close</kj-button>
          </div>
        </div>
      </div>
    }
  `,
  styles: [
    `
      /* T00 header. Every control is an .o-* class of @orrery/styles; only this bar's own layout lives here. */
      .tb-crumb { display: flex; align-items: center; gap: var(--sp-4); flex: 1; min-width: 0; overflow: hidden; padding: 0 round(calc(14px * var(--density)), 1px); color: var(--ink-3); font-size: var(--fs-meta); white-space: nowrap; }
      .tb-mode { flex: none; display: inline-flex; align-items: center; padding: var(--sp-1) var(--sp-3); border: 1px solid var(--ui-line); border-radius: 4px; color: var(--ui-ink); font: var(--fs-micro) / 1 var(--font-mono); }
      .tb-sep { margin: 0 1px; color: var(--ink-4); }
      .tb-nav { display: flex; align-items: center; gap: round(calc(7px * var(--density)), 1px); padding: 0 var(--sp-6); flex: 0 1 auto; min-width: 0; }
      .tb-nav .o-btn-group--sm { height: round(calc(26px * var(--density)), 1px); }
      .tb-nav .o-btn-group > .o-btn { width: round(calc(27px * var(--density)), 1px); height: round(calc(24px * var(--density)), 1px); padding: 0; }
      .tb-right { display: flex; align-items: center; justify-content: flex-end; gap: round(calc(7px * var(--density)), 1px); padding: 0 var(--sp-6); flex: none; border-left: 1px solid var(--hair); }
      .tb-face { --seg-px: var(--sp-4); }
      .tb-face .o-seg__opt { gap: var(--sp-3); }
      .tb-ctl { height: round(calc(30px * var(--density)), 1px); }
      .tb-ctl > .o-btn { position: relative; width: round(calc(33px * var(--density)), 1px); height: round(calc(28px * var(--density)), 1px); padding: 0; }
      .tb-ctl > .tb-run { width: round(calc(37px * var(--density)), 1px); }
      /* the update / restart dot on Extensions and Settings */
      .tb-dot { position: absolute; top: 6px; right: 6px; width: round(calc(6px * var(--density)), 1px); height: round(calc(6px * var(--density)), 1px); border-radius: 50%; background: var(--sem-attn); box-shadow: 0 0 7px -1px var(--sem-attn); pointer-events: none; }
      .tab-x { width: round(calc(18px * var(--density)), 1px); height: round(calc(18px * var(--density)), 1px); padding: 0; margin-left: var(--sp-1); border-radius: 3px; }
      .tcg-scrim { z-index: 80; }
      .tcg-path { font-family: var(--font-mono); color: var(--ink-2); overflow-wrap: anywhere; }
    `,
  ],
})
export class TopBarComponent {
  readonly ui = inject(UiStore);
  readonly settings = inject(SettingsStore);
  readonly extensions = inject(ExtensionsStore);
  readonly extensionsTitle = "Extensions · " + kbdLabel("Ctrl+Shift+x");
  readonly runtime = inject(AgentRuntimeService);
  readonly projects = inject(ProjectActionsService);
  readonly agentActions = inject(AgentActionsService);
  readonly tickets = inject(TicketsStore);
  readonly commands = inject(CommandRegistryService);
  readonly closeGuard = inject(TabCloseGuardService);
  private readonly drag = inject(DragService);

  /** The Search Everywhere binding as the registry resolves it (Ctrl K; IntelliJ: Shift Shift). */
  readonly searchKbd = computed(() => kbdLabel(this.commands.commands().find((c) => c.id === "search.everywhere")?.kbd ?? "Ctrl+k"));
  readonly faceKbd = kbdLabel("Alt+d");
  readonly backKbd = kbdLabel("Ctrl+[");
  readonly forwardKbd = kbdLabel("Ctrl+]");
  readonly history = inject(NavHistoryService);
  readonly mixc = mix;

  readonly deck = inject(DeckService);
  private readonly needs = inject(NeedsYouService);
  readonly needsCount = this.needs.count;
  /** Agent mode (every agent on one rail) or IDE mode (tabs, panes, tool windows). */
  readonly face = computed<"deck" | "ide">(() => this.deck.face());

  setFace(f: "deck" | "ide") {
    this.deck.setFace(f);
  }

  // tab drag state: which tab is being dragged + the live drop zone on a target.
  readonly dragId = signal<string | null>(null);
  readonly drop = signal<{ id: string; zone: "merge" | "before" | "after" } | null>(null);

  /** Vertical wheel pans the tab strip sideways (trackpad deltaX already works natively). */
  onTabWheel(e: WheelEvent) {
    if (e.ctrlKey) return; // don't hijack zoom gestures
    const el = e.currentTarget as HTMLElement;
    if (el.scrollWidth <= el.clientWidth) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      el.scrollLeft += e.deltaY;
      e.preventDefault();
    }
  }

  tabAgentIds(tab: Tab): string[] {
    if (tab.kind === "orchestrator") return [];
    const root = this.ui.paneRoots()[tab.id];
    return root ? treeAgentIds(root) : [];
  }
  tabAgents(ids: string[]): Agent[] {
    const all = this.runtime.agents();
    return ids.map((id) => all.find((a) => a.id === id)).filter((a): a is Agent => !!a);
  }
  agentTabCount(): number {
    return this.ui.tabs().filter((t) => t.kind !== "orchestrator").length;
  }
  ticketTabLabel(tab: Tab): string {
    if (tab.ticketId === "draft") return "New ticket";
    const tk = tab.ticketId ? this.tickets.byId(tab.ticketId) : undefined;
    return tk?.title ? tk.title.slice(0, 30) + (tk.title.length > 30 ? "…" : "") : "Ticket";
  }

  // ----- tab drag-and-drop -----
  // Tab -> tab (reorder / tile) runs on POINTER events, not HTML5 dnd: with
  // `dragDropEnabled: true` (needed for OS file drops with real paths, see
  // FileDropService) the Windows webview swallows every HTML5 drag, so
  // `dragstart` never fires inside the app. Sidebar agent -> tab still arrives
  // as an HTML5 drop (its payload lives in DragService), so those handlers stay.
  private pdrag: { tab: Tab; x: number; y: number; live: boolean } | null = null;
  private suppressClick = false;

  /** Fixed tabs never move and never take a drop: Orchestrator and Backlog. */
  isFixedTab(tab: Tab): boolean {
    return tab.kind === "orchestrator" || tab.kind === "backlog";
  }

  onTabClick(id: string) {
    if (this.suppressClick) {
      this.suppressClick = false;
      return;
    }
    this.ui.selectTab(id);
  }

  onPointerDown(e: PointerEvent, tab: Tab) {
    if (e.button !== 0 || tab.kind !== "agent") return;
    if ((e.target as HTMLElement | null)?.closest(".tab-x")) return;
    this.pdrag = { tab, x: e.clientX, y: e.clientY, live: false };
  }

  onPointerMove(e: PointerEvent) {
    const p = this.pdrag;
    if (!p) return;
    if (!p.live) {
      if (Math.hypot(e.clientX - p.x, e.clientY - p.y) < 5) return;
      p.live = true;
      this.dragId.set(p.tab.id);
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    this.drop.set(this.zoneAt(e.currentTarget as HTMLElement, e.clientX, e.clientY, p.tab.id));
  }

  onPointerUp(e: PointerEvent) {
    const p = this.pdrag;
    if (!p) return;
    if (p.live) {
      this.suppressClick = true;
      const dz = this.zoneAt(e.currentTarget as HTMLElement, e.clientX, e.clientY, p.tab.id);
      if (dz) this.applyTabDrop(p.tab.id, dz.id, dz.zone);
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
    this.cancelPointerDrag();
  }

  cancelPointerDrag() {
    this.pdrag = null;
    this.dragId.set(null);
    this.drop.set(null);
  }

  /** Move `srcId` next to `dstId`, or tile the two when dropped on the middle. */
  applyTabDrop(srcId: string, dstId: string, zone: "merge" | "before" | "after") {
    if (zone === "merge") this.ui.mergeTabs(srcId, dstId);
    else this.ui.reorderTab(srcId, dstId, zone === "before");
  }

  /**
   * Which tab (and which third of it) sits under the pointer while a tab is
   * dragged. Fixed tabs and the dragged tab itself are never targets; only an
   * agent tab offers the middle "merge" band (tiling into a ticket or project
   * tab makes no sense), other tabs split before / after at the midline.
   * Also nudges the strip's scroll when the pointer rides its edges.
   */
  zoneAt(from: HTMLElement, x: number, y: number, srcId: string): { id: string; zone: "merge" | "before" | "after" } | null {
    const strip = from.closest(".tab-strip") as HTMLElement | null;
    if (!strip) return null;
    const sr = strip.getBoundingClientRect();
    if (y < sr.top || y > sr.bottom) return null;
    if (x < sr.left + 24) strip.scrollLeft -= 12;
    else if (x > sr.right - 24) strip.scrollLeft += 12;
    for (const el of Array.from(strip.querySelectorAll<HTMLElement>("[data-tab-id]"))) {
      const id = el.dataset["tabId"]!;
      const kind = el.dataset["tabKind"];
      if (id === srcId || kind === "orchestrator" || kind === "backlog") continue;
      const r = el.getBoundingClientRect();
      if (x < r.left || x > r.right) continue;
      const f = (x - r.left) / r.width;
      if (kind !== "agent") return { id, zone: f < 0.5 ? "before" : "after" };
      return { id, zone: f < 0.28 ? "before" : f > 0.72 ? "after" : "merge" };
    }
    return null;
  }

  // sidebar agent row dropped on a tab (HTML5 dnd, payload in DragService)
  onDragOver(e: DragEvent, tab: Tab) {
    const d = this.drag.payload();
    if (!d || d.kind !== "agent" || this.isFixedTab(tab)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    this.drop.set({ id: tab.id, zone: "merge" });
  }
  onDragLeave(tab: Tab) {
    this.drop.update((cur) => (cur && cur.id === tab.id ? null : cur));
  }
  onDrop(e: DragEvent, tab: Tab) {
    e.preventDefault();
    const d = this.drag.payload();
    if (d?.kind === "agent" && d.agentId && !this.isFixedTab(tab)) this.ui.addAgentToTab(d.agentId, tab.id);
    this.drop.set(null);
    this.drag.end();
  }

  onTabContext(e: MouseEvent, tab: Tab) {
    if (tab.kind === "orchestrator") return;
    const ids = this.tabAgentIds(tab);
    if (ids.length <= 1) {
      if (ids[0]) this.ui.openMenu(e, this.agentActions.agentMenu(ids[0]));
      return;
    }
    // grouped tab menu
    const items: MenuItem[] = this.tabAgents(ids).map((a) => ({
      label: "Detach " + a.name,
      icon: "enter",
      onClick: () => this.ui.detachAgent(tab.id, a.id),
    }));
    items.push({ sep: true });
    items.push({ label: "Ungroup all", icon: "columns-3", accent: "var(--ui-ink)", onClick: () => this.ui.ungroupTab(tab.id) });
    items.push({ label: "Close group", icon: "x", danger: true, onClick: () => this.closeGuard.requestClose(tab.id) });
    this.ui.openMenu(e, items);
  }

  closeTab(e: MouseEvent, id: string) {
    e.stopPropagation();
    this.closeGuard.requestClose(id);
  }
}
