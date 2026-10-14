import { Injectable, Injector, inject } from "@angular/core";

import type { Ticket } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { TicketsStore } from "../stores/tickets.store";
import { UiStore } from "../ui/ui.store";
import { DeckService } from "./deck.service";
import { HarnessFleetService } from "./harness-fleet.service";

/**
 * Dispatching a ticket (platform plan 09 A, decision 0011): from Agent mode it
 * starts a harness session (`sessions.new`, the ticket's text as the first
 * prompt, in the ticket's project); from IDE mode it keeps opening the spawn
 * dialog for a CLI agent.
 */
@Injectable({ providedIn: "root" })
export class TicketDispatchService {
  private readonly deck = inject(DeckService);
  private readonly ui = inject(UiStore);
  private readonly projects = inject(ProjectsStore);
  private readonly tickets = inject(TicketsStore);
  private readonly fleet = inject(HarnessFleetService);
  private readonly injector = inject(Injector);

  /** The ticket's text as a prompt: the title, then its notes. */
  promptOf(tk: Pick<Ticket, "title" | "notes">): string {
    const notes = tk.notes?.trim();
    return notes ? `${tk.title.trim()}\n\n${notes}` : tk.title.trim();
  }

  async dispatch(ticket: { id: string; projectId: string | null }): Promise<void> {
    if (this.deck.face() !== "deck") {
      this.ui.dispatchTicket(ticket);
      return;
    }
    const tk = this.tickets.byId(ticket.id);
    if (!tk) return;
    const repo = this.projects.all().find((p) => p.id === tk.projectId)?.path ?? null;
    try {
      // Lazy: `@orrery/client` stays out of the initial bundle.
      const { HarnessChatService } = await import("../harness-chat/harness-chat.service");
      const made = await this.injector.get(HarnessChatService).startLocalSession({ repo, prompt: this.promptOf(tk) });
      await this.fleet.refresh();
      this.deck.select(`harness:local:${made.id}`);
      this.ui.flash(made.prompted ? `Session started · ${tk.title}` : `Session started · ${tk.title} (this node did not take the prompt: send it in the chat)`);
    } catch (e) {
      this.ui.flash(`Could not start a session: ${e instanceof Error ? e.message : String(e)}`);
    }
  }
}
