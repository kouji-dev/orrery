import { OrrIconComponent, OrrDotComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, input } from "@angular/core";
import { Agent } from "../models";
import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { DragService } from "../shared/drag.service";
import { UiStore } from "../ui/ui.store";
import { KjSpinnerComponent } from "@kouji-ui/components";
import { fmtDur } from "../utils";

@Component({
  selector: "app-agent-row",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDotComponent, OrrToolBadgeComponent, OrrIconComponent, KjSpinnerComponent],
  template: `
    @let ag = agent();
    <div
      class="agent-row row-hover"
      [class.active]="active()"
      [class.pending]="!!ag.transition"
      [attr.draggable]="ag.transition ? null : 'true'"
      (dragstart)="drag.start({ kind: 'agent', agentId: ag.id }); $event.dataTransfer!.effectAllowed = 'copy'"
      (dragend)="drag.end()"
      (click)="ui.openAgent(ag.id)"
      (contextmenu)="ui.openMenu($event, agentActions.agentMenu(ag.id))"
      title="drag onto a tab, or into a split, to add its terminal"
      style="display:flex;flex-direction:column;gap:round(calc(3px * var(--density)), 1px);padding:round(calc(6px * var(--density)), 1px) var(--sp-5) round(calc(7px * var(--density)), 1px);cursor:pointer;position:relative;border-radius:var(--r-md);margin:1px var(--sp-4) 1px round(calc(14px * var(--density)), 1px)"
    >
      @if (active()) {
        <span style="position:absolute;left:-8px;top:7px;bottom:7px;width:round(calc(2.5px * var(--density)), 1px);border-radius:3px;background:var(--ui-ind)"></span>
      }
      <div style="display:flex;align-items:center;gap:round(calc(7px * var(--density)), 1px)">
        @if (ag.transition) {
          <span style="display:inline-flex;flex:none"><kj-spinner kjSize="xs" [kjAriaLabel]="ag.transition" /></span>
        } @else {
          <orr-dot [state]="ag.status" [pulse]="(ag.status) === 'running'" />
        }
        <span class="trunc" style="color:var(--ink);font-weight:var(--fw-medium)">{{ ag.name }}</span>
        @if (needs()) {
          <span style="width:round(calc(5px * var(--density)), 1px);height:round(calc(5px * var(--density)), 1px);border-radius:50%;background:var(--st-blocked);flex:none"></span>
        }
        <orr-tool-badge [tool]="ag.tool" [size]="14" />
        <span class="mono tnum" style="margin-left:auto;font-size:var(--fs-badge);color:var(--ink-4)">{{ elapsed() ? fmt(elapsed()) : '—' }}</span>
      </div>
      <div style="display:flex;align-items:center;gap:var(--sp-3);padding-left:round(calc(15px * var(--density)), 1px)">
        <orr-icon [size]="13" name="git-branch" color="var(--ink-4)" />
        <span class="trunc" style="font-size:var(--fs-badge);color:var(--ink-3)">{{ transitionLabel() ?? ag.branch.replace('agent/', '') }}</span>
        @if (tot(); as t) {
          @if (t.files > 0) {
            <span class="mono tnum" style="margin-left:auto;font-size:var(--fs-badge);display:flex;gap:round(calc(5px * var(--density)), 1px);flex:none;color:var(--ink-2)">
              <span>+{{ t.add }}</span>
              <span style="color:var(--ink-3)">−{{ t.del }}</span>
            </span>
          }
        }
      </div>
    </div>
  `,
  styles: [
    `
      /* selected outranks the shared .row-hover ground */
      .agent-row.active,
      .agent-row.active:hover {
        background: var(--panel-3);
        border: 1px solid var(--hair-2);
      }
      .agent-row:not(.active) {
        border: 1px solid transparent;
      }
      /* a row in transition is read-only: no open, no menu, no drag */
      .agent-row.pending {
        opacity: 0.55;
        pointer-events: none;
      }
    `,
  ],
})
export class AgentRowComponent {
  readonly ui = inject(UiStore);
  readonly agentActions = inject(AgentActionsService);
  readonly drag = inject(DragService);
  readonly agent = input.required<Agent>();
  readonly active = input<boolean>(false);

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
  /** Branch-line text while the row is a placeholder / being removed. */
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
