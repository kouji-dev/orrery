import { inject, Injectable, Injector } from "@angular/core";
import { AgentsStore } from "../stores/agents.store";
import { AgentRuntimeService } from "./agent-runtime.service";
import { UiStore } from "../ui/ui.store";
import { assembleReviewMessage, ReviewPayload } from "./review.store";
import { DeckService } from "../deck/deck.service";

/** The review queue's key for a harness session (an external agent's is its id). */
export const HARNESS_REVIEW_PREFIX = "harness:";

const PASTE_START = "\x1b[200~";
const PASTE_END = "\x1b[201~";

/**
 * Delivers an assembled review: to an external agent's PTY as one bracketed
 * paste, or to a harness session (queue key `harness:<address>`) as one turn
 * of its conversation, shown in Agent mode.
 */
@Injectable({ providedIn: "root" })
export class AgentReviewService {
  private agents = inject(AgentsStore);
  private runtime = inject(AgentRuntimeService);
  private ui = inject(UiStore);
  /** The deck, read only for a harness session's review (it holds the session's chat). */
  private injector = inject(Injector);

  sendReview(agentId: string, payload: ReviewPayload): void {
    if (!payload.comments.length) return;
    const text = assembleReviewMessage(payload);
    if (agentId.startsWith(HARNESS_REVIEW_PREFIX)) {
      const address = agentId.slice(HARNESS_REVIEW_PREFIX.length);
      if (!this.injector.get(DeckService).sendToSession(address, text)) this.ui.flash("That session is gone: its review was not sent");
      return;
    }
    const ag = this.runtime.agents().find((a) => a.id === agentId);
    this.ui.openAgent(agentId, "terminal");
    const send = () =>
      void this.agents
        .input(agentId, PASTE_START + text + PASTE_END)
        .then(() => this.agents.input(agentId, "\r"))
        .catch((e: { message?: string }) => this.ui.flash(e?.message ?? "send failed"));
    if (ag && ag.status === "running") {
      send();
    } else {
      this.runtime.startProcess(agentId, { resume: !!ag?.started });
      setTimeout(send, 1800);
    }
  }
}
