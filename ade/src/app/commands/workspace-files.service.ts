import { Injectable, inject } from "@angular/core";

import { BRIDGE, Commands } from "../data-source/bridge";

/** Cached per-agent worktree file listings (Search Everywhere "Files" corpus).
 *  Short TTL — a worktree walk is cheap but not free at 20k entries. */
@Injectable({ providedIn: "root" })
export class WorkspaceFilesService {
  private bridge = inject(BRIDGE);
  private cache = new Map<string, { at: number; files: string[] }>();
  private inflight = new Map<string, Promise<string[]>>();

  filesFor(agentId: string, ttlMs = 30_000): Promise<string[]> {
    const hit = this.cache.get(agentId);
    if (hit && Date.now() - hit.at < ttlMs) return Promise.resolve(hit.files);
    const running = this.inflight.get(agentId);
    if (running) return running;
    const p = this.bridge
      .invoke<string[]>(Commands.SearchFiles, { id: agentId })
      .then((files) => {
        this.cache.set(agentId, { at: Date.now(), files });
        return files;
      })
      .catch(() => hit?.files ?? [])
      .finally(() => this.inflight.delete(agentId));
    this.inflight.set(agentId, p);
    return p;
  }
}
