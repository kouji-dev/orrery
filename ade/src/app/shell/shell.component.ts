import { ChangeDetectionStrategy, Component, effect, inject, Type, untracked } from '@angular/core';
import { KjDialogRef, KjDialogService } from '@kouji-ui/components';
import { InterestService } from '../agents/interest.service';
import { LspAutoStartService } from '../lsp/lsp-auto-start.service';
import { LspDocSyncService } from '../lsp/lsp-doc-sync.service';
import { CommandRegistryService } from '../commands/command-registry.service';
import { CommandOverlaysComponent } from '../commands/overlays.component';
import { ContextMenuComponent } from '../context-menu/context-menu.component';
import { AddProjectModalComponent } from '../modals/add-project-modal.component';
import { DeleteWorktreeModalComponent } from '../modals/delete-worktree-modal.component';
import { EditAgentModalComponent } from '../modals/edit-agent-modal.component';
import { NewTicketModalComponent } from '../modals/new-ticket-modal.component';
import { SettingsModalComponent } from '../modals/settings-modal.component';
import { SpawnModalComponent } from '../modals/spawn-modal.component';
import { UpdateToastComponent } from '../modals/update-toast.component';
import { UpdateBannerComponent } from '../updater/update-banner.component';
import { UpdateDigestService } from '../updater/update-digest.service';
import { WhatsNewModalComponent } from '../modals/whats-new-modal.component';
import { FeedbackModalComponent } from '../feedback/feedback-modal.component';
import { SettingsStore } from '../settings/settings.store';
import { ExtensionsModalComponent } from '../extensions/extensions-modal.component';
import { ExtensionsStore } from '../extensions/extensions.store';
import { UpdateWatcherService } from '../updater/update-watcher.service';
import { FileDropService } from '../shared/file-drop.service';
import { UiStore } from '../ui/ui.store';
import { BacklogComponent } from '../backlog/backlog.component';
import { SidebarComponent } from '../sidebar/sidebar.component';
import { StatusBarComponent } from '../status-bar/status-bar.component';
import { TopBarComponent } from '../top-bar/top-bar.component';
import { TweaksPanelComponent } from '../tweaks/tweaks-panel.component';
import { DevPanelComponent } from '../dev-tools/dev-panel.component';
import { PaneManagerComponent } from '../workspace/pane-manager.component';
import { TicketPageComponent } from '../backlog/ticket-page.component';
import { ToolWindowComponent } from '../tool-window/tool-window.component';
import { GraphStripComponent } from '../tool-window/graph-strip.component';
import { ToolWindowStore } from '../tool-window/tool-window.store';
import { HarnessChatPanelComponent } from '../harness-chat/harness-chat-panel.component';
import { DeckComponent } from '../deck/deck.component';
import { DeckService } from '../deck/deck.service';
import { HarnessFleetService } from '../deck/harness-fleet.service';
import { CloudJoinPromptComponent } from '../cloud/cloud-join-prompt.component';
import { CloudJoinService } from '../cloud/cloud-join.service';

declare const ngDevMode: boolean | undefined;

@Component({
  selector: 'app-shell',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    TopBarComponent,
    SidebarComponent,
    BacklogComponent,
    PaneManagerComponent,
    TicketPageComponent,
    StatusBarComponent,
    UpdateToastComponent,
    UpdateBannerComponent,
    CloudJoinPromptComponent,
    ContextMenuComponent,
    TweaksPanelComponent,
    DevPanelComponent,
    CommandOverlaysComponent,
    ToolWindowComponent,
    GraphStripComponent,
    HarnessChatPanelComponent,
    DeckComponent,
  ],
  template: `
    <div class="shell">
      <app-top-bar />

      @if (deck.face() === 'deck') {
        <!-- App-01: the deck replaces the sidebar + tabs; loaded on first use -->
        @defer (on immediate) {
          <app-deck />
        } @loading (minimum 0ms) {
          <div class="chat-loading" aria-busy="true"></div>
        }
      } @else {
      <div
        class="workspace"
        [class.compact]="ui.sidebarCompact()"
      >
        @if (!ui.sidebarCompact()) {
          <app-sidebar />
        }

        <!-- center column: the active tab's content with the bottom tool
             window (IntelliJ-style dock) docked under it when open -->
        <div class="center-col">
          @switch (ui.activeTabKind()) {
            @case ('backlog') { <app-backlog /> }
            @case ('chat') {
              <!-- deferred: @orrery/chat + @orrery/client load with the first chat tab -->
              @defer (on immediate) {
                <app-harness-chat-panel [tabId]="ui.activeTab()" />
              } @loading (minimum 0ms) {
                <div class="chat-loading" aria-busy="true"></div>
              }
            }
            @case ('ticket') {
              <!-- deferred: the ticket page brings the rich editor (lexical) -->
              @defer (on immediate) {
                <app-ticket-page [ticketId]="ui.activeTicketId()!" />
              } @loading (minimum 0ms) {
                <div class="chat-loading" aria-busy="true"></div>
              }
            }
            @default { <app-pane-manager [tabId]="ui.activeTab()" /> }
          }
          @if (toolWindow.panel()) {
            <app-tool-window />
          } @else {
            <!-- v2: collapsed graph strip — history stays one click away -->
            <app-graph-strip />
          }
        </div>
      </div>
      }

      <app-status-bar />
    </div>

    <!-- The service-launched modals (see bindModal) mount into kj's body-level
         overlay root, not here. -->
    <app-update-toast />
    <app-update-banner />
    <!-- Plan 14 step 2: "Use this computer as a machine in Cloud", asked once after the sign-in -->
    <app-cloud-join-prompt [floating]="true" />
    <app-command-overlays />
    <app-context-menu />
    <!-- design orrery-v2: panel-only components — their launchers are the
         Tweaks/Dev chips in the status bar, and each panel anchors itself
         above the footer (no FAB rail any more). -->
    <app-tweaks-panel />
    <app-dev-panel />
  `,
  styles: [
    `
      /* The workspace's middle column: the active tab content in the 1fr row,
         the bottom tool window (when open) in the auto row underneath. The tab
         content components are display:contents hosts, so their roots become
         the grid children directly. */
      .center-col {
        display: grid;
        grid-template-rows: minmax(0, 1fr) auto;
        min-width: 0;
        min-height: 0;
        overflow: hidden;
      }

    `,
  ],
})
export class ShellComponent {
  readonly ui = inject(UiStore);
  readonly settings = inject(SettingsStore);
  readonly extensions = inject(ExtensionsStore);
  readonly toolWindow = inject(ToolWindowStore);
  readonly deck = inject(DeckService);
  private readonly dialog = inject(KjDialogService);

  constructor() {
    // Modals run on kj's dialog service — it owns the scrim, the focus trap,
    // the scroll lock, Esc and outside-click. The stores stay the single source
    // of truth for what's open (every existing call site keeps working).
    this.bindModal(() => this.ui.spawning(), SpawnModalComponent);
    this.bindModal(() => this.ui.addingProject(), AddProjectModalComponent);
    this.bindModal(() => this.ui.creatingTicket(), NewTicketModalComponent);
    this.bindModal(() => this.ui.deletingWorktree(), DeleteWorktreeModalComponent);
    this.bindModal(() => this.ui.editingAgent(), EditAgentModalComponent);
    this.bindModal(() => this.settings.open(), SettingsModalComponent);
    this.bindModal(() => this.settings.whatsNewOpen(), WhatsNewModalComponent);
    this.bindModal(() => this.extensions.open(), ExtensionsModalComponent);
    this.bindModal(() => this.ui.feedbackOpen(), FeedbackModalComponent);

    // Route OS file drops (absolute paths) into the terminal / prompt under the
    // drop point. Started here — the shell is the app's root UI surface.
    inject(FileDropService).start();
    // Global keybindings (command palette, Search Everywhere, recent files…)
    // dispatch from the command registry — one window-level listener.
    inject(CommandRegistryService).start();
    // A0.2: publish the PTY interest set (stream/digest/none per agent) to the
    // backend whenever the visible surfaces change — tab switch, pane layout,
    // overview card visibility, window hidden/shown.
    inject(InterestService).start();
    inject(LspDocSyncService).start();
    inject(LspAutoStartService).start();
    // Re-check for releases while the app RUNS (poll + on focus). The startup
    // check happens once on the splash screen, so without this an instance that
    // booted before a release shipped would only notice it after a restart.
    inject(UpdateWatcherService).start();
    // ADE-12: back on a new build, the digest of every release skipped.
    inject(UpdateDigestService).start();
    // Platform plan 05: harness sessions on this machine's node and, when
    // signed in, on the account's other machines — for the deck and Needs you.
    inject(HarnessFleetService).start();
    // Plan 14 step 2: the join this computer's answer (or a dev build) asks for.
    inject(CloudJoinService);
  }

  /**
   * Mirrors a store flag onto a KjDialog. Opening is one-way from the store;
   * closing works from either side — a store close dismisses the overlay here,
   * and an overlay close (Esc, outside-click) destroys the modal component,
   * whose own onDestroy clears the flag. So the two can never drift.
   */
  private bindModal<T>(open: () => unknown, component: Type<T>): void {
    let ref: KjDialogRef<T> | null = null;
    effect(() => {
      // Read the flag INSIDE the reactive context so the effect tracks it...
      const shouldBeOpen = !!open();
      // ...but open/close OUTSIDE it. Constructing the dialog component runs
      // its constructor, and every one of these modals calls effect() there —
      // which throws NG0602 ("effect() cannot be called from within a reactive
      // context") when it happens inside this effect. The dialog then mounted
      // with none of its own effects wired, so it rendered as an empty shell.
      untracked(() => {
        if (shouldBeOpen) {
          ref ??= this.dialog.open<T>(component);
        } else if (ref) {
          const closing = ref;
          ref = null;
          closing.close();
        }
      });
    });
  }
}
