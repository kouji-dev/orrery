import { ChangeDetectionStrategy, Component, Injectable, computed, inject, signal } from "@angular/core";
import { KjDialogRef, KjDialogService } from "@kouji-ui/components";
import { OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent } from "@orrery/ui";

import { AgentActionsService } from "../../agents/agent-actions.service";
import { AgentRuntimeService } from "../../agents/agent-runtime.service";
import { AgentWorkStore } from "../../agents/agent-work.store";
import type { Agent } from "../../models";

/** The message a commit dialog opens with: the agent's task, as T00 drafts it (`<agent>: <task>`). */
export function draftMessage(ag: Pick<Agent, "name" | "task">): string {
  const task = ag.task.trim().replace(/\s+/g, " ");
  return task ? `${ag.name}: ${task.charAt(0).toLowerCase()}${task.slice(1)}` : `${ag.name}: wip`;
}

/** "3 of 5 files". */
export function fileCount(on: number, all: number): string {
  return `${on} of ${all} file${all === 1 ? "" : "s"}`;
}

/**
 * Commit (T00 `Commit on <branch>`, `.o-dialog--md`): the message, drafted from
 * the agent's task, and the changed files, each one checked; Commit commits
 * the checked ones in the agent's worktree (`agent_commit`). Shared by Agent
 * mode's toolbar and IDE mode's Commit command.
 */
@Component({
  selector: "app-commit-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDialogShellComponent, OrrDialogFootDirective, OrrIconComponent],
  host: { "data-testid": "commit-dialog" },
  template: `
    @if (agent(); as ag) {
      <orr-dialog-shell icon="git-commit" size="md" [heading]="'Commit on ' + ag.branch">
        <div class="o-field">
          <label class="o-label" for="commit-msg">Message</label>
          <textarea id="commit-msg" class="o-textarea o-textarea--mono" rows="3" data-testid="commit-msg" [value]="msg()" (input)="msg.set($any($event.target).value)" (keydown)="onKey($event)"></textarea>
          <span class="o-hint">Drafted from {{ ag.name }}'s task. Edit freely.</span>
        </div>
        <div class="o-field">
          <span class="o-label">Files</span>
          <div class="cd-files">
            @for (f of files(); track f.path) {
              <label class="o-check cd-file" data-testid="commit-file">
                <input type="checkbox" [checked]="!off().has(f.path)" (change)="toggle(f.path)" [attr.aria-label]="f.path" />
                <span class="cd-st">{{ f.state }}</span>
                <span class="cd-path" [title]="f.path">{{ f.path }}</span>
                <span class="cd-add">+{{ f.add }}</span>
                <span class="cd-del">−{{ f.del }}</span>
              </label>
            } @empty {
              <span class="o-hint">Nothing to commit: the worktree is clean.</span>
            }
          </div>
        </div>
        <span orrDialogFoot class="o-hint" data-testid="commit-count">{{ count() }}</span>
        <button orrDialogFoot type="button" class="o-btn o-btn--outline" (click)="ref?.close()">Cancel</button>
        <button orrDialogFoot type="button" class="o-btn o-btn--default" data-testid="commit-go" [disabled]="bad()" (click)="commit()">
          <orr-icon name="check" size="sm" />Commit
        </button>
      </orr-dialog-shell>
    }
  `,
  styles: [
    `
      .cd-files { display: flex; flex-direction: column; gap: var(--sp-2); }
      .cd-file { gap: var(--sp-4); font-family: var(--font-mono); font-size: var(--fs-meta); min-width: 0; }
      .cd-st { color: var(--ink-3); }
      .cd-path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink); }
      .cd-add { margin-left: auto; color: var(--sem-add); }
      .cd-del { color: var(--sem-del); }
    `,
  ],
})
export class CommitDialogComponent {
  private readonly runtime = inject(AgentRuntimeService);
  private readonly work = inject(AgentWorkStore);
  private readonly actions = inject(AgentActionsService);
  readonly ref = inject(KjDialogRef, { optional: true });

  readonly agentId = signal("");
  readonly agent = computed(() => this.runtime.agents().find((a) => a.id === this.agentId()) ?? null);
  readonly files = computed(() => this.work.changesFor(this.agentId()).data);
  readonly msg = signal("");
  /** Unchecked paths. */
  readonly off = signal<ReadonlySet<string>>(new Set());
  readonly checked = computed(() => this.files().filter((f) => !this.off().has(f.path)));
  readonly count = computed(() => fileCount(this.checked().length, this.files().length));
  readonly bad = computed(() => !this.checked().length || !this.msg().trim());

  bind(agentId: string): void {
    this.agentId.set(agentId);
    const ag = this.agent();
    if (ag) this.msg.set(draftMessage(ag));
  }

  toggle(path: string): void {
    const n = new Set(this.off());
    if (n.has(path)) n.delete(path);
    else n.add(path);
    this.off.set(n);
  }

  onKey(e: KeyboardEvent): void {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      this.commit();
    }
  }

  commit(): void {
    if (this.bad()) return;
    const all = this.checked().length === this.files().length;
    // [] = every change (agent_commit stages what it commits)
    this.actions.commitAgent(this.agentId(), all ? [] : this.checked().map((f) => f.path), this.msg().trim());
    this.ref?.close();
  }
}

/**
 * Push (T00 `Push <branch>`, `.o-dialog--sm`): the remote, the commits that
 * go, the upstream — the backend push always sets it (`git push -u origin`).
 * Shared by Agent mode's toolbar and IDE mode's Push command.
 */
@Component({
  selector: "app-push-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrDialogShellComponent, OrrDialogFootDirective, OrrIconComponent],
  host: { "data-testid": "push-dialog" },
  template: `
    @if (agent(); as ag) {
      <orr-dialog-shell icon="arrow-up" size="sm" [heading]="'Push ' + ag.branch">
        <div class="o-field">
          <label class="o-label" for="push-remote">Remote</label>
          <select id="push-remote" class="o-select"><option>origin</option></select>
        </div>
        <pre class="o-code pd-log" data-testid="push-log">{{ log() }}</pre>
        <label class="o-check" title="The push always sets the branch's upstream">
          <input type="checkbox" checked disabled />Set upstream (origin/{{ ag.branch }})
        </label>
        <button orrDialogFoot type="button" class="o-btn o-btn--outline" (click)="ref?.close()">Cancel</button>
        <button orrDialogFoot type="button" class="o-btn o-btn--default" data-testid="push-go" (click)="push()">
          <orr-icon name="arrow-up" size="sm" />Push
        </button>
      </orr-dialog-shell>
    }
  `,
  styles: [`.pd-log { margin: 0; padding: var(--sp-4) var(--sp-5); font: var(--fs-badge) / 1.5 var(--font-mono); white-space: pre-wrap; color: var(--ink-2); }`],
})
export class PushDialogComponent {
  private readonly runtime = inject(AgentRuntimeService);
  private readonly work = inject(AgentWorkStore);
  private readonly actions = inject(AgentActionsService);
  readonly ref = inject(KjDialogRef, { optional: true });

  readonly agentId = signal("");
  readonly agent = computed(() => this.runtime.agents().find((a) => a.id === this.agentId()) ?? null);
  /** The commits ahead (newest first), then where they go. */
  readonly log = computed(() => {
    const ag = this.agent();
    if (!ag) return "";
    const ahead = this.work.commitsFor(ag.id).data.slice(0, Math.max(0, ag.commits));
    const lines = ahead.map((c) => `${c.sha.slice(0, 7)}  ${c.msg}`);
    return [...(lines.length ? lines : [`${ag.commits} commit${ag.commits === 1 ? "" : "s"}`]), `→ origin/${ag.branch}`].join("\n");
  });

  bind(agentId: string): void {
    this.agentId.set(agentId);
    this.work.ensureCommits(agentId);
  }

  push(): void {
    this.actions.pushAgent(this.agentId());
    this.ref?.close();
  }
}

/** Opens the Commit and Push dialogs for an agent: Agent mode's toolbar and IDE mode's commands both come here. */
@Injectable({ providedIn: "root" })
export class GitDialogsService {
  private readonly dialog = inject(KjDialogService);

  openCommit(agentId: string): void {
    const ref = this.dialog.open<CommitDialogComponent>(CommitDialogComponent);
    ref.instance.bind(agentId);
  }

  openPush(agentId: string): void {
    const ref = this.dialog.open<PushDialogComponent>(PushDialogComponent);
    ref.instance.bind(agentId);
  }
}
