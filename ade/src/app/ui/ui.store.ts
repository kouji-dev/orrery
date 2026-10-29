import { computed, effect, Injectable, signal } from "@angular/core";
import { AGENT_TOOLS, ORG } from "../data";
import { ChatTabTarget, ContextMenuState, GitView, GridRange, MenuItem, Tab, Tweaks, VizMode } from "../models";
import {
  dropAgent,
  firstLeafOf,
  group,
  leaf,
  openFileInLeaf,
  openFilePreviewInLeaf,
  PaneNode,
  PaneView,
  setAgentView,
  splitLeaf,
  syncPaneSeq,
  treeAgentIds,
} from "../workspace/pane-model";

/** Bounds of the changed-file column, shared by every diff surface. */
export const DIFF_LIST_MIN = 160; // px — narrowest the file list may get
export const DIFF_LIST_MAX = 520; // px — widest before the diff body is cramped
export const DIFF_LIST_DEFAULT = 300;

const TWEAK_DEFAULTS: Tweaks = {
  theme: "dark",
  density: "regular",
  defaultViz: "grid",
  motion: true,
};

/** The layout slice of the persisted workspace document (WorkspaceStore owns
 *  loading/saving; this is what {@link UiStore.restoreWorkspace} applies). */
export interface WorkspaceLayout {
  tabs: Tab[];
  activeTab: string;
  scopeAgentId: string | null;
  paneRoots: Record<string, PaneNode>;
  gitViews?: Record<string, GitView | null>;
  diffSelections?: Record<string, string | null>;
  diffDirOpen?: Record<string, Record<string, boolean>>;
  diffTreeMode?: boolean;
  diffListWidth?: number | null;
  sidebarCompact?: boolean;
  sidebarFilesH?: number | null;
  sidebarFilesCollapsed?: boolean;
  sidebarByRepo?: boolean;
  sidebarShowArchived?: boolean;
  archivedAgents?: string[];
  filesRootOverride?: Record<string, string>;
}

const TWEAKS_KEY = "orrery.tweaks";
function loadTweaks(): Tweaks {
  try {
    const saved = JSON.parse(localStorage.getItem(TWEAKS_KEY) || "null");
    return saved ? { ...TWEAK_DEFAULTS, ...saved } : { ...TWEAK_DEFAULTS };
  } catch {
    return { ...TWEAK_DEFAULTS };
  }
}

/**
 * Pure UI / shell state: theme + tweaks, workspace tabs, transient modal flags,
 * the context menu, the toast, and the global run toggle. No domain logic — it
 * depends on nothing else, so every other service can safely use it.
 */
@Injectable({ providedIn: "root" })
export class UiStore {
  readonly tweaks = signal<Tweaks>(loadTweaks());
  readonly viz = signal<VizMode>(TWEAK_DEFAULTS.defaultViz);
  /** Recency bucket shown by the grid view. Lives here, like `viz`, because the
   *  overview component is destroyed on every tab switch — component-local
   *  state would snap back to "This week" each time the user came back. */
  readonly gridRange = signal<GridRange>("week");

  readonly tabs = signal<Tab[]>([{ id: "backlog", kind: "backlog" }]);
  readonly activeTab = signal<string>("backlog");
  // the "focused" agent within the active tab — drives the sidebar highlight and
  // the right panel scope. A tab can tile several agents; this is the live one.
  readonly scopeAgentId = signal<string | null>(null);

  // Active git-inspection view per agent (commit / range / file-history). Set
  // when the user picks a commit from the graph panel; the agent's diff
  // pane renders it in place of the working-tree diff. null = working changes.
  // Public: the WorkspaceStore persists/hydrates it.
  readonly gitViews = signal<Record<string, GitView | null>>({});
  gitViewFor(agentId: string): GitView | null {
    return this.gitViews()[agentId] ?? null;
  }
  setGitView(agentId: string, view: GitView | null): void {
    this.gitViews.update((m) => ({ ...m, [agentId]: view }));
    // The inspection view only renders inside the agent's DIFF pane (pane-node
    // shows <app-agent-git-view> in the diff branch). Picking a commit/range
    // from the right panel while that pane sits in terminal mode would set this
    // state but show nothing — so when OPENING (non-null), bring the agent's
    // pane into diff view (reusing/activating its tab, same path as "Review
    // diff"). Closing (null) leaves the current pane mode untouched.
    if (view) this.openAgent(agentId, "diff");
  }

  // Selected file in the agent's working-tree diff, per agent. Lives here (not
  // in DiffViewComponent) because the pane destroys the diff view on every tab
  // switch — component-local selection would reset to the first changed file.
  // Public: the WorkspaceStore persists/hydrates it.
  readonly diffSelections = signal<Record<string, string | null>>({});

  // Folder open state of the diff tree, per agent (path → false = collapsed;
  // absent = open, the default). Same reasoning as diffSelections: the pane
  // destroys the diff view on tab switch, so this must outlive the component.
  // Public: the WorkspaceStore persists/hydrates it.
  readonly diffDirOpen = signal<Record<string, Record<string, boolean>>>({});
  diffDirOpenFor(agentId: string): Record<string, boolean> {
    return this.diffDirOpen()[agentId] ?? {};
  }
  toggleDiffDir(agentId: string, path: string): void {
    this.diffDirOpen.update((m) => {
      const cur = m[agentId] ?? {};
      return { ...m, [agentId]: { ...cur, [path]: !(cur[path] !== false) } };
    });
  }

  // Tree vs Flat mode of the diff file list — a global view preference like
  // diffListWidth. Public: the WorkspaceStore persists/hydrates it.
  readonly diffTreeMode = signal(true);

  // Width of the diff panel's file list (px), user-resized via the separator.
  // null = the view's default. Global (not per agent) — a width preference,
  // not workspace content. Public: the WorkspaceStore persists/hydrates it.
  // ONE width for every diff surface: resize the compare view's column and the
  // working-changes list follows, because they are the same list.
  readonly diffListWidth = signal<number | null>(null);
  /** That width, resolved and clamped — what the grids actually bind. */
  readonly diffListW = computed(() => {
    const w = this.diffListWidth();
    return w == null ? DIFF_LIST_DEFAULT : Math.min(DIFF_LIST_MAX, Math.max(DIFF_LIST_MIN, w));
  });
  diffSelectionFor(agentId: string): string | null {
    return this.diffSelections()[agentId] ?? null;
  }
  setDiffSelection(agentId: string, path: string | null): void {
    this.diffSelections.update((m) => ({ ...m, [agentId]: path }));
  }

  private tabSeq = 0;
  private newTabId(): string {
    return "tab" + ++this.tabSeq;
  }

  /** Computed kind of the currently active tab (defaults to "backlog"). */
  readonly activeTabKind = computed<string>(() => {
    const id = this.activeTab();
    return this.tabs().find((t) => t.id === id)?.kind ?? "backlog";
  });

  /** The ticketId of the active tab when its kind is "ticket", else null. */
  readonly activeTicketId = computed<string | null>(() => {
    const id = this.activeTab();
    const tab = this.tabs().find((t) => t.id === id);
    return tab?.kind === "ticket" ? (tab.ticketId ?? null) : null;
  });

  /** Signal for the ticket to dispatch (read by the spawn modal in Phase 7). */
  readonly spawnTicketId = signal<string | null>(null);

  readonly query = signal<string>("");
  readonly toast = signal<string>("");

  /** Tweaks panel visibility — toggled by its status-bar chip (design
   *  orrery-v2: the FAB rail is gone, the launcher lives in the footer). */
  readonly tweaksOpen = signal(false);

  readonly spawning = signal<{ project: string | null } | null>(null);
  readonly addingProject = signal<boolean>(false);
  readonly contextMenu = signal<ContextMenuState | null>(null);

  readonly org = ORG;
  readonly tools = AGENT_TOOLS;

  private toastTimer: ReturnType<typeof setTimeout> | null = null;

  /** Agents whose terminals were live when "Install & relaunch" ran — set by
   *  the WorkspaceStore's one-shot drain at boot; AgentRuntimeService continues
   *  their sessions on this launch. */
  updateResumeIds: string[] = [];

  /** Apply a persisted workspace layout. Called by WorkspaceStore.ready()
   *  BEFORE the shell renders (the splash route is the gate), so the first
   *  shell paint already shows the restored workspace. */
  restoreWorkspace(ws: WorkspaceLayout): void {
    if (!Array.isArray(ws.tabs) || !ws.tabs.length || !ws.paneRoots) return;
    // the Orchestrator tab is gone (App-00 ide); a workspace saved with it drops it
    const tabs = ws.tabs.filter((t) => t.kind !== "orchestrator");
    if (!tabs.some((t) => t.kind === "backlog")) tabs.unshift({ id: "backlog", kind: "backlog" });
    this.tabs.set(tabs);
    this.paneRoots.set(ws.paneRoots);
    if (tabs.some((t) => t.id === ws.activeTab)) this.activeTab.set(ws.activeTab);
    this.scopeAgentId.set(ws.scopeAgentId ?? null);
    this.gitViews.set(ws.gitViews ?? {});
    this.diffSelections.set(ws.diffSelections ?? {});
    this.diffDirOpen.set(ws.diffDirOpen ?? {});
    this.diffTreeMode.set(ws.diffTreeMode ?? true);
    this.diffListWidth.set(ws.diffListWidth ?? null);
    this.sidebarCompact.set(ws.sidebarCompact ?? false);
    this.sidebarFilesH.set(ws.sidebarFilesH ?? null);
    this.sidebarFilesCollapsed.set(ws.sidebarFilesCollapsed ?? false);
    this.sidebarByRepo.set(ws.sidebarByRepo ?? false);
    this.sidebarShowArchived.set(ws.sidebarShowArchived ?? false);
    this.archivedAgents.set(ws.archivedAgents ?? []);
    this.filesRootOverride.set(ws.filesRootOverride ?? {});
    // fresh ids must not collide with restored "tabN"/"paneN" ids
    for (const t of ws.tabs) {
      const m = /^tab(\d+)$/.exec(t.id);
      if (m) this.tabSeq = Math.max(this.tabSeq, Number(m[1]));
    }
    syncPaneSeq(Object.values(ws.paneRoots));
  }

  constructor() {
    // reflect tweaks onto <html>; the accent is fixed by the design tokens
    effect(() => {
      const t = this.tweaks();
      const r = document.documentElement;
      // kouji's own `dark`/`light` themes key on those same attribute
      // values, so Orrery names its themes explicitly to avoid selecting
      // them by accident.
      r.setAttribute("data-theme", t.theme === "light" ? "paper" : "graphite");
      r.setAttribute("data-density", t.density);
      r.setAttribute("data-motion", t.motion ? "on" : "off");
    });
    // keep viz in sync with the default
    effect(() => this.viz.set(this.tweaks().defaultViz));
    // persist tweaks across sessions
    effect(() => {
      try {
        localStorage.setItem(TWEAKS_KEY, JSON.stringify(this.tweaks()));
      } catch {
        /* storage unavailable — ignore */
      }
    });
  }

  // ---- tweaks ----
  setTweak<K extends keyof Tweaks>(key: K, value: Tweaks[K]) {
    this.tweaks.update((t) => ({ ...t, [key]: value }));
  }
  toggleTheme() {
    this.setTweak("theme", this.tweaks().theme === "dark" ? "light" : "dark");
  }

  // ---- toast ----
  flash(msg: string) {
    this.toast.set(msg);
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => this.toast.set(""), 2600);
  }

  // ---- tabs ----
  // A tab id is NOT an agent id: an agent tab owns a pane tree (keyed in
  // `paneRoots`) that may tile several agents. `scopeAgentId` tracks the focused
  // one. Opening an agent reuses any tab already showing it, else makes a new tab.
  openAgent(agentId: string, pane?: string) {
    const view: PaneView = pane === "diff" || pane === "file" ? "diff" : "terminal";
    this.scopeAgentId.set(agentId);
    const roots = this.paneRoots();
    const existing = this.tabs().find(
      (tb) => tb.kind !== "orchestrator" && roots[tb.id] && treeAgentIds(roots[tb.id]).includes(agentId),
    );
    if (existing) {
      this.activeTab.set(existing.id);
      // An EXPLICIT pane request must win in the reused tab too — without this,
      // "Review diff" on a notification silently landed on the agent's terminal
      // whenever its tab already existed. Bare openAgent(id) calls (sidebar,
      // overview) pass no pane and keep whatever view the user had open.
      if (pane !== undefined) {
        this.paneRoots.update((m) => ({ ...m, [existing.id]: setAgentView(m[existing.id], agentId, view) }));
      }
      return;
    }
    const id = this.newTabId();
    this.paneRoots.update((m) => ({ ...m, [id]: leaf(agentId, view) }));
    this.tabs.update((prev) => [...prev, { id, kind: "agent" }]);
    this.activeTab.set(id);
  }
  /** v2: open (or focus) a project's workspace tab — the same pane tree as an
   *  agent tab, rooted at the MAIN worktree via the project pseudo-agent (the
   *  leaf's agentId IS the project id). */
  openProject(projectId: string, pane?: string) {
    const existing = this.tabs().find((t) => t.kind === "project" && t.projectId === projectId);
    if (existing) {
      this.activeTab.set(existing.id);
      if (pane !== undefined) {
        const view: PaneView = pane === "diff" ? "diff" : "terminal";
        this.paneRoots.update((m) => ({ ...m, [existing.id]: setAgentView(m[existing.id], projectId, view) }));
      }
      return;
    }
    const id = this.newTabId();
    const view: PaneView = pane === "diff" ? "diff" : "terminal";
    this.paneRoots.update((m) => ({ ...m, [id]: leaf(projectId, view) }));
    this.tabs.update((prev) => [...prev, { id, kind: "project", projectId }]);
    this.activeTab.set(id);
  }

  selectTab(id: string) {
    this.activeTab.set(id);
    const root = this.paneRoots()[id];
    if (root) {
      const ids = treeAgentIds(root);
      if (ids.length) this.scopeAgentId.set(ids[0]);
    }
  }
  setScope(agentId: string) {
    this.scopeAgentId.set(agentId);
  }
  closeTab(id: string) {
    // Backlog tab is a pinned singleton — never close it
    if (id === "backlog") return;
    this.tabs.update((prev) => prev.filter((x) => x.id !== id));
    this.paneRoots.update((m) => {
      const { [id]: _drop, ...rest } = m;
      return rest;
    });
    if (this.activeTab() === id) this.activeTab.set("backlog");
  }

  /** Remove an agent from every tab showing it: a tab tiling only this agent
   *  closes; a grouped tab just drops the agent's panes and lives on. */
  closeTabsForAgent(agentId: string) {
    const roots = this.paneRoots();
    for (const [tabId, root] of Object.entries(roots)) {
      const ids = treeAgentIds(root);
      if (!ids.includes(agentId)) continue;
      if (ids.length === 1) this.closeTab(tabId);
      else this.setRoot(tabId, dropAgent(root, agentId));
    }
    if (this.scopeAgentId() === agentId) this.scopeAgentId.set(null);
  }

  /** Open a harness chat tab (platform plan 05). With no target it shows the
   *  session picker; an existing tab for the same target is reused. */
  openChat(target?: ChatTabTarget) {
    const existing = this.tabs().find(
      (t) => t.kind === "chat" && (target ? t.chat?.address === target.address && t.chat?.via === target.via : !t.chat),
    );
    if (existing) {
      this.activeTab.set(existing.id);
      return existing.id;
    }
    const id = this.newTabId();
    this.tabs.update((prev) => [...prev, target ? { id, kind: "chat", chat: target } : { id, kind: "chat" }]);
    this.activeTab.set(id);
    return id;
  }

  /** Point a chat tab at a session (the picker's choice). */
  setChatTarget(tabId: string, target: ChatTabTarget | null) {
    this.tabs.update((prev) =>
      prev.map((t) => {
        if (t.id !== tabId) return t;
        if (!target) {
          const { chat: _drop, ...rest } = t;
          return rest;
        }
        return { ...t, chat: target };
      }),
    );
  }

  /** The active tab's chat target, when it is a chat tab. */
  readonly activeChat = computed<ChatTabTarget | null>(() => {
    const id = this.activeTab();
    const tab = this.tabs().find((t) => t.id === id);
    return tab?.kind === "chat" ? (tab.chat ?? null) : null;
  });

  /** Focus the always-present pinned backlog tab. */
  openBacklog() {
    this.activeTab.set("backlog");
  }

  /** One-shot "open this ticket IN edit mode" request, consumed by the ticket
   *  page. It is a signal rather than a tab field / input because the page owns
   *  its own `editing` linkedSignal keyed on ticketId: an input would re-seed
   *  (and re-enter edit mode) on every re-render, whereas the page reads this
   *  once and clears it. */
  readonly editTicketId = signal<string | null>(null);

  /** Open a ticket tab — reuse if one for this ticketId already exists. */
  openTicket(ticketId: string, edit = false) {
    // set BEFORE the tab exists/activates: the page's effect runs as soon as it
    // renders, so the request must already be there when it looks.
    this.editTicketId.set(edit ? ticketId : null);
    const existing = this.tabs().find(
      (t) => t.kind === "ticket" && t.ticketId === ticketId,
    );
    if (existing) {
      this.activeTab.set(existing.id);
      return;
    }
    const id = this.newTabId();
    this.tabs.update((prev) => [...prev, { id, kind: "ticket", ticketId }]);
    this.activeTab.set(id);
  }

  /** The "New ticket" dialog (Title, Notes, Project). */
  readonly creatingTicket = signal<boolean>(false);
  openNewTicket() {
    this.creatingTicket.set(true);
  }
  closeNewTicket() {
    this.creatingTicket.set(false);
  }

  /** Open a draft (new) ticket tab. */
  openTicketDraft() {
    const id = this.newTabId();
    this.tabs.update((prev) => [...prev, { id, kind: "ticket", ticketId: "draft" }]);
    this.activeTab.set(id);
  }

  /** Set spawnTicketId then open the spawn modal for the given project. */
  dispatchTicket(ticket: { id: string; projectId: string | null }) {
    this.spawnTicketId.set(ticket.id);
    this.openSpawn(ticket.projectId);
  }

  // ---- split-pane workspace ----
  // Each agent tab's workspace is a pane tree, keyed here by the tab id.
  readonly paneRoots = signal<Record<string, PaneNode>>({});
  /** Replace (or update via a fn) an agent tab's pane tree. */
  setRoot(tabId: string, root: PaneNode | ((prev: PaneNode) => PaneNode)) {
    this.paneRoots.update((m) => {
      const prev = m[tabId];
      const next = typeof root === "function" ? (prev ? root(prev) : prev) : root;
      return next ? { ...m, [tabId]: next } : m;
    });
  }

  // ---- tab grouping / tiling (driven by tab + pane drag-and-drop) ----
  /** Merge the src tab's tree into the dst tab as a side-by-side tile; drop src. */
  mergeTabs(srcId: string, dstId: string) {
    if (srcId === dstId) return;
    const roots = this.paneRoots();
    const srcRoot = roots[srcId];
    const dstRoot = roots[dstId];
    if (!srcRoot || !dstRoot) return;
    const merged = group(dstRoot, srcRoot);
    this.paneRoots.update((m) => {
      const { [srcId]: _drop, ...rest } = m;
      return { ...rest, [dstId]: merged };
    });
    this.tabs.update((prev) => prev.filter((t) => t.id !== srcId));
    this.activeTab.set(dstId);
    this.flash("grouped into tiled tab");
  }
  /** Add `agentId` as a new tiled terminal pane inside an existing tab. */
  addAgentToTab(agentId: string, tabId: string) {
    const root = this.paneRoots()[tabId];
    this.scopeAgentId.set(agentId);
    if (root && !treeAgentIds(root).includes(agentId)) {
      this.paneRoots.update((m) => ({ ...m, [tabId]: group(m[tabId], leaf(agentId, "terminal")) }));
      this.flash("added terminal to tab");
    }
    this.activeTab.set(tabId);
  }
  /** Reorder a tab in the strip, dropping it before/after the target tab. */
  /** Move an agent tab next to another tab. Orchestrator and Backlog are fixed:
   *  they never move, and nothing can land in front of them. */
  reorderTab(srcId: string, dstId: string, before: boolean) {
    this.tabs.update((prev) => {
      const src = prev.find((t) => t.id === srcId);
      if (!src || (src.kind ?? "agent") !== "agent") return prev;
      const arr = prev.filter((t) => t.id !== srcId);
      const idx = arr.findIndex((t) => t.id === dstId);
      if (idx < 0) return prev;
      let at = before ? idx : idx + 1;
      const fixedEnd = arr.filter((t) => t.kind === "orchestrator" || t.kind === "backlog").length;
      if (at < fixedEnd) at = fixedEnd;
      arr.splice(at, 0, src);
      return arr;
    });
  }
  /** Explode a grouped tab into one solo tab per agent. */
  ungroupTab(tabId: string) {
    const root = this.paneRoots()[tabId];
    if (!root) return;
    const ids = treeAgentIds(root);
    if (ids.length < 2) return;
    const made = ids.map((aid) => ({ id: this.newTabId(), aid }));
    this.tabs.update((prev) => {
      const idx = prev.findIndex((t) => t.id === tabId);
      if (idx < 0) return prev;
      const copy = [...prev];
      copy.splice(idx, 1, ...made.map((m) => ({ id: m.id, kind: "agent" as const })));
      return copy;
    });
    this.paneRoots.update((m) => {
      const { [tabId]: _drop, ...rest } = m;
      made.forEach((mm) => (rest[mm.id] = leaf(mm.aid, "terminal")));
      return { ...rest };
    });
    this.activeTab.set(made[0].id);
    this.flash("ungrouped");
  }
  /** Pull one agent out of a grouped tab into its own new tab beside it. */
  detachAgent(tabId: string, agentId: string) {
    const root = this.paneRoots()[tabId];
    if (!root) return;
    const ids = treeAgentIds(root);
    if (!ids.includes(agentId) || ids.length < 2) return;
    const nt = this.newTabId();
    this.tabs.update((prev) => {
      const idx = prev.findIndex((t) => t.id === tabId);
      if (idx < 0) return prev;
      const copy = [...prev];
      copy.splice(idx + 1, 0, { id: nt, kind: "agent" });
      return copy;
    });
    this.paneRoots.update((m) => ({ ...m, [tabId]: dropAgent(root, agentId), [nt]: leaf(agentId, "terminal") }));
    this.scopeAgentId.set(agentId);
    this.activeTab.set(nt);
  }

  // ---- sidebar compact rail ----
  // Public: the WorkspaceStore persists/hydrates it (survives restarts).
  readonly sidebarCompact = signal(false);
  toggleSidebarCompact() {
    this.sidebarCompact.update((v) => !v);
  }

  // ---- sidebar agents list (App-00 ide): grouping, archive ----
  // Public: the WorkspaceStore persists/hydrates them.
  /** Group the agents by repository instead of Running / Not running. */
  readonly sidebarByRepo = signal(false);
  /** Show the Archived group under the live ones. */
  readonly sidebarShowArchived = signal(false);
  /** Agent ids the user archived out of the list. UI-only: the agent and its
   *  worktree are untouched (no backend archive exists). */
  readonly archivedAgents = signal<string[]>([]);
  setArchived(agentId: string, archived: boolean) {
    this.archivedAgents.update((ids) => {
      const rest = ids.filter((x) => x !== agentId);
      return archived ? [...rest, agentId] : rest;
    });
  }

  // ---- sidebar files section (v2) ----
  // Height (px) of the files section, user-resized via the split handle;
  // null = the section's default. Public: WorkspaceStore persists/hydrates.
  readonly sidebarFilesH = signal<number | null>(null);
  /** Files section collapsed to its header strip alone. */
  readonly sidebarFilesCollapsed = signal(false);
  /** Explicit root-chip pick per tab (tabId → root key). Absent = the section
   *  follows the tab's own scope. Public: WorkspaceStore persists/hydrates. */
  readonly filesRootOverride = signal<Record<string, string>>({});
  setFilesRootOverride(tabId: string, rootKey: string | null): void {
    this.filesRootOverride.update((m) => {
      if (rootKey === null) {
        if (!(tabId in m)) return m;
        const { [tabId]: _drop, ...rest } = m;
        return rest;
      }
      return { ...m, [tabId]: rootKey };
    });
  }

  // ---- sidebar file tree → open the file as a tab INSIDE the agent's pane ----
  // Each file gets its own closable tab in the pane's file strip; re-opening an
  // already-open file just re-activates its tab.
  openFileInWorkspace(agentId: string, path: string) {
    this.openFileVia(agentId, path, openFileInLeaf);
  }

  /** v2 preview open (sidebar single-click): the file lands as the leaf's
   *  italic PREVIEW tab — the next preview replaces it; pinning keeps it. */
  openFilePreviewInWorkspace(agentId: string, path: string) {
    this.openFileVia(agentId, path, openFilePreviewInLeaf);
  }

  private openFileVia(
    agentId: string,
    path: string,
    open: (n: PaneNode, leafId: string, path: string) => PaneNode,
  ) {
    this.openAgent(agentId); // ensure the agent's tab exists + is active (keeps its view)
    const tabId = this.activeTab();
    this.paneRoots.update((m) => {
      const root = m[tabId];
      if (!root) return m;
      const leafId = firstLeafOf(root, agentId);
      if (!leafId) return m;
      return { ...m, [tabId]: open(root, leafId, path) };
    });
  }

  /** ADE-10 "Split Terminal Right / Down": a second terminal leaf for the
   *  agent beside (`v`) or under (`h`) its first leaf, in its tab. */
  splitTerminal(agentId: string, dir: "v" | "h") {
    this.openAgent(agentId);
    const tabId = this.activeTab();
    this.paneRoots.update((m) => {
      const root = m[tabId];
      if (!root) return m;
      const leafId = firstLeafOf(root, agentId);
      if (!leafId) return m;
      return { ...m, [tabId]: splitLeaf(root, leafId, dir, leaf(agentId, "terminal")) };
    });
  }

  /** v2 ⌥-click: open the file PINNED in a fresh split beside the agent's
   *  first leaf — the diff (or whatever the leaf showed) stays visible. */
  openFileInSplitWorkspace(agentId: string, path: string) {
    this.openAgent(agentId);
    const tabId = this.activeTab();
    this.paneRoots.update((m) => {
      const root = m[tabId];
      if (!root) return m;
      const leafId = firstLeafOf(root, agentId);
      if (!leafId) return m;
      const nl = leaf(agentId, "terminal");
      const split = splitLeaf(root, leafId, "v", nl);
      return { ...m, [tabId]: openFileInLeaf(split, nl.id, path) };
    });
  }

  // ---- context menu ----
  openMenu(e: MouseEvent, items: MenuItem[]) {
    e.preventDefault();
    e.stopPropagation();
    this.contextMenu.set({ x: e.clientX, y: e.clientY, items });
  }
  closeMenu() {
    this.contextMenu.set(null);
  }

  // ---- modal openers ----
  openSpawn(projectId: string | null) {
    this.spawning.set({ project: projectId });
  }
  closeSpawn() {
    this.spawning.set(null);
    this.clearSpawnTicket();
  }
  /** Clear the pending dispatch ticket (called once by the spawn modal on init,
   *  and automatically by closeSpawn so stale links don't leak). */
  clearSpawnTicket() {
    this.spawnTicketId.set(null);
  }
  openAddProject() {
    this.addingProject.set(true);
  }
  closeAddProject() {
    this.addingProject.set(false);
  }
  /** Agent id whose tool / model / effort is being edited (null = modal
   *  closed). Held by id, not by record: the agent's own signal keeps updating
   *  underneath the open dialog (status flips, a run ends) and a snapshot would
   *  go stale exactly where the dialog's running/idle branch reads it. */
  readonly editingAgent = signal<string | null>(null);
  openEditAgent(id: string) {
    this.editingAgent.set(id);
  }
  closeEditAgent() {
    this.editingAgent.set(null);
  }
  /** Agent id awaiting delete-worktree confirmation (null = modal closed). */
  readonly deletingWorktree = signal<string | null>(null);
  openDeleteWorktree(id: string) {
    this.deletingWorktree.set(id);
  }
  closeDeleteWorktree() {
    this.deletingWorktree.set(null);
  }
  /** "Send feedback" dialog, opened from the status bar. */
  readonly feedbackOpen = signal(false);
}
