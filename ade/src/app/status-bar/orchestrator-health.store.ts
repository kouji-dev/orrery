import { inject, Injectable, signal } from "@angular/core";
import { BRIDGE, Commands } from "../data-source/bridge";
import { OrchestratorHealth } from "../models";

/** Poll period: the probe is a lock try + a handle query, but nothing in the
 *  footer needs sub-5s freshness. */
export const ORCHESTRATOR_POLL_MS = 5000;

/**
 * "orchestrator: healthy | degraded | down" (status bar). Mirrors the backend's
 * `orchestrator_health` answer. Null until the first answer, so a browser dev
 * server with no backend shows nothing; once the backend has answered, a
 * rejected poll means it stopped answering and reads `down`.
 */
@Injectable({ providedIn: "root" })
export class OrchestratorHealthStore {
  private readonly bridge = inject(BRIDGE);
  readonly health = signal<OrchestratorHealth | null>(null);

  constructor() {
    void this.refresh();
    setInterval(() => void this.refresh(), ORCHESTRATOR_POLL_MS);
  }

  async refresh(): Promise<void> {
    try {
      this.health.set(await this.bridge.invoke<OrchestratorHealth>(Commands.OrchestratorHealth));
    } catch (e) {
      if (this.health() === null) return;
      this.health.set({
        status: "down",
        agents: 0,
        reason: `the backend stopped answering (${e instanceof Error ? e.message : String(e)}) — restart Orrery`,
      });
    }
  }
}
