import { OrrIconComponent, OrrKbdComponent } from "@orrery/ui";
import { kbdLabel } from "../commands/fuzzy";
import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { ProjectActionsService } from "../projects/project-actions.service";
import { ToolWindowStore } from "./tool-window.store";

/**
 * v2 collapsed graph strip (~28px): history's one home, always one click away.
 * Rendered at the bottom of the center column whenever the tool window is
 * closed — branch, commits ahead of base, and the expand affordance. Clicking
 * (or the shown binding) opens the Git Graph panel in its place.
 */
@Component({
  selector: "app-graph-strip",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrKbdComponent],
  template: `
    @let ag = agent();
    <button
      class="graph-strip"
      (click)="toolWindow.open('graph')"
      [title]="'Expand the commit graph · ' + keyLabel"
    >
      <orr-icon name="chevron-right" [size]="13" color="var(--ink-4)" />
      <orr-icon name="git-branch" [size]="13" />
      <span style="color:var(--ink-2);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:none;max-width:round(calc(280px * var(--density)), 1px)">{{ branch() }}</span>
      @if (ag) {
        <span class="mono tnum">{{ ag.commits }} commit{{ ag.commits === 1 ? '' : 's' }} ahead of {{ base() }}</span>
      } @else {
        <span>select an agent to scope the graph</span>
      }
      <!-- T00: the binding as a quiet inline hint, then the verb -->
      <span class="gs-hint">
        <orr-kbd [keys]="keyLabel" [inline]="true" />
        <span>expand graph</span>
      </span>
    </button>
  `,
  styles: [
    `
      .graph-strip {
        display: flex;
        align-items: center;
        gap: round(calc(9px * var(--density)), 1px);
        height: var(--ctl-h);
        padding: 0 var(--sp-6);
        width: 100%;
        border: none;
        border-top: 1px solid var(--hair);
        background: var(--panel);
        flex: none;
        font-family: inherit;
        font-size: var(--fs-badge);
        color: var(--ink-3);
        cursor: pointer;
        user-select: none;
      }
      .graph-strip:hover {
        background: var(--panel-3);
      }
      .gs-hint {
        margin-left: auto;
        display: inline-flex;
        align-items: center;
        gap: round(calc(7px * var(--density)), 1px);
      }
    `,
  ],
})
export class GraphStripComponent {
  readonly toolWindow = inject(ToolWindowStore);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly projects = inject(ProjectActionsService);

  /** The expand binding (git.graph: Ctrl+G). */
  readonly keyLabel = kbdLabel("Ctrl+g");
  readonly agent = computed(() => this.runtime.activeAgent());
  readonly base = computed(() => {
    const ag = this.agent();
    const proj = ag ? this.projects.projectOf(ag.projectId) : this.projects.all()[0];
    return proj?.branch ?? "main";
  });
  readonly branch = computed(() => this.agent()?.branch ?? this.base());
}
