import { Injectable, computed, inject, signal } from "@angular/core";

import { DeckService } from "../deck/deck.service";
import { HarnessFleetService } from "../deck/harness-fleet.service";
import type { AgentNotification } from "../models";
import { NotificationService } from "../notifications/notification.service";
import { UiStore } from "../ui/ui.store";

/** What a prompt asks for (design App-04: "wants permission", "is waiting on a decision", "is ready for review"). */
export type NeedKind = "permission" | "decision" | "review";

/** One prompt waiting on the person, from any agent. */
export interface NeedItem {
  /** Unique across sources. */
  key: string;
  source: "agent" | "harness";
  /** The deck card it belongs to (jump target). */
  cardId: string;
  agentName: string;
  kind: NeedKind;
  /** The headline: "Run shell command", "Ready to merge", the consent reason. */
  title: string;
  /** The concrete command or reason, when there is one. */
  detail?: string;
  /** When it was raised (ms). */
  at: number;
  /** External agents: the hook bridge's notification. */
  notification?: AgentNotification;
  /** Harness sessions: the session and the consent prompt. */
  harness?: { session: string; prompt: string };
}

export const NEED_VERB: Record<NeedKind, string> = {
  permission: "wants permission",
  decision: "is waiting on a decision",
  review: "is ready for review",
};

const KIND_OF: Record<AgentNotification["kind"], NeedKind> = {
  permission: "permission",
  question: "decision",
  done: "review",
};

/**
 * Needs you (design App-04): every prompt waiting on the person, whatever
 * raised it — an external agent's hook (permission, question, finished work)
 * or a harness session's consent prompt — in the deck's order, so walking the
 * list walks the rail.
 *
 * Answering goes back the way the prompt came: an external agent through the
 * hook bridge (`NotificationService`: the tool's own allow/deny keys), a
 * harness session through `@orrery/client`'s `consent.answer`. A prompt
 * settled anywhere else (the agent moved on, another client answered first)
 * drops out by itself: the notification is dismissed, or the
 * `orrery.consent.resolved` frame arrives.
 */
@Injectable({ providedIn: "root" })
export class NeedsYouService {
  private readonly notifications = inject(NotificationService);
  private readonly fleet = inject(HarnessFleetService);
  private readonly deck = inject(DeckService);
  private readonly ui = inject(UiStore);

  readonly items = computed<NeedItem[]>(() => {
    const out: NeedItem[] = [];
    for (const n of this.notifications.pending()) {
      const kind = KIND_OF[n.kind];
      out.push({
        key: `n:${n.id}`,
        source: "agent",
        cardId: `agent:${n.agentId}`,
        agentName: n.agentName,
        kind,
        title: kind === "review" ? "Ready to merge" : n.summary || n.description || (kind === "permission" ? permissionTitle(n) : n.title),
        detail: n.command || n.filePath || n.detail || undefined,
        at: n.createdAt,
        notification: n,
      });
    }
    for (const { session, prompt } of this.fleet.prompts()) {
      out.push({
        key: `h:${session.key}:${prompt.id}`,
        source: "harness",
        cardId: `harness:${session.key}`,
        agentName: session.name,
        kind: "permission",
        title: prompt.reason || "Allow a tool call",
        detail: prompt.reason || undefined,
        at: prompt.at,
        harness: { session: session.key, prompt: prompt.id },
      });
    }
    const rank = new Map(this.deck.order().flat.map((c, i) => [c.id, i]));
    return out.sort((a, b) => (rank.get(a.cardId) ?? 1e9) - (rank.get(b.cardId) ?? 1e9) || a.at - b.at);
  });

  readonly count = computed(() => this.items().length);

  /** The one Needs-you panel (App-04): the top-bar bell and the N key open it, in both modes. */
  readonly panelOpen = signal(false);
  togglePanel(): void {
    this.panelOpen.update((o) => !o);
  }

  /** Jump to the conversation that needs you: the deck, that card selected. */
  open(item: NeedItem): void {
    this.deck.reveal(item.cardId);
  }

  /** Answer inline. `allow` / `deny` for a permission; a review opens the diff. */
  async answer(item: NeedItem, choice: "allow" | "deny"): Promise<void> {
    if (item.notification) {
      const n = item.notification;
      if (item.kind === "review") {
        if (choice === "allow") this.notifications.review(n);
        else this.notifications.dismiss(n);
        return;
      }
      if (choice === "allow") this.notifications.accept(n);
      else this.notifications.reject(n);
      return;
    }
    if (item.harness) {
      try {
        await this.fleet.answer(item.harness.session, item.harness.prompt, choice === "allow" ? "allow-once" : "deny");
        this.ui.flash(`${choice === "allow" ? "allowed" : "denied"} · ${item.agentName}`);
      } catch (e) {
        // The host refuses a second answer: another screen answered first.
        this.ui.flash(`${item.agentName}: ${e instanceof Error ? e.message : String(e)}`);
      }
    }
  }
}

function permissionTitle(n: AgentNotification): string {
  if (n.tool === "Bash") return "Run shell command";
  if (n.tool === "Edit" || n.tool === "Write") return "Edit a file";
  return n.tool ? `Use ${n.tool}` : n.title;
}
