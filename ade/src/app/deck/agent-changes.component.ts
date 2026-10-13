import { ChangeDetectionStrategy, Component, computed, effect, inject, input, model, output } from "@angular/core";

import { AgentWorkStore } from "../agents/agent-work.store";
import { SessionChangesComponent } from "../harness-chat/session-changes.component";
import { AgentsStore } from "../stores/agents.store";
import { agentChangeRows } from "./deck-model";

/**
 * An external agent's changes review in the deck (readiness entry 126): its
 * worktree's changed files (`agent_changes`, kept live by the worktree
 * watcher) and the selected file's worktree diff (`agent_diff`), drawn by the
 * same `app-session-changes` a harness session uses — agent mode's own
 * review, no Full IDE view. Bar actions are projected through (`[scActions]`).
 */
@Component({
  selector: "app-agent-changes",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [SessionChangesComponent],
  host: { style: "display: flex; flex-direction: column; min-height: 0; min-width: 0;" },
  template: `
    <app-session-changes style="flex: 1" [rows]="rows()" [rev]="rev()" [readDiff]="readDiff()" [(path)]="path" (back)="back.emit()">
      <ng-container ngProjectAs="[scActions]"><ng-content select="[scActions]" /></ng-container>
    </app-session-changes>
  `,
})
export class AgentChangesComponent {
  private readonly work = inject(AgentWorkStore);
  private readonly agents = inject(AgentsStore);

  readonly agentId = input.required<string>();
  readonly path = model<string | null>(null);
  readonly back = output<void>();

  private readonly files = computed(() => this.work.changesFor(this.agentId()).data);
  protected readonly rows = computed(() => agentChangeRows(this.files()));
  /** Every landed scan: an edit that keeps the counts still moves the content. */
  protected readonly rev = computed(() => this.work.scanSeqFor(this.agentId()));
  protected readonly readDiff = computed(() => {
    const id = this.agentId();
    return (path: string) => this.agents.diff(id, path, this.files().find((f) => f.path === path)?.oldPath);
  });

  constructor() {
    // Pinned while on screen (never LRU-evicted), and read once if never read.
    effect((onCleanup) => onCleanup(this.work.pin(this.agentId())));
    effect(() => {
      const id = this.agentId();
      if (this.work.changesFor(id).status === "idle") this.work.loadChanges(id);
    });
  }
}
