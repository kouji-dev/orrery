import { Injectable, Injector, computed, inject } from "@angular/core";
import { KjDialogService } from "@kouji-ui/components";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import type { Agent } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { GitDialogsService } from "../workspace/git/git-dialogs";
import type { DeckCard } from "./deck-model";
import { DeckService } from "./deck.service";
import type { HarnessChange, HarnessWorkspaceOps } from "./harness-workspace-ops";
import { OpenFileDialogComponent } from "./open-file-dialog.component";

/**
 * The dialogs Agent mode's toolbar opens for the selected card (T00): Open
 * file, Commit, Push. For an external agent they act on its worktree; for a
 * harness session, local or relayed, on the node's `workspace.read` /
 * `workspace.commit` / `workspace.push` (decision 0051).
 */
@Injectable({ providedIn: "root" })
export class DeckDialogsService {
  private readonly dialog = inject(KjDialogService);
  private readonly runtime = inject(AgentRuntimeService);
  private readonly projects = inject(ProjectsStore);
  private readonly git = inject(GitDialogsService);
  private readonly deck = inject(DeckService);
  private readonly injector = inject(Injector);

  agentOf(card: DeckCard | null): Agent | null {
    return card?.agentId ? (this.runtime.agents().find((a) => a.id === card.agentId) ?? null) : null;
  }

  /** The card's worktree path: an external agent's. */
  worktreeOf(card: DeckCard | null): string | null {
    return this.agentOf(card)?.worktree ?? null;
  }

  /**
   * A harness session's workspace as the dialogs use it. The transport loads
   * on first use (it pulls in `@orrery/client`); the changes follow the
   * session's live stream.
   */
  async harnessOps(card: DeckCard): Promise<HarnessWorkspaceOps> {
    const target = card.chat!;
    const { HarnessWorkspaceService } = await import("./harness-workspace.service");
    const svc = this.injector.get(HarnessWorkspaceService);
    const changes = computed<readonly HarnessChange[]>(() => {
      const live = this.deck.chatLive();
      if (!live || live.address !== target.address) return [];
      return live.state.changes().map((c) => ({ path: c.path, state: c.status === "A" ? "A" : c.status === "D" ? "D" : "M", add: c.add ?? 0, del: c.del ?? 0 }));
    });
    return {
      name: card.name,
      branch: card.branch ?? target.branch ?? null,
      workspace: card.group,
      changes,
      read: (path) => svc.read(target, path),
      commit: (message, paths) => svc.commit(target, message, paths),
      push: () => svc.push(target),
    };
  }

  /** O / Open file / the column's worktree chip: any file of the worktree, read-only, on `path`. */
  openFiles(card: DeckCard | null, path: string | null = null): void {
    if (card?.chat) {
      void this.harnessOps(card).then((ops) => {
        const ref = this.dialog.open<OpenFileDialogComponent>(OpenFileDialogComponent);
        ref.instance.bind({ agentId: "", name: ops.name, project: card.group, worktree: card.group, path, harness: ops });
      });
      return;
    }
    const ag = this.agentOf(card);
    if (!ag) return;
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
    if (card?.chat) {
      void this.harnessOps(card).then((ops) => this.git.openHarnessCommit(ops));
      return;
    }
    const ag = this.agentOf(card);
    if (ag) this.git.openCommit(ag.id);
  }

  openPush(card: DeckCard | null): void {
    if (card?.chat) {
      void this.harnessOps(card).then((ops) => this.git.openHarnessPush(ops));
      return;
    }
    const ag = this.agentOf(card);
    if (ag) this.git.openPush(ag.id);
  }
}
