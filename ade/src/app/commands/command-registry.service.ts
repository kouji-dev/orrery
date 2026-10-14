import { computed, inject, Injectable, Signal, signal } from "@angular/core";
import { KjOverlayStack } from "@kouji-ui/core";
import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { SettingsStore } from "../settings/settings.store";
import { ExtensionsStore } from "../extensions/extensions.store";
import { EditsStore } from "../stores/edits.store";
import { UiStore } from "../ui/ui.store";
import { FileSaveService } from "../workspace/file-save.service";
import { TabCloseGuardService } from "../workspace/tab-close-guard.service";
import { PaneLeaf, PaneNode } from "../workspace/pane-model";
import { ToolWindowStore } from "../tool-window/tool-window.store";
import { EditorNavService } from "./editor-nav.service";
import { matchBinding } from "./fuzzy";
import { type KeymapPreset, resolveBinding } from "./keymap-presets";
import { DeckService } from "../deck/deck.service";
import { DeckDialogsService } from "../deck/deck-dialogs.service";
import { GitDialogsService } from "../workspace/git/git-dialogs";
import { NeedsYouService } from "../needs-you/needs-you.service";
import { NavHistoryService } from "./nav-history.service";
import { DevPanelStore } from "../dev-tools/dev-panel.store";

/** One registered app action (roadmap B2.2). Everything the palette, Search
 *  Everywhere and the keybinding dispatcher know comes from this record. */
export interface AppCommand {
  id: string;
  label: string;
  group: string;
  icon: string;
  /** Binding like "Ctrl+Shift+p" ("Mod" = Cmd on mac)"Shift Shift" is special. */
  kbd?: string;
  /** Secondary binding (e.g. the IntelliJ variant of the same action). */
  kbdAlt?: string;
  danger?: boolean;
  /** Enablement — computed at registry-build time from live signals. */
  enabled: boolean;
  /** False: the command does not exist right now for the KEYBOARD (another
   *  surface owns the key — the deck's j/k only while the deck shows, the
   *  queue's N while the queue is open). The key passes through untouched. */
  active?: boolean;
  /** Where the binding lives, for clash detection: "deck" bindings only clash
   *  with other deck bindings (Alt+N is "next blocked" there, the queue elsewhere). */
  scope?: "deck";
  /** False: a modifier chord that must not fire from a text field (Ctrl+Enter
   *  submits forms and chats; the commit waits for a non-input focus). */
  inInputs?: boolean;
  /** Effective "fires inside a focused terminal" flag (the steal list). A
   *  user toggle in Settings → Keymap overrides the default; the default is
   *  true only for Ctrl/Mod+Shift chords (classic terminal encoding cannot
   *  even deliver most of them distinctly) and the blessed Search Everywhere.
   *  Everything else flows to the PTY untouched — the program inside may
   *  have bindings of its own we cannot know about. */
  terminal?: boolean;
  /** The Settings → Keymap toggle, when the user set one (wins over the binding rule). */
  terminalUser?: boolean;
  run: () => void;
}

export type OverlayKind = "palette" | "search" | "goto" | "find" | "peek";
export interface OverlayState {
  kind: OverlayKind;
  /** Initial Search-Everywhere tab (e.g. "files" for Go to File). */
  tab?: string;
}

/** Double-shift window (ms) for Search Everywhere. */
const DOUBLE_SHIFT_MS = 380;

/** Default steal-list rule (VS Code's `commandsToSkipShell` model): inside a
 *  terminal only these app chords fire; everything else reaches the PTY —
 *  the program inside (a shell's readline, Claude Code's own bindings) may
 *  need any chord, and the two sides must never BOTH execute one keypress. */
export function terminalDefaultOf(cmd: Pick<AppCommand, "id" | "kbd" | "kbdAlt">): boolean {
  return stealsInTerminal(cmd.kbd) || stealsInTerminal(cmd.kbdAlt);
}

/** Does this one binding fire from a focused terminal by default? Only a
 *  Ctrl/Mod+Shift chord: classic terminal encoding cannot deliver most of
 *  them distinctly, so no PTY program can be relying on one. */
export function stealsInTerminal(binding?: string): boolean {
  const l = binding?.toLowerCase() ?? "";
  return l.includes("shift+") && (l.includes("ctrl+") || l.includes("mod+"));
}

/**
 * The command registry + global keybinding dispatcher (roadmap B2.2). Every
 * palette-reachable action registers here once; the palette and Search
 * Everywhere render FROM this list, and one window-level capture listener
 * drives every binding (plus double-shift). Start once from the shell.
 */
@Injectable({ providedIn: "root" })
export class CommandRegistryService {
  private ui = inject(UiStore);
  private settings = inject(SettingsStore);
  private extensions = inject(ExtensionsStore);
  private runtime = inject(AgentRuntimeService);
  private agentActions = inject(AgentActionsService);
  private work = inject(AgentWorkStore);
  private projects = inject(ProjectActionsService);
  private overlayStack = inject(KjOverlayStack);
  private editorNav = inject(EditorNavService);
  private toolWindow = inject(ToolWindowStore);
  private saver = inject(FileSaveService);
  private edits = inject(EditsStore);
  private closeGuard = inject(TabCloseGuardService);
  private deck = inject(DeckService);
  private deckDialogs = inject(DeckDialogsService);
  private gitDialogs = inject(GitDialogsService);
  private devPanel = inject(DevPanelStore);
  private history = inject(NavHistoryService);
  private needs = inject(NeedsYouService);

  /** The open overlay (null = none). */
  readonly overlay = signal<OverlayState | null>(null);

  private lastShift = 0;
  private shiftArmed = false;
  private started = false;

  open(kind: OverlayKind, tab?: string): void {
    this.overlay.set({ kind, tab });
  }
  close(): void {
    this.overlay.set(null);
  }

  /** Overlay kinds whose shell IS a `<kj-command-palette>`, and therefore
   *  occupies one level of kouji's overlay stack themselves. The rest (Search
   *  Everywhere included) are the hand-rolled `OverlayShellComponent` and
   *  register nothing — counting one of them here made its open scope select
   *  look like the overlay's own level, so the first Escape closed the whole
   *  overlay and orphaned the listbox (e2e overlay-stacking, 2026-09-15). */
  private static readonly PALETTE_BACKED: ReadonlySet<OverlayKind> = new Set<OverlayKind>(["palette"]);

  /** Is a kouji overlay open ABOVE the one we own? (see the Escape handler) */
  private nestedOverlayOpen(): boolean {
    const kind = this.overlay()?.kind;
    if (!kind) return false;
    const own = CommandRegistryService.PALETTE_BACKED.has(kind) ? 1 : 0;
    return this.overlayStack.stackSize > own;
  }

  /** The active pane leaf currently showing a file (drives Go to Line). */
  readonly activeFileLeaf: Signal<PaneLeaf | null> = computed(() => {
    const root = this.ui.paneRoots()[this.ui.activeTab()];
    if (!root) return null;
    const scope = this.ui.scopeAgentId();
    let fallback: PaneLeaf | null = null;
    let scoped: PaneLeaf | null = null;
    const walk = (n: PaneNode): void => {
      if (n.type === "leaf") {
        if (n.view === "file" && n.activeFile && n.agentId) {
          fallback ??= n;
          if (n.agentId === scope) scoped ??= n;
        }
        return;
      }
      walk(n.a);
      walk(n.b);
    };
    walk(root);
    return scoped ?? fallback;
  });

  /** Open `path` in `agentId`'s workspace, optionally jumping to a line. */
  openFileAt(agentId: string, path: string, line?: number, col = 1): void {
    this.ui.openFileInWorkspace(agentId, path);
    if (line && line > 0) this.editorNav.goTo(agentId, path, line, col);
  }

  /** The registry, rebuilt reactively (labels + enablement track live state). */
  readonly commands: Signal<AppCommand[]> = computed(() => {
    const ag = this.runtime.activeAgent();
    const proj = ag ? this.projects.projectOf(ag.projectId) : undefined;
    const branchTarget = proj?.branch ?? "main";
    const hasChanges = !!ag && this.work.changesFor(ag.id).data.length > 0;
    const activeTab = this.ui.activeTab();
    const tabKind = this.ui.activeTabKind();
    const fileLeaf = this.activeFileLeaf();
    const anyRunning = this.agentActions.anyRunning();
    const theme = this.ui.tweaks().theme;
    const dirtyCount = this.edits.dirtyKeys().size;
    const keymap = this.settings.settings().keymap;
    const keymapTerminal = this.settings.settings().keymapTerminal;
    const preset: KeymapPreset = this.settings.settings().keymapPreset === "intellij" ? "intellij" : "vscode";
    const face = this.deck.face();
    const overlayKind = this.overlay()?.kind ?? null;
    // Agent mode acts on the selected card; IDE mode on the scope agent.
    const card = face === "deck" ? this.deck.current() : null;
    const gitAg = face === "deck" ? this.deckDialogs.agentOf(card) : ag;
    const gitChanges = !!gitAg && this.work.changesFor(gitAg.id).data.length > 0;
    // Agent mode's sessions are harness sessions: their Commit / Push / Open file run on the node (decision 0051).
    const harnessCard = card?.chat ? card : null;
    const cardChanges = !!card && ((card.agentId ? this.work.changesFor(card.agentId).data.length : 0) || (this.deck.totals(card)?.files ?? 0)) > 0;

    const c = (
      cmd: Omit<AppCommand, "enabled"> & { enabled?: boolean },
    ): AppCommand => ({ ...cmd, enabled: cmd.enabled ?? true });

    return [
      // ---- navigate (design ADE-10: the VS Code preset's table) ----
      // T00 / T03: Ctrl+K is Search Everywhere; double Shift stays (the IntelliJ preset keeps only that).
      c({ id: "search.everywhere", label: "Search Everywhere", group: "Navigate", icon: "search", kbd: "Ctrl+k", kbdAlt: "Shift Shift", run: () => this.open("search") }),
      // Ctrl+Shift+P (fires inside a terminal too).
      c({ id: "palette.open", label: "Show All Commands", group: "Navigate", icon: "bolt", kbd: "Ctrl+Shift+p", run: () => this.open("palette") }),
      // T00 top bar: Back / Forward through places (mode, tab, agent). Not from inside an editor (Ctrl+[ is outdent there).
      c({ id: "nav.back", label: "Back", group: "Navigate", icon: "arrow-left", kbd: "Ctrl+[", inInputs: false, enabled: this.history.canBack(), run: () => this.history.back() }),
      c({ id: "nav.forward", label: "Forward", group: "Navigate", icon: "arrow-right", kbd: "Ctrl+]", inInputs: false, enabled: this.history.canForward(), run: () => this.history.forward() }),
      // Work the queue: the spec's bare N, only where nothing is typed and not
      // inside a terminal; Alt+N works from a writable surface too (Full IDE —
      // in the deck Alt+N is "next blocked"). Inactive while the queue is open:
      // there N belongs to the queue's own next/prev.
      c({ id: "queue.open", label: "Needs you", group: "Navigate", icon: "bell", kbd: "n", kbdAlt: "Alt+n", run: () => this.needs.togglePanel() }),
      c({ id: "queue.peek", label: "Work the queue one by one", group: "Navigate", icon: "bell", active: overlayKind !== "peek", run: () => this.open("peek") }),
      c({ id: "files.recent", label: "Recent Files", group: "Navigate", icon: "clock", kbd: "Ctrl+e", enabled: !!ag, run: () => this.open("search", "files") }),
      c({ id: "goto.line", label: "Go to Line…", group: "Navigate", icon: "enter", kbd: "Ctrl+l", enabled: !!fileLeaf, run: () => this.open("goto") }),
      c({ id: "goto.file", label: "Go to File…", group: "Navigate", icon: "file", kbd: "Ctrl+p", kbdAlt: "Ctrl+Shift+o", enabled: !!ag, run: () => this.open("search", "files") }),
      c({ id: "goto.symbol", label: "Go to Symbol…", group: "Navigate", icon: "box", kbd: "Ctrl+Shift+s", kbdAlt: "Ctrl+Alt+Shift+o", enabled: !!ag, run: () => this.open("search", "symbols") }),
      c({ id: "view.orchestrator", label: "Open Orchestrator", group: "Navigate", icon: "grid", kbd: "Ctrl+1", run: () => { this.deck.setFace("ide"); this.ui.selectTab("orchestrator"); } }),
      c({ id: "view.backlog", label: "Open Backlog", group: "Navigate", icon: "archive", kbd: "Ctrl+2", run: () => { this.deck.setFace("ide"); this.ui.openBacklog(); } }),
      c({ id: "view.face", label: face === "deck" ? "Switch to IDE mode" : "Switch to Agent mode", group: "Navigate", icon: face === "deck" ? "code" : "bot", kbd: "Alt+d", run: () => this.deck.switchFace(face === "deck" ? "ide" : "deck") }),
      // platform plan 05: a chat on the harness — the picker opens first.
      c({ id: "chat.open", label: "New Harness Chat…", group: "Navigate", icon: "chat", run: () => { this.deck.setFace("ide"); this.ui.openChat(); } }),
      c({
        id: "tab.close", label: "Close Tab", group: "Navigate", icon: "x", kbd: "Ctrl+w",
        active: face === "ide",
        enabled: tabKind !== "orchestrator" && activeTab !== "backlog",
        run: () => this.closeGuard.requestClose(activeTab),
      }),

      // ---- Agent mode (App-01): only while Agent mode shows ----
      c({ id: "deck.next", label: "Agent mode: Next Session", group: "Agent mode", icon: "chevronD", kbd: "j", scope: "deck", active: face === "deck", run: () => this.deck.walk(1) }),
      c({ id: "deck.prev", label: "Agent mode: Previous Session", group: "Agent mode", icon: "chevsUp", kbd: "k", scope: "deck", active: face === "deck", run: () => this.deck.walk(-1) }),
      c({ id: "deck.nextBlocked", label: "Agent mode: Next Blocked Session", group: "Agent mode", icon: "bell", kbd: "Alt+n", scope: "deck", active: face === "deck", run: () => this.deck.nextBlocked() }),
      c({ id: "deck.openIde", label: "Agent mode: Open in IDE mode", group: "Agent mode", icon: "columns-3", scope: "deck", active: face === "deck", enabled: !!this.deck.current(), run: () => this.deck.openInIde() }),
      // T00: ⌥C cycles the changes column (collapsed → column → with the diff), E expands, O opens any file.
      c({ id: "deck.changes", label: "Agent mode: Changes", group: "Agent mode", icon: "diff", kbd: "Alt+c", scope: "deck", active: face === "deck", enabled: !!card, run: () => this.deck.cycleChanges() }),
      c({ id: "deck.expand", label: "Agent mode: Expand the Changes", group: "Agent mode", icon: "maximize", kbd: "e", scope: "deck", active: face === "deck", enabled: cardChanges, run: () => this.deck.expand() }),
      c({ id: "deck.openFile", label: "Agent mode: Open a File", group: "Agent mode", icon: "file", kbd: "o", scope: "deck", active: face === "deck", enabled: !!harnessCard || !!this.deckDialogs.agentOf(card), run: () => this.deckDialogs.openFiles(card) }),

      // ---- search ----
      c({ id: "find.inFiles", label: "Find in Files", group: "Search", icon: "search", kbd: "Ctrl+Shift+f", enabled: !!ag || this.projects.all().length > 0, run: () => this.open("find") }),

      // ---- git (scope agent) ----
      // Commit / Push open their dialogs (T00), the same in both modes.
      c({ id: "git.commit", label: "Commit Changes…", group: "Git", icon: "commit", kbd: "Ctrl+Enter", inInputs: false, enabled: harnessCard ? cardChanges : gitChanges, run: () => (harnessCard ? this.deckDialogs.openCommit(harnessCard) : gitAg && this.gitDialogs.openCommit(gitAg.id)) }),
      c({ id: "git.push", label: "Push to origin…", group: "Git", icon: "push", kbd: "Ctrl+Shift+k", enabled: !!harnessCard || (!!gitAg && gitAg.commits > 0), run: () => (harnessCard ? this.deckDialogs.openPush(harnessCard) : gitAg && this.gitDialogs.openPush(gitAg.id)) }),
      c({ id: "git.rebase", label: `Rebase onto ${branchTarget} (AI)`, group: "Git", icon: "sparkles", kbd: "Ctrl+Shift+r", enabled: !!ag, run: () => ag && this.agentActions.act(ag.id, "rebase") }),
      c({ id: "git.merge", label: `Merge ${branchTarget} (AI)`, group: "Git", icon: "merge", kbd: "Ctrl+Shift+m", enabled: !!ag, run: () => ag && this.agentActions.act(ag.id, "merge") }),
      c({ id: "git.discard", label: "Discard Changes", group: "Git", icon: "discard", danger: true, enabled: hasChanges, run: () => ag && this.agentActions.act(ag.id, "discard") }),

      // ---- git tool window (bottom dock) ----
      c({ id: "git.graph", label: "Show Commit Graph", group: "Git", icon: "graph", kbd: "Ctrl+g", kbdAlt: "Ctrl+Shift+g", run: () => this.toolWindow.toggle("graph") }),
      c({ id: "git.branches", label: "Branches & Remotes", group: "Git", icon: "branch", kbd: "Ctrl+Shift+b", run: () => this.toolWindow.toggle("branches") }),
      c({ id: "git.localHistory", label: "Local History", group: "Git", icon: "clock", run: () => this.toolWindow.toggle("history") }),

      // ---- agents ----
      c({ id: "agent.spawn", label: "Spawn Agent…", group: "Agents", icon: "bolt", kbd: "Ctrl+Shift+n", run: () => this.ui.openSpawn(ag?.projectId ?? this.projects.all()[0]?.id ?? null) }),
      c({
        id: "agent.pauseResume",
        label: ag?.status === "running" ? `Pause ${ag.name}` : `Run ${ag?.name ?? "Agent"}`,
        group: "Agents", icon: ag?.status === "running" ? "pause" : "play",
        enabled: !!ag, run: () => ag && this.agentActions.toggleRun(ag),
      }),
      c({ id: "agent.runAll", label: anyRunning ? "Pause All Agents" : "Run All Agents", group: "Agents", icon: anyRunning ? "pause" : "play", run: () => this.agentActions.toggleRunAll() }),
      c({ id: "agent.terminal", label: "Open Agent Terminal", group: "Agents", icon: "terminal", enabled: !!ag, run: () => ag && (this.deck.setFace("ide"), this.ui.openAgent(ag.id, "terminal")) }),
      c({ id: "agent.diff", label: "Review Agent Diff", group: "Agents", icon: "diff", enabled: !!ag, run: () => ag && (this.deck.setFace("ide"), this.ui.openAgent(ag.id, "diff")) }),
      c({ id: "agent.delete", label: "Delete Worktree", group: "Agents", icon: "trash", danger: true, enabled: !!ag, run: () => ag && this.ui.openDeleteWorktree(ag.id) }),
      c({ id: "ticket.new", label: "New Ticket", group: "Agents", icon: "plus", run: () => this.ui.openTicketDraft() }),
      c({ id: "project.add", label: "Add Project…", group: "Agents", icon: "folderOpen", run: () => this.ui.openAddProject() }),
      // v2 project tab: the main worktree as a workspace (shell + diff + files)
      c({
        id: "project.workspace", label: "Open Project Workspace", group: "Agents", icon: "columns-3",
        enabled: this.projects.all().length > 0,
        run: () => { this.deck.setFace("ide"); this.ui.openProject(ag?.projectId ?? this.projects.all()[0].id); },
      }),

      // ---- editor ----
      c({
        id: "file.save", label: "Save All", group: "Editor", icon: "file", kbd: "Ctrl+s",
        // JetBrains semantics: Ctrl+S writes EVERY dirty buffer. Enabled with a
        // file tab active OR any dirty buffer anywhere — a clean workspace
        // saves as a silent no-op, so Ctrl+S never flashes "unavailable"
        enabled: !!fileLeaf?.activeFile || dirtyCount > 0,
        run: () => void this.saver.saveAll(),
      }),

      // ---- workspace ----
      c({ id: "ws.splitRight", label: "Split Terminal Right", group: "Workspace", icon: "splitCol", kbd: "Ctrl+\\", active: face === "ide", enabled: !!ag && tabKind !== "orchestrator", run: () => ag && this.ui.splitTerminal(ag.id, "v") }),
      c({ id: "ws.splitDown", label: "Split Terminal Down", group: "Workspace", icon: "splitRow", active: face === "ide", enabled: !!ag && tabKind !== "orchestrator", run: () => ag && this.ui.splitTerminal(ag.id, "h") }),
      c({ id: "view.tweaks", label: "Tweaks — theme, layout, motion", group: "Workspace", icon: "sparkle", run: () => this.ui.tweaksOpen.set(!this.ui.tweaksOpen()) }),
      c({ id: "ws.sidebar", label: "Toggle Compact Sidebar", group: "Workspace", icon: "columns-3", kbd: "Ctrl+b", run: () => this.ui.toggleSidebarCompact() }),
      c({ id: "ws.theme", label: `Switch to ${theme === "dark" ? "Light" : "Dark"} Theme`, group: "Workspace", icon: theme === "dark" ? "sun" : "moon", run: () => this.ui.toggleTheme() }),

      // ---- tools ----
      c({ id: "tools.perf", label: "Performance & Process Tree", group: "Tools", icon: "cpu", kbd: "Ctrl+Shift+u", run: () => this.devPanel.openResources() }),
      c({ id: "settings.open", label: "Settings", group: "Tools", icon: "settings", kbd: "Ctrl+,", run: () => this.settings.openModal() }),
      c({ id: "settings.keymapPreset", label: "Keymap Preset…", group: "Tools", icon: "bolt", run: () => this.settings.openModal("keymap") }),
      c({ id: "settings.cloud", label: "Sign in to Orrery Cloud…", group: "Tools", icon: "globe", run: () => this.settings.openModal("cloud") }),
      c({ id: "extensions.open", label: "Extensions", group: "Tools", icon: "puzzle", kbd: "Ctrl+Shift+x", run: () => this.extensions.openModal() }),
      c({ id: "app.whatsNew", label: "What's New", group: "Tools", icon: "flag", run: () => this.settings.openWhatsNew() }),
    ].map((cmd) => {
      // B6.2 keymap: the preset (ADE-10), then a user override, replace the
      // default binding. Applied HERE so the dispatcher, palette chips, Search
      // Everywhere and the Keymap settings rows all see the same binding.
      const b = resolveBinding(cmd.id, cmd, preset, keymap);
      const eff: AppCommand = { ...cmd, kbd: b.kbd, kbdAlt: b.kbdAlt };
      if (!eff.kbdAlt) delete eff.kbdAlt;
      if (!eff.kbd) delete eff.kbd;
      // terminal steal list: user toggle wins, else derive from the binding
      const user = keymapTerminal[cmd.id];
      return { ...eff, terminal: user ?? terminalDefaultOf(eff), ...(user === undefined ? {} : { terminalUser: user }) };
    });
  });


  /** Install the global key listener (idempotent; call from the shell). */
  start(): void {
    if (this.started) return;
    this.started = true;
    window.addEventListener("keydown", this.onKeydown, true);
  }

  /** Remove it again (specs; a shell torn down). */
  stop(): void {
    if (!this.started) return;
    this.started = false;
    window.removeEventListener("keydown", this.onKeydown, true);
  }

  /** B6.2: true while the Keymap settings row is recording a chord — the
   *  dispatcher must not RUN the chord being recorded. */
  readonly captureMode = signal(false);

  private onKeydown = (e: KeyboardEvent): void => {
    if (this.captureMode()) return; // the keymap recorder owns this keystroke
    const target = e.target as HTMLElement | null;
    const tag = target?.tagName ?? "";
    const typing = tag === "INPUT" || tag === "TEXTAREA" || !!target?.isContentEditable;
    // xterm routes keys through a hidden helper textarea — the shell keeps the
    // TERMINAL_RESERVED plain-Ctrl chords; every other registered binding wins.
    const inTerminal = !!target?.classList?.contains("xterm-helper-textarea");

    // double-shift → Search Everywhere. Disabled while typing (like the
    // design) EXCEPT inside a terminal: bare Shift emits no bytes, so it is
    // the one app chord no PTY program can possibly want — always available.
    if (e.key === "Shift" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      // HOLDING Shift auto-repeats keydown (Windows: after ~500 ms, then every
      // ~30 ms) — those are not presses. Ignore them outright, or a held Shift
      // opened the overlay on its own.
      if (e.repeat) return;
      const now = Date.now();
      if ((!typing || inTerminal) && this.shiftArmed && now - this.lastShift < DOUBLE_SHIFT_MS) {
        this.shiftArmed = false;
        e.preventDefault();
        this.open("search");
        return;
      }
      this.lastShift = now;
      this.shiftArmed = true;
      return;
    }
    this.shiftArmed = false;

    if (e.key === "Escape" && this.overlay()) {
      // A kouji overlay opened from INSIDE ours (a scope select's listbox, a
      // confirm popup) is the topmost one, and the library closes just that
      // one on Escape. This window-level handler must not fire then, or the
      // first Escape would take the whole overlay down with it.
      if (!this.nestedOverlayOpen()) {
        e.preventDefault();
        e.stopPropagation();
        this.close();
      }
      return;
    }

    // Several commands may share a key in different places (ADE-10: Alt+N is
    // "next blocked" in the deck, the queue elsewhere). The first ACTIVE one
    // whose binding matches, and which may fire from where the focus is, wins;
    // an inactive one lets the key through untouched.
    const bare = !(e.ctrlKey || e.metaKey || e.altKey);
    // A kouji dialog of the app's own (the Expand review, Commit, Open a file)
    // owns the bare keys while it is open: its N / P / [ / ] are not the
    // queue's or the rail's.
    if (bare && !this.overlay() && this.overlayStack.stackSize > 0 && document.querySelector("kj-dialog-shell")) return;
    const onEditorSurface = !!target?.closest?.("app-pane-node, app-file-view, .monaco-editor");
    let disabled: AppCommand | null = null;
    // A scoped binding (the deck's) outranks a global one on the same key.
    const all = this.commands();
    for (const cmd of [...all.filter((c) => c.scope), ...all.filter((c) => !c.scope)]) {
      if (cmd.active === false) continue;
      const kbds = [cmd.kbd, cmd.kbdAlt].filter((k): k is string => !!k && k !== "Shift Shift");
      const hit = kbds.find((k) => matchBinding(e, k));
      if (!hit) continue;
      // while typing, only modifier chords may fire (and not the ones that
      // belong to forms, like Ctrl+Enter); inside a terminal only the
      // steal-listed binding does (Settings → Keymap toggle, else a
      // Ctrl/Mod+Shift chord). The plain return leaves the event untouched, so
      // a non-stolen chord reaches the PTY exactly as typed: EXCLUSIVE
      // delivery, never both.
      if (typing && !(e.ctrlKey || e.metaKey)) return;
      if (typing && !inTerminal && cmd.inInputs === false) return;
      // A bare key (ADE-10's N, the deck's j / k) never fires from inside an
      // open file or pane: a preview, a blame view, an image look idle but sit
      // where the person types (the regression a bare `n` once caused).
      if (bare && onEditorSurface) return;
      if (inTerminal && !(cmd.terminalUser ?? stealsInTerminal(hit))) return;
      if (!cmd.enabled) {
        disabled ??= cmd;
        continue;
      }
      e.preventDefault();
      e.stopPropagation();
      cmd.run();
      return;
    }
    if (disabled) {
      e.preventDefault();
      e.stopPropagation();
      this.ui.flash(disabled.label + " — not available here");
    }
  };
}

export { WorkspaceFilesService } from "./workspace-files.service";
