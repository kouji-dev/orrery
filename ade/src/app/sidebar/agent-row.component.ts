import { OrrIconComponent, OrrDotComponent, OrrSpinnerComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { Agent, AgentStatus } from "../models";
import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { DragService } from "../shared/drag.service";
import { UiStore } from "../ui/ui.store";
import { fmtDur } from "../utils";

/** Live work: what sits in the Running group (App-00 ide `sbAlive`). */
export const isAlive = (s: AgentStatus) => s === "running" || s === "waiting" || s === "blocked";

/** One agent in the IDE sidebar (App-00 ide row): status, tool, title, elapsed;
 *  line 2 = repository (or branch when grouped by repository) and +/− counts;
 *  a hover action archives a stopped agent, an archived one restores. */
@Component({
  selector: "app-agent-row",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDotComponent, OrrToolBadgeComponent, OrrIconComponent, OrrSpinnerComponent],
  template: `
    @let ag = agent();
    <div
      class="agent-row row-hover"
      [class.active]="active()"
      [class.pending]="!!ag.transition"
      [class.archived]="archived()"
      [attr.draggable]="ag.transition || archived() ? null : 'true'"
      (dragstart)="drag.start({ kind: 'agent', agentId: ag.id }); $event.dataTransfer!.effectAllowed = 'copy'"
      (dragend)="drag.end()"
      (click)="archived() || ui.openAgent(ag.id)"
      (contextmenu)="ui.openMenu($event, agentActions.agentMenu(ag.id))"
      title="drag onto a tab, or into a split, to add its terminal"
    >
      @if (active()) {
        <span style="position:absolute;left:-8px;top:7px;bottom:7px;width:round(calc(2.5px * var(--density)), 1px);border-radius:3px;background:var(--ui-ind)"></span>
      }
      <div style="display:flex;align-items:center;gap:7px">
        @if (ag.transition) {
          <orr-spinner size="sm" [label]="ag.transition" />
        } @else {
          <orr-dot [state]="archived() ? 'idle' : ag.status" [pulse]="!archived() && ag.status === 'running'" />
        }
        <orr-tool-badge [tool]="ag.tool" [size]="14" />
        <span class="trunc" style="flex:1 1 auto;min-width:0;color:var(--ink);font-weight:var(--fw-medium)">{{ ag.name }}</span>
        @if (needs()) {
          <span style="width:5px;height:5px;border-radius:50%;background:var(--st-blocked);flex:none" title="needs you"></span>
        }
        <span class="mono tnum" style="flex:none;font-size:var(--fs-badge);color:var(--ink-4)">{{ elapsed() ? fmt(elapsed()) : '—' }}</span>
      </div>
      <div style="display:flex;align-items:center;gap:6px;padding-left:15px">
        <orr-icon [size]="11" [name]="line2() === 'branch' ? 'git-branch' : 'box'" color="var(--ink-4)" />
        <span class="trunc" style="flex:1 1 auto;min-width:0;font-size:var(--fs-badge);color:var(--ink-3)">{{ transitionLabel() ?? line2Text() }}</span>
        @if (tot(); as t) {
          @if (t.files > 0) {
            <span class="mono tnum" style="margin-left:8px;font-size:var(--fs-badge);display:flex;gap:5px;flex:none">
              <span style="color:var(--code-add-ink)">+{{ t.add }}</span>
              @if (t.del) { <span style="color:var(--code-del-ink)">−{{ t.del }}</span> }
            </span>
          }
        }
      </div>
      @if (archived()) {
        <button type="button" class="sb-act on" title="Restore" aria-label="Restore" (click)="$event.stopPropagation(); ui.setArchived(ag.id, false)">
          <orr-icon name="rotate-ccw" [size]="13" />
        </button>
      } @else if (!ag.transition && !alive()) {
        <button type="button" class="sb-act" title="Archive · the worktree stays until it is pruned" aria-label="Archive"
          (click)="$event.stopPropagation(); ui.setArchived(ag.id, true)">
          <orr-icon name="archive" [size]="13" />
        </button>
      }
    </div>
  `,
  styles: [
    `
      .agent-row {
        display: flex; flex-direction: column; gap: 3px; position: relative; cursor: pointer;
        margin: 1px 8px 1px 14px; padding: 6px 10px 7px; border-radius: 8px; border: 1px solid transparent;
      }
      /* selected outranks the shared .row-hover ground */
      .agent-row.active,
      .agent-row.active:hover {
        background: var(--panel-3);
        border-color: var(--hair);
      }
      /* a row in transition is read-only: no open, no menu, no drag */
      .agent-row.pending {
        opacity: 0.55;
        pointer-events: none;
      }
      .agent-row.archived { opacity: 0.55; cursor: default; }
      .sb-act {
        display: none; place-items: center; position: absolute; right: 8px; top: 6px;
        width: 19px; height: 19px; padding: 0; border: 0; border-radius: 4px;
        background: var(--panel-2); color: var(--ink-3); cursor: pointer;
      }
      .sb-act:hover { color: var(--ink); }
      .agent-row:hover > .sb-act, .agent-row:focus-within > .sb-act, .sb-act.on { display: grid; }
    `,
  ],
})
export class AgentRowComponent {
  readonly ui = inject(UiStore);
  readonly agentActions = inject(AgentActionsService);
  readonly drag = inject(DragService);
  private readonly projects = inject(ProjectActionsService);
  readonly agent = input.required<Agent>();
  readonly active = input<boolean>(false);
  readonly archived = input<boolean>(false);
  /** What line 2 names: the repository, or the branch when the list is
   *  already grouped by repository. */
  readonly line2 = input<"project" | "branch">("project");

  readonly fmt = fmtDur;
  private work = inject(AgentWorkStore);
  private runtime = inject(AgentRuntimeService);
  // derived from the shared clock — only this text re-renders on a tick, the
  // agent input (and the agents array behind it) keeps its identity
  readonly elapsed = computed(() => this.runtime.elapsedFor(this.agent().id));
  /** Sidebar counters come from the dedicated totals map (init pass + full
   *  scans) — NOT from changesFor, whose entries are LRU-evicted and whose
   *  counts-only background scans would show +0 −0. */
  readonly tot = computed(() => this.work.totalsFor(this.agent().id));
  readonly alive = computed(() => isAlive(this.agent().status));
  readonly line2Text = computed(() => {
    const ag = this.agent();
    return this.line2() === "branch"
      ? ag.branch.replace("agent/", "")
      : (this.projects.projectOf(ag.projectId)?.name ?? ag.projectId);
  });
  /** Line-2 text while the row is a placeholder / being removed. */
  readonly transitionLabel = computed(() => {
    switch (this.agent().transition) {
      case "creating":
        return "creating worktree…";
      case "removing":
        return "removing…";
      default:
        return null;
    }
  });
  readonly needs = computed(() => {
    const ag = this.agent();
    return (
      ag.status === "blocked" ||
      (ag.pending && ag.pending.some((p) => p.kind === "permission" || p.kind === "decision"))
    );
  });
}
