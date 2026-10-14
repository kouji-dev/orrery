import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { Agent, Project } from "../models";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { AgentsStore } from "../stores/agents.store";
import { TicketsStore } from "../stores/tickets.store";
import { UiStore } from "../ui/ui.store";
import { ProjectGroupComponent } from "./project-group.component";
import { SidebarFilesComponent } from "./files/sidebar-files.component";
import { FilesRootService } from "./files/files-root.service";

@Component({
  selector: "app-sidebar",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, ProjectGroupComponent, SidebarFilesComponent],
  template: `
    <aside style="display:flex;flex-direction:column;min-height:0;background:var(--panel);border-right:1px solid var(--hair)">
      <!-- nav section (App-02): Orchestrator + Backlog NavRows on an 8px pad.
           design NavRow: idle transparent, active = panel-3 ground + hairline
           ring + a 2.5px --ui-ind bar on the sidebar's left edge. -->
      <div class="sb-nav" style="padding:var(--sp-4);border-bottom:1px solid var(--hair);display:flex;flex-direction:column;gap:var(--sp-1)">
        @for (n of navRows; track n.kind) {
          @let on = ui.activeTabKind() === n.kind;
          <!-- design NavRow = .o-item--bar: panel-3 + hair-2 ring + 2.5px --ui-ind bar when current -->
          <button type="button" class="o-item o-item--bar sb-navrow" [attr.aria-current]="on ? 'page' : null" (click)="openNav(n.kind)">
            <orr-icon [name]="n.icon" [size]="13" />
            <span class="o-item__text"><span class="o-item__title">{{ n.label }}</span></span>
            @if (n.kind === 'backlog' && openTicketCount() > 0) {
              <span class="o-badge o-badge--neutral tnum">{{ openTicketCount() }}</span>
            }
          </button>
        }
      </div>
      <div style="padding:var(--sp-5) var(--sp-6) var(--sp-4);border-bottom:1px solid var(--hair)">
        <!-- nowrap + the collapse button owning the auto-margin keeps it pinned
             to the far right of THIS row whatever the counts do -->
        <div style="display:flex;align-items:center;flex-wrap:nowrap;gap:var(--sp-3);margin-bottom:var(--sp-4);min-width:0">
          <orr-icon name="layers" size="sm" color="var(--ui-ink)" />
          <span class="up trunc" style="color:var(--ink-3)">Projects</span>
          <span class="o-badge o-badge--neutral tnum">{{ projects.all().length }}</span>
          <span class="o-badge o-badge--neutral tnum" title="Running sessions · at most 5 at once">
            <span class="o-dot o-dot--running o-dot--sm"></span>{{ totalRunning() }}/5
          </span>
          <button type="button" class="o-btn o-btn--ghost sb-act push" (click)="toggleAll()"
            [title]="allCollapsed() ? 'Expand all projects' : 'Collapse all projects'"
            [attr.aria-label]="allCollapsed() ? 'Expand all projects' : 'Collapse all projects'">
            <orr-icon [size]="13" [name]="allCollapsed() ? 'chevrons-down' : 'chevrons-up'" />
          </button>
          <button type="button" class="o-btn o-btn--ghost sb-act" (click)="ui.toggleSidebarCompact()" title="Collapse sidebar" aria-label="Collapse sidebar">
            <orr-icon [size]="13" name="panel-left" />
          </button>
        </div>
        <label class="sb-filter">
          <orr-icon name="search" [size]="13" />
          <input [value]="ui.query()" (input)="ui.query.set($any($event.target).value)" placeholder="filter sessions…" aria-label="Filter sessions" spellcheck="false" />
          @if (ui.query()) {
            <button type="button" class="o-btn o-btn--ghost sb-act" aria-label="Clear the filter" (click)="ui.query.set('')"><orr-icon name="x" [size]="13" /></button>
          }
        </label>
      </div>

      <!-- panel actions sit ABOVE the list (design/orrery-v2.html): the files
           section owns the sidebar's bottom edge, so a footer would be buried -->
      <div class="sb-actions" style="padding:var(--sp-4) var(--sp-5);border-bottom:1px solid var(--hair);display:flex;gap:var(--sp-4)">
        <button type="button" class="o-btn o-btn--outline" style="flex:1" (click)="ui.openAddProject()">
          <orr-icon name="folder" [size]="13" />Add project
        </button>
        <button type="button" class="o-btn o-btn--default" (click)="ui.openSpawn(null)" title="Spawn agent">
          <orr-icon name="plus" [size]="13" />Spawn
        </button>
      </div>

      <!-- agents section: empty space below the groups still offers the
           panel-level actions; project/agent rows stopPropagation via
           ui.openMenu, so theirs win -->
      <div class="scroll-y" style="flex:1;min-height:0;padding:var(--sp-3) 0" (contextmenu)="onEmptyContext($event)">
        @for (g of groups(); track g.project.id) {
          <app-project-group
            [project]="g.project"
            [agents]="g.agents"
            [activeAgent]="activeAgent()"
            [collapsed]="!!collapsed()[g.project.id]"
            (toggle)="toggle($event)"
          />
        }
      </div>

      <!-- files section (v2): the repo tree with its worktree root chip -->
      <app-sidebar-files />
    </aside>
  `,
  styles: [
    `
      .sb-navrow { min-height: 0; padding: round(calc(7px * var(--density)), 1px) round(calc(9px * var(--density)), 1px); gap: var(--sp-3); border-radius: var(--r-md); color: var(--ink-2); font-weight: var(--fw-medium); }
      .sb-navrow[aria-current="page"]::before { left: calc(-1 * var(--sp-4)); }
      .sb-act { width: round(calc(19px * var(--density)), 1px); height: round(calc(19px * var(--density)), 1px); padding: 0; border-radius: 4px; flex: none; color: var(--ink-3); }
      /* T00 filter: one bordered panel-2 box, icon inline, mono 13 */
      .sb-filter { display: flex; align-items: center; gap: round(calc(7px * var(--density)), 1px); padding: round(calc(5px * var(--density)), 1px) var(--sp-4); background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); color: var(--ink-4); }
      .sb-filter:focus-within { border-color: var(--ui-focus); box-shadow: var(--ui-ring); }
      .sb-filter input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: var(--ink); font: var(--fs-meta) / 1.3 var(--font-mono); }
      .sb-filter input::placeholder { color: var(--ink-4); }
    `,
  ],
})
export class SidebarComponent {
  readonly ui = inject(UiStore);
  readonly projects = inject(ProjectActionsService);
  readonly runtime = inject(AgentRuntimeService);
  private readonly agentsStore = inject(AgentsStore);
  private readonly ticketsStore = inject(TicketsStore);
  private readonly filesRoot = inject(FilesRootService);
  readonly collapsed = signal<Record<string, boolean>>({});

  constructor() {
    // one full-count pass for every agent's sidebar counters; afterwards only
    // running/visible agents' watcher scans update them
    inject(AgentWorkStore).initTotals();
  }

  readonly activeAgent = computed(() => this.runtime.activeAgent()?.id ?? null);
  readonly totalRunning = computed(
    () => this.runtime.agents().filter((a) => a.status === "running").length,
  );
  readonly openTicketCount = computed(
    () => this.ticketsStore.all().filter((t) => t.status !== "done").length,
  );
  /** The sidebar's NavRows (App-02): the two fixed tabs. */
  readonly navRows = [
    { kind: "orchestrator", label: "Orchestrator", icon: "grid" },
    { kind: "backlog", label: "Backlog", icon: "columns-3" },
  ] as const;
  openNav(kind: "orchestrator" | "backlog") {
    if (kind === "backlog") this.ui.openBacklog();
    else this.ui.selectTab(this.ui.tabs().find((t) => t.kind === "orchestrator")?.id ?? "orchestrator");
  }

  /**
   * The filter reads PROJECT-FIRST: a query that hits a project's name keeps
   * that whole project — every agent under it, even one whose own name/task
   * misses — so "orrery" means "show me orrery", not "show me nothing".
   * Projects the query does not name fall back to matching their agents, and
   * drop out entirely when none match.
   */
  readonly groups = computed<{ project: Project; agents: Agent[] }[]>(() => {
    const q = this.ui.query().trim().toLowerCase();
    // spawn placeholders ride along until agent://created lands under their id
    const live = this.runtime.agents();
    const liveIds = new Set(live.map((a) => a.id));
    const agents = [...live, ...this.agentsStore.pendingAgents().filter((p) => !liveIds.has(p.id))];
    const byProject = new Map<string, Agent[]>();
    for (const a of agents) {
      const list = byProject.get(a.projectId);
      if (list) list.push(a);
      else byProject.set(a.projectId, [a]);
    }
    const out: { project: Project; agents: Agent[] }[] = [];
    for (const project of this.projects.all()) {
      const own = byProject.get(project.id) ?? [];
      if (!q || project.name.toLowerCase().includes(q)) {
        out.push({ project, agents: own });
        continue;
      }
      const hits = own.filter(
        (a) => a.name.toLowerCase().includes(q) || a.task.toLowerCase().includes(q),
      );
      if (hits.length) out.push({ project, agents: hits });
    }
    return out;
  });

  /** All *visible* groups collapsed — the button flips to "expand all" there. */
  readonly allCollapsed = computed(() => {
    const g = this.groups();
    return g.length > 0 && g.every((x) => this.collapsed()[x.project.id]);
  });

  /** A project row is also "work on this project": it roots the files tree at
   *  the project's main — unless the project is already in scope, where
   *  re-rooting would yank the tree off the worktree in use (FilesRootService).
   *  The collapse/expand is unconditional either way. */
  toggle(id: string) {
    this.collapsed.update((c) => ({ ...c, [id]: !c[id] }));
    this.filesRoot.selectProject(id);
  }

  /** One click folds every visible project away, the next brings them back. */
  toggleAll(): void {
    const groups = this.groups();
    if (this.allCollapsed()) {
      this.collapsed.update((c) => {
        const next = { ...c };
        for (const g of groups) delete next[g.project.id];
        return next;
      });
      return;
    }
    this.collapsed.update((c) => ({
      ...c,
      ...Object.fromEntries(groups.map((g) => [g.project.id, true])),
    }));
  }

  /** Right-click on empty panel space: the panel-level actions. */
  onEmptyContext(e: MouseEvent): void {
    this.ui.openMenu(e, [
      { label: "Add Project…", icon: "folderOpen", onClick: () => this.ui.openAddProject() },
      { label: "Spawn Agent…", icon: "plus", onClick: () => this.ui.openSpawn(null) },
    ]);
  }
}
