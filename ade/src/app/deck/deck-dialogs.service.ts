import { Injectable, inject } from "@angular/core";
import { KjDialogService } from "@kouji-ui/components";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import type { Agent } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { GitDialogsService } from "../workspace/git/git-dialogs";
import type { DeckCard } from "./deck-model";
import { OpenFileDialogComponent } from "./open-file-dialog.component";

/**
 * The dialogs Agent mode's toolbar opens for the selected card (T00): Open
 * file, Commit, Push. They act on an external agent's worktree; a harness
 * session has none the ADE manages, so they say so instead.
 */
@Injectable({ providedIn: "root" })
export class DeckDialogsService {
  private readonly dialog = inject(KjDialogService);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly projects = inject(ProjectsStore);
  private readonly git = inject(GitDialogsService);
  private readonly ui = inject(UiStore);

  agentOf(card: DeckCard | null): Agent | null {
    return card?.agentId ? (this.runtime.agents().find((a) => a.id === card.agentId) ?? null) : null;
  }

  /** The card's worktree path: an external agent's. */
  worktreeOf(card: DeckCard | null): string | null {
    return this.agentOf(card)?.worktree ?? null;
  }

  /** O / Open file / the column's worktree chip: any file of the worktree, read-only, on `path`. */
  openFiles(card: DeckCard | null, path: string | null = null): void {
    const ag = this.agentOf(card);
    if (!ag) {
      this.ui.flash("A harness session's files open from its own workspace");
      return;
    }
    const ref = this.dialog.open<OpenFileDialogComponent>(OpenFileDialogComponent);
    ref.instance.bind({
      agentId: ag.id,
      name: ag.name,
      project: this.projects.all().find((p) => p.id === ag.projectId)?.name ?? card!.group,
      worktree: ag.worktree.split(/[\\/]/).filter(Boolean).pop() ?? ag.name,
      path,
    });
  }

  openCommit(card: DeckCard | null): void {
    const ag = this.agentOf(card);
    if (ag) this.git.openCommit(ag.id);
  }

  openPush(card: DeckCard | null): void {
    const ag = this.agentOf(card);
    if (ag) this.git.openPush(ag.id);
  }
}
