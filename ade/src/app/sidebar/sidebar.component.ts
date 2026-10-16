import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, effect, ElementRef, inject, signal, viewChild } from "@angular/core";
import { Agent, AgentStatus } from "../models";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { AgentsStore } from "../stores/agents.store";
import { UiStore } from "../ui/ui.store";
import { DismissDirective } from "../shared/dismiss.directive";
import { AgentRowComponent, isAlive } from "./agent-row.component";
import { SidebarFilesComponent } from "./files/sidebar-files.component";
import { FilesRootService } from "./files/files-root.service";

/** Running first, then the rest, each in status order. */
const STATUS_PRIORITY: Record<AgentStatus, number> = { blocked: 0, running: 1, waiting: 2, queued: 3, done: 4, idle: 5 };
const byStatus = (a: Agent, b: Agent) => STATUS_PRIORITY[a.status] - STATUS_PRIORITY[b.status];

interface SbGroup {
  key: string;
  label: string;
  agents: Agent[];
  archived: boolean;
  /** Set when the group is one repository (Group by repository). */
  projectId?: string;
}

/**
 * IDE mode's left sidebar (design App-00, the `ide` start): the Agents list —
 * Running / Not running, or one group per repository — with a find toggle, a
 * menu (Add a repository…, Group by repository, Show archived) and an archive
 * footer, then the Files section. The collapse toggle lives in the top bar.
 */
@Component({
  selector: "app-sidebar",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, AgentRowComponent, SidebarFilesComponent, DismissDirective],
  template: `
    <aside style="display:flex;flex-direction:column;min-height:0;overflow:hidden;background:var(--panel);border-right:1px solid var(--hair)">
      <div class="sb-hdr">
        <div class="sb-hdr-row">
          <orr-icon name="layers" [size]="15" color="var(--accent-ink)" />
          <span class="sb-title">Agents</span>
          <span class="sb-pill mono tnum" title="Running agents / all agents">
            <span class="o-dot o-dot--running o-dot--sm"></span>{{ nRunning() }}/{{ live().length }}
          </span>
          <button type="button" class="sb-ic" style="margin-left:auto" title="Filter agents" aria-label="Filter agents"
            [attr.aria-pressed]="find()" (click)="toggleFind()">
            <orr-icon name="search" [size]="13" />
          </button>
          <button type="button" class="sb-ic" title="More" aria-label="More" aria-haspopup="menu"
            [attr.aria-expanded]="menu()" data-dismiss-ignore (click)="menu.set(!menu())">
            <orr-icon name="more" [size]="13" />
          </button>
          <button type="button" class="o-btn o-btn--default o-btn--icon o-btn--sm" style="margin-left:var(--sp-2);flex:none"
            title="Spawn agent" aria-label="Spawn agent" (click)="ui.openSpawn(null)">
            <orr-icon name="plus" size="sm" />
          </button>
        </div>
        @if (menu()) {
          <div class="o-menu sb-pop" role="menu" (appDismiss)="menu.set(false)">
            <button type="button" class="o-menu__item" role="menuitem" (click)="menu.set(false); ui.openAddProject()">
              <orr-icon name="repo" />Add a repository…
            </button>
            <hr class="o-menu__sep" />
            <button type="button" class="o-menu__item" role="menuitemcheckbox" [attr.aria-checked]="ui.sidebarByRepo()"
              (click)="menu.set(false); ui.sidebarByRepo.set(!ui.sidebarByRepo())">
              <orr-icon name="layers" />Group by repository
            </button>
            <button type="button" class="o-menu__item" role="menuitemcheckbox" [attr.aria-checked]="ui.sidebarShowArchived()"
              (click)="menu.set(false); toggleArchived()">
              <orr-icon name="history" />Show archived
            </button>
          </div>
        }
        @if (find()) {
          <label class="sb-filter">
            <orr-icon name="search" [size]="15" />
            <input #q [value]="ui.query()" (input)="ui.query.set(q.value)" (keydown.escape)="closeFind()"
              placeholder="filter agents…" aria-label="Filter agents" spellcheck="false" />
          </label>
        }
      </div>

      <button type="button" class="sb-foot" (click)="toggleArchived()">
        <orr-icon name="history" size="sm" />{{ archLabel() }}
      </button>

      <!-- right-click on empty list space: the panel-level actions; rows stop
           propagation through ui.openMenu, so theirs win -->
      <div class="scroll-y sb-list" (contextmenu)="onEmptyContext($event)">
        @for (g of groups(); track g.key) {
          @let shut = !!collapsed()[g.key];
          <div class="sb-grp" role="button" tabindex="0" [attr.aria-expanded]="!shut"
            (click)="toggle(g)" (keydown.enter)="toggle(g)"
            (contextmenu)="g.projectId && ui.openMenu($event, projects.projectMenu(g.projectId))">
            <orr-icon name="chevron-down" [size]="11" color="var(--ink-4)" [style.transform]="shut ? 'rotate(-90deg)' : null" style="transition:transform .15s" />
            <span class="trunc" style="font-weight:var(--fw-strong)">{{ g.label }}</span>
            <span class="mono tnum" style="color:var(--ink-4);font-size:var(--fs-badge)">{{ g.agents.length }}</span>
            @if (g.projectId) {
              <button type="button" class="sb-ic" style="margin-left:auto" title="Spawn agent in this project" aria-label="Spawn agent in this project"
                (click)="$event.stopPropagation(); ui.openSpawn(g.projectId)">
                <orr-icon name="plus" [size]="13" />
              </button>
            }
          </div>
          @if (!shut) {
            @for (ag of g.agents; track ag.id) {
              <app-agent-row [agent]="ag" [active]="!g.archived && ag.id === activeAgent()" [archived]="g.archived" [line2]="ui.sidebarByRepo() ? 'branch' : 'project'" />
            }
          }
        }
        @if (ui.query().trim() && !visible().length) {
          <div class="o-empty o-empty--line" style="padding:14px 16px">No agent matches the filter.</div>
        } @else if (!ui.query().trim() && !live().length) {
          <div class="o-empty o-empty--line" style="padding:14px 16px">Nothing running. Spawn an agent with +.</div>
        }
      </div>

      <app-sidebar-files />
    </aside>
  `,
  styles: [
    `
      .sb-hdr { position: relative; padding: var(--sp-3) var(--sp-4) var(--sp-3) var(--sp-6); border-bottom: 1px solid var(--hair); }
      .sb-hdr-row { display: flex; align-items: center; gap: 7px; min-height: var(--ctl-h-sm); }
      .sb-title { color: var(--ink-3); font-size: var(--fs-badge); letter-spacing: 0.12em; text-transform: uppercase; }
      .sb-pill { display: inline-flex; align-items: center; gap: 5px; padding: 1px 6px; border: 1px solid var(--hair); border-radius: 999px; background: var(--panel-2); color: var(--ink-2); font-size: var(--fs-micro); white-space: nowrap; }
      .sb-ic { display: grid; place-items: center; width: 19px; height: 19px; padding: 0; border: 0; border-radius: 4px; background: transparent; color: var(--ink-3); cursor: pointer; flex: none; }
      .sb-ic:hover, .sb-ic[aria-pressed="true"], .sb-ic[aria-expanded="true"] { background: var(--elev-hover); color: var(--ink); }
      .sb-pop { position: absolute; right: 8px; top: 36px; z-index: 40; min-width: 220px; }
      /* T00 filter: one bordered panel-2 box, icon inline, mono 13 */
      .sb-filter { display: flex; align-items: center; gap: 7px; margin-top: var(--sp-3); padding: 5px 8px; background: var(--panel-2); border: 1px solid var(--hair); border-radius: var(--r-sm); color: var(--ink-4); }
      .sb-filter:focus-within { border-color: var(--ui-focus); box-shadow: var(--ui-ring); }
      .sb-filter input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: var(--ink); font: 13px / 1.3 var(--font-mono); }
      .sb-filter input::placeholder { color: var(--ink-4); }
      /* the box carries the ring; the global :focus-visible ring would double it */
      .sb-filter input:focus-visible { box-shadow: none; }
      .sb-foot { display: flex; align-items: center; gap: 7px; width: 100%; height: 28px; padding: 0 14px; border: 0; border-bottom: 1px solid var(--hair); background: transparent; color: var(--ink-3); font: var(--fs-badge) var(--font-ui); text-align: left; cursor: pointer; flex: none; }
      .sb-foot:hover { color: var(--ink); }
      .sb-list { flex: 1; min-height: 80px; padding: 6px 0; }
      .sb-grp { display: flex; align-items: center; gap: 8px; margin: 0 6px; padding: 7px 10px; border-radius: 8px; cursor: pointer; }
      .sb-grp:hover { background: var(--elev-hover); }
      .sb-grp:focus-visible { outline: none; box-shadow: var(--ui-ring); }
    `,
  ],
})
export class SidebarComponent {
  readonly ui = inject(UiStore);
  readonly projects = inject(ProjectActionsService);
  readonly runtime = inject(AgentRuntimeService);
  private readonly agentsStore = inject(AgentsStore);
  private readonly filesRoot = inject(FilesRootService);
  /** Group key → folded. Session-only, like the design's. */
  readonly collapsed = signal<Record<string, boolean>>({});
  readonly find = signal(!!this.ui.query());
  readonly menu = signal(false);

  constructor() {
    // one full-count pass for every agent's sidebar counters; afterwards only
    // running/visible agents' watcher scans update them
    inject(AgentWorkStore).initTotals();
    // the filter takes focus as it opens
    effect(() => this.filterInput()?.nativeElement.focus());
  }
  private readonly filterInput = viewChild<ElementRef<HTMLInputElement>>("q");

  readonly activeAgent = computed(() => this.runtime.activeAgent()?.id ?? null);

  /** Every agent, spawn placeholders included until agent://created lands. */
  private readonly all = computed(() => {
    const live = this.runtime.agents();
    const ids = new Set(live.map((a) => a.id));
    return [...live, ...this.agentsStore.pendingAgents().filter((p) => !ids.has(p.id))];
  });
  private readonly archivedSet = computed(() => new Set(this.ui.archivedAgents()));
  /** Not archived. */
  readonly live = computed(() => this.all().filter((a) => !this.archivedSet().has(a.id)));
  readonly nRunning = computed(() => this.live().filter((a) => isAlive(a.status)).length);

  /** The filter reads an agent's name, task, repository and tool, so a
   *  repository's name keeps all of its agents. */
  private matches(a: Agent, q: string): boolean {
    if (!q) return true;
    const project = this.projects.projectOf(a.projectId)?.name ?? "";
    return `${a.name} ${a.task} ${project} ${a.tool}`.toLowerCase().includes(q);
  }
  private readonly q = computed(() => this.ui.query().trim().toLowerCase());
  readonly visible = computed(() => this.live().filter((a) => this.matches(a, this.q())));

  readonly groups = computed<SbGroup[]>(() => {
    const vis = this.visible();
    const out: SbGroup[] = [];
    if (this.ui.sidebarByRepo()) {
      // one group per repository that has a visible agent, busiest first
      const byProject = new Map<string, Agent[]>();
      for (const a of vis) byProject.set(a.projectId, [...(byProject.get(a.projectId) ?? []), a]);
      const running = (l: Agent[]) => l.filter((a) => isAlive(a.status)).length;
      for (const [projectId, agents] of [...byProject].sort((x, y) => running(y[1]) - running(x[1]))) {
        const label = this.projects.projectOf(projectId)?.name ?? projectId;
        out.push({ key: "repo:" + projectId, label, agents: [...agents].sort(byStatus), archived: false, projectId });
      }
    } else {
      const run = vis.filter((a) => isAlive(a.status)).sort(byStatus);
      const rest = vis.filter((a) => !isAlive(a.status)).sort(byStatus);
      if (run.length) out.push({ key: "running", label: "Running", agents: run, archived: false });
      if (rest.length) out.push({ key: "rest", label: "Not running", agents: rest, archived: false });
    }
    if (this.ui.sidebarShowArchived()) {
      const arch = this.all().filter((a) => this.archivedSet().has(a.id) && this.matches(a, this.q()));
      if (arch.length) out.push({ key: "archived", label: "Archived", agents: arch, archived: true });
    }
    return out;
  });

  readonly archLabel = computed(() => {
    if (this.ui.sidebarShowArchived()) return "Hide archived";
    const n = this.all().filter((a) => this.archivedSet().has(a.id)).length;
    return n ? `${n} archived` : "No archived agents";
  });

  toggleArchived(): void {
    this.ui.sidebarShowArchived.update((v) => !v);
  }

  toggleFind(): void {
    if (this.find()) this.closeFind();
    else this.find.set(true);
    this.menu.set(false);
  }
  closeFind(): void {
    this.find.set(false);
    this.ui.query.set("");
  }

  /** A repository group is also "work on this project": it roots the files
   *  tree at the project's main (FilesRootService keeps a project already in
   *  scope). The fold is unconditional. */
  toggle(g: SbGroup): void {
    this.collapsed.update((c) => ({ ...c, [g.key]: !c[g.key] }));
    if (g.projectId) this.filesRoot.selectProject(g.projectId);
  }

  /** Right-click on empty panel space: the panel-level actions. */
  onEmptyContext(e: MouseEvent): void {
    this.ui.openMenu(e, [
      { label: "Add a repository…", icon: "folderOpen", onClick: () => this.ui.openAddProject() },
      { label: "Spawn Agent…", icon: "plus", onClick: () => this.ui.openSpawn(null) },
    ]);
  }
}
