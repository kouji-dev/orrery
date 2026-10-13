import { Injectable, computed, effect, inject, signal } from "@angular/core";

import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import type { AgentStatus, ChatTabTarget } from "../models";
import { NotificationService } from "../notifications/notification.service";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { session } from "@orrery/cells";
import type { ChatHead } from "@orrery/chat";

import { type DeckCard, harnessStatus, nextBlocked, orderDeck, setupLabel, walk } from "./deck-model";
import { HarnessFleetService } from "./harness-fleet.service";

/** A card's setup word, off the folded setup. */
function setupOf(v: session.SetupView | undefined): DeckCard["setup"] | undefined {
  return setupLabel(v, !!v && session.setupBusy(v));
}

export type Face = "deck" | "ide";

const FACE_KEY = "orrery.face";

function loadFace(): Face {
  try {
    return globalThis.localStorage?.getItem(FACE_KEY) === "deck" ? "deck" : "ide";
  } catch {
    return "ide";
  }
}

/**
 * The deck (design App-01): every agent on one rail — the external agents the
 * runtime runs in PTYs and every harness session the fleet reaches, on this
 * machine or through the relay — and the selected one's conversation beside
 * it. Also the face switch: Deck or Full IDE (the top bar's segmented
 * control), remembered per window.
 */
@Injectable({ providedIn: "root" })
export class DeckService {
  private readonly runtime = inject(AgentRuntimeService);
  private readonly work = inject(AgentWorkStore);
  private readonly projects = inject(ProjectsStore);
  private readonly notifications = inject(NotificationService);
  private readonly fleet = inject(HarnessFleetService);
  private readonly ui = inject(UiStore);

  readonly face = signal<Face>(loadFace());
  readonly selected = signal<string | null>(null);

  /** Pending notifications per external agent (what makes its card "blocked"). */
  private readonly pendingByAgent = computed(() => {
    const m = new Map<string, number>();
    for (const n of this.notifications.pending()) {
      if (n.kind === "done") continue;
      m.set(n.agentId, (m.get(n.agentId) ?? 0) + 1);
    }
    return m;
  });

  readonly cards = computed<DeckCard[]>(() => {
    const projects = this.projects.all();
    const order = new Map(projects.map((p, i) => [p.id, i]));
    const pending = this.pendingByAgent();
    const agents = [...this.runtime.agents()]
      .filter((a) => a.tool !== "shell")
      .sort((a, b) => (order.get(a.projectId) ?? 1e9) - (order.get(b.projectId) ?? 1e9));
    const out: DeckCard[] = agents.map((a) => {
      const p = projects.find((x) => x.id === a.projectId);
      const needs = pending.get(a.id) ?? 0;
      const status: AgentStatus = needs > 0 || a.needsInput ? "blocked" : a.status;
      return {
        id: `agent:${a.id}`,
        source: "agent",
        agentId: a.id,
        name: a.name,
        group: p?.name ?? "agents",
        groupKey: p ? `project:${p.id}` : `project:${a.projectId}`,
        status,
        tool: a.tool,
        model: a.model,
        machine: "local",
        needs,
        title: a.task || a.name,
        branch: a.branch,
        projectId: a.projectId,
      };
    });
    for (const s of this.fleet.sessions()) {
      out.push({
        id: `harness:${s.key}`,
        source: "harness",
        chat: s.target,
        name: s.name,
        group: s.group,
        groupKey: s.groupKey,
        status: harnessStatus({ prompts: s.prompts.length, running: s.running, finished: s.finished, cloudState: s.cloudState, needsYou: s.needsYou }),
        tool: "orrery",
        model: s.lastTool ? `tool · ${s.lastTool}` : "harness",
        machine: s.machine,
        needs: s.prompts.length || (s.needsYou ? 1 : 0),
        title: s.repo ? `${s.name} · ${s.repo}` : s.name,
        ...(s.startedMs ? { startedMs: s.startedMs } : {}),
        ...(s.changes ? { changes: s.changes } : {}),
        ...(setupOf(s.setup) ? { setup: setupOf(s.setup)! } : {}),
      });
    }
    return out;
  });

  readonly order = computed(() => orderDeck(this.cards()));
  readonly current = computed<DeckCard | null>(() => {
    const id = this.selected();
    const flat = this.order().flat;
    return flat.find((c) => c.id === id) ?? null;
  });
  readonly needYou = computed(() => this.cards().filter((c) => c.status === "blocked" || c.needs > 0).length);

  constructor() {
    effect(() => {
      const f = this.face();
      try {
        globalThis.localStorage?.setItem(FACE_KEY, f);
      } catch {
        /* private window */
      }
    });
    // Keep a selection while there is anything to select: the first card.
    effect(() => {
      const flat = this.order().flat;
      const id = this.selected();
      if (flat.length && (!id || !flat.some((c) => c.id === id))) this.selected.set(flat[0]!.id);
    });
  }

  setFace(f: Face): void {
    this.face.set(f);
  }

  select(id: string): void {
    this.selected.set(id);
  }

  /** `j` / `k`. */
  walk(dir: 1 | -1): void {
    const next = walk(this.order().flat, this.selected(), dir);
    if (next) this.selected.set(next);
  }

  /** ⌥N: the next card that needs you. Says so when none does. */
  nextBlocked(): void {
    const next = nextBlocked(this.order().flat, this.selected());
    if (next) this.selected.set(next);
    else this.ui.flash("Nothing needs you");
  }

  /** Show a card in the deck (Needs you's "jump to it"). */
  reveal(id: string): void {
    this.face.set("deck");
    this.selected.set(id);
  }

  /** The selected card in the Full IDE: its agent tab, or a chat tab on its session. */
  openInIde(card: DeckCard | null = this.current(), pane?: string): void {
    this.face.set("ide");
    if (!card) return;
    if (card.agentId) this.ui.openAgent(card.agentId, pane);
    else if (card.chat) this.ui.openChat(card.chat);
  }

  /** Spawn from the deck: the spawn dialog, in the selected card's project. */
  spawn(): void {
    const p = this.current()?.projectId ?? this.projects.all()[0]?.id ?? null;
    this.ui.openSpawn(p);
  }

  /** Change counts: an external agent's worktree, or a harness session's live changes. */
  totals(card: DeckCard): { add: number; del: number; files: number } | null {
    return card.agentId ? this.work.totalsFor(card.agentId) : (card.changes ?? null);
  }

  /**
   * "Changes" asked of a session from outside its panel (the deck's header):
   * the panel showing that session switches to its changes review, on `path`
   * when given. `n` makes the same ask twice a new ask.
   */
  readonly changesRequest = signal<{ address: string; path: string | null; n: number } | null>(null);

  /**
   * The banner facts of the harness session the detail pane shows, published
   * by its chat panel: the deck draws them in its own header, and the chat
   * draws no banner of its own (one header, design App-01).
   */
  readonly chatHead = signal<{ address: string; head: ChatHead } | null>(null);

  /**
   * "Changes": the session's changes review, in agent mode, in place — for
   * every harness session, local or relayed (readiness entry 123). Never the
   * Full IDE. False when there is no session.
   */
  openChanges(t: ChatTabTarget | undefined, path?: string): boolean {
    if (!t) return false;
    this.changesRequest.set({ address: t.address, path: path ?? null, n: (this.changesRequest()?.n ?? 0) + 1 });
    return true;
  }

  /**
   * The external agent whose changes review shows in the deck's detail pane,
   * in place of its terminal (which stays attached underneath), on `path`.
   * Null: the terminal.
   */
  readonly agentChanges = signal<{ agentId: string; path: string | null } | null>(null);

  /**
   * "Changes" of an external agent: its worktree's review, in agent mode, in
   * place (readiness entry 126) — the Full IDE's diff is only the secondary
   * "Open in Full IDE". False when the card is not an external agent.
   */
  openAgentChanges(card: DeckCard | null, path?: string): boolean {
    if (!card?.agentId) return false;
    this.agentChanges.set({ agentId: card.agentId, path: path ?? null });
    return true;
  }

  /** Back from an external agent's changes review to its terminal. */
  closeAgentChanges(): void {
    this.agentChanges.set(null);
  }

  /** Is `card`'s changes review showing (an external agent's)? */
  showsAgentChanges(card: DeckCard | null): boolean {
    return !!card?.agentId && this.agentChanges()?.agentId === card.agentId;
  }
}
