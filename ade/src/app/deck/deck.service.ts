import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";

import { AgentWorkStore } from "../agents/agent-work.store";
import { CloudService } from "../cloud/cloud.service";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { from, session } from "@orrery/cells";
import { type ChatHead, type ChatState, sameData } from "@orrery/chat";
import { type ChangesState, nextChangesState } from "@orrery/ui";

import { type DeckCard, harnessStatus, nextBlocked, orderDeck, setupLabel, walk } from "./deck-model";
import { HarnessFleetService, projectFor } from "./harness-fleet.service";
import { NewSessionOpener } from "./new-session-opener";

/** A card's setup word, off the folded setup. */
function setupOf(v: session.SetupView | undefined): DeckCard["setup"] | undefined {
  return setupLabel(v, !!v && session.setupBusy(v));
}

export type Face = "deck" | "ide";

/**
 * `next`, with every card equal to the one of the same id in `prev` replaced
 * by that one — and `prev` itself when nothing changed. The fleet polls every
 * few seconds and builds every card anew; without this the rail, the order
 * and everything under them redrew on each poll.
 */
export function keepCards(prev: readonly DeckCard[], next: DeckCard[]): DeckCard[] {
  const old = new Map(prev.map((c) => [c.id, c]));
  let same = prev.length === next.length;
  const out = next.map((c, i) => {
    const was = old.get(c.id);
    const v = was !== undefined && sameData(was, c) ? was : c;
    if (v !== prev[i]) same = false;
    return v;
  });
  return same ? (prev as DeckCard[]) : out;
}

const FACE_KEY = "orrery.face";
const CHANGES_KEY = "orrery.deck.changes";

/** Agent mode's changes column, as it was left: collapsed, the column, or the column with the diff. */
export function loadChangesState(): ChangesState {
  try {
    const v = globalThis.localStorage?.getItem(CHANGES_KEY);
    return v === "column" || v === "expanded" ? v : "collapsed";
  } catch {
    return "collapsed";
  }
}

function loadFace(): Face {
  try {
    return globalThis.localStorage?.getItem(FACE_KEY) === "deck" ? "deck" : "ide";
  } catch {
    return "ide";
  }
}

/**
 * The deck (design App-01): every harness session the fleet reaches on one
 * rail, on this machine or through the relay (never a CLI agent: decision
 * 0011) — and the selected one's conversation beside it, with its changes in a column beside the conversation. Also the face
 * switch: Agent mode or IDE mode (the top bar's segmented control),
 * remembered per window.
 */
@Injectable({ providedIn: "root" })
export class DeckService {
  private readonly work = inject(AgentWorkStore);
  private readonly projects = inject(ProjectsStore);
  private readonly fleet = inject(HarnessFleetService);
  private readonly ui = inject(UiStore);
  private readonly cloud = inject(CloudService);
  private readonly opener = inject(NewSessionOpener);

  readonly face = signal<Face>(loadFace());
  readonly selected = signal<string | null>(null);

  /** The cards last handed out: a poll that changed nothing hands out the same ones. */
  private kept: DeckCard[] = [];

  /**
   * Agent mode's rail: Orrery harness sessions only (decision 0011 §1, §3) —
   * this machine's node and the account's other machines, whoever started
   * them. A CLI agent (Claude Code, Codex…) never lands here; it lives in IDE
   * mode, in a terminal.
   */
  readonly cards = computed<DeckCard[]>(() => {
    const out: DeckCard[] = [];
    // What a row's cost is, when its row carries one: Orrery Cloud's sessions do (the node's heartbeat).
    const costs = new Map<string, number>();
    for (const c of this.cloud.sessions()) if (typeof c.cost_usd === "number") costs.set(`relay:${c.machine_id}/${c.id}`, c.cost_usd);
    for (const s of this.fleet.sessions()) {
      const cost = costs.get(s.key);
      out.push({
        id: `harness:${s.key}`,
        source: "harness",
        chat: s.target,
        name: s.name,
        group: s.group,
        groupKey: s.groupKey,
        status: harnessStatus({ prompts: s.prompts.length, running: s.running, finished: s.finished, cloudState: s.cloudState, needsYou: s.needsYou, offline: s.offline }),
        tool: "orrery",
        model: s.lastTool ? `tool · ${s.lastTool}` : "harness",
        machine: s.machine,
        needs: s.prompts.length || (s.needsYou ? 1 : 0),
        title: s.repo ? `${s.name} · ${s.repo}` : s.name,
        ...(s.startedMs ? { startedMs: s.startedMs } : {}),
        ...(s.changes ? { changes: s.changes } : {}),
        ...(setupOf(s.setup) ? { setup: setupOf(s.setup)! } : {}),
        ...(cost !== undefined ? { cost: from.usd(Math.round(cost * 1_000_000)) } : {}),
      });
    }
    this.kept = keepCards(this.kept, out);
    return this.kept;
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
      const c = this.changes();
      try {
        globalThis.localStorage?.setItem(CHANGES_KEY, c);
      } catch {
        /* private window */
      }
    });
    // Another card: the column starts on its first file.
    effect(() => {
      this.selected();
      untracked(() => this.changesPath.set(null));
    });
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

  /**
   * Why IDE mode is unavailable for the selected session, or null. A session on
   * another machine has no files on this one (decision 0011 §4).
   */
  readonly ideBlocked = computed<string | null>(() => {
    if (this.face() !== "deck") return null;
    const c = this.current();
    return c?.chat?.via === "relay" ? `This session runs on ${c.machine}; IDE mode works on this machine's files.` : null;
  });

  /**
   * The mode switch (top bar, ⌥D). Agent → IDE with a local session selected
   * opens its workspace; with a remote one it refuses and says why.
   */
  switchFace(f: Face): void {
    if (f === this.face()) return;
    if (f === "ide") {
      const why = this.ideBlocked();
      if (why) {
        this.ui.flash(why);
        return;
      }
      this.openInIde();
      return;
    }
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
    // A CLI agent has no card here: its terminal is in IDE mode.
    if (id.startsWith("agent:")) {
      this.face.set("ide");
      this.ui.openAgent(id.slice("agent:".length));
      return;
    }
    this.face.set("deck");
    this.selected.set(id);
  }

  /**
   * The selected session in IDE mode: a local one opens its workspace (the
   * files, not a terminal on the session); a remote one is refused.
   */
  openInIde(card: DeckCard | null = this.current()): void {
    if (card?.chat?.via === "relay") {
      this.ui.flash(`This session runs on ${card.machine}; IDE mode works on this machine's files.`);
      return;
    }
    this.face.set("ide");
    if (!card?.chat) return;
    const project = projectFor(this.projects.all(), card.chat.repo);
    if (project) this.ui.openProject(project.id);
    else this.ui.openChat(card.chat);
  }

  /**
   * The empty state's "New session" and the rail's: the New session dialog,
   * over Agent mode (plan 09 B). The session it starts opens here, in Agent
   * mode's chat; IDE mode is never involved.
   */
  newSession(): void {
    this.face.set("deck");
    void this.opener.open().catch((e: unknown) => this.ui.flash(`New session could not open: ${e instanceof Error ? e.message : String(e)}`));
  }

  /** Change counts: an external agent's worktree, or a harness session's live changes. */
  totals(card: DeckCard): { add: number; del: number; files: number } | null {
    return card.agentId ? this.work.totalsFor(card.agentId) : (card.changes ?? null);
  }

  /**
   * The banner facts of the harness session the detail pane shows, published
   * by its chat panel: the deck draws them in its own header, and the chat
   * draws no banner of its own (one header, design App-01).
   */
  readonly chatHead = signal<{ address: string; head: ChatHead } | null>(null);

  /**
   * The harness session the detail pane shows, once its chat is up, published
   * by its chat panel: the changes column reads its live changes (and its
   * worktree diff, when the session is on this machine), and a review sent to
   * it goes in as one turn.
   */
  readonly chatLive = signal<{
    address: string;
    state: ChatState;
    readDiff: ((path: string) => Promise<{ old: string; new: string }>) | null;
    /** "Move to…" (platform decision 0014): `session.handoff` on this session; its steps arrive in the transcript. */
    move?: (to: string) => Promise<unknown>;
  } | null>(null);

  /**
   * Agent mode's changes column beside the conversation (T00): collapsed (the
   * toolbar's counter only), the changed files, or the files with the selected
   * one's diff. One state for every agent, kept across launches.
   */
  readonly changes = signal<ChangesState>(loadChangesState());
  /** The file the column shows (null: the first); reset when another card is picked. */
  readonly changesPath = signal<string | null>(null);
  /** Bumps to open the Expand review (E), wherever the focus is in Agent mode. */
  readonly expandAsk = signal(0);

  /**
   * "Changes" (or a file of an edits card): the column opens beside the
   * conversation — on `path`, with its diff, when given. In agent mode, in
   * place; never the IDE.
   */
  openChanges(path?: string | null): void {
    if (path) {
      this.changesPath.set(path);
      this.changes.set("expanded");
    } else if (this.changes() === "collapsed") {
      this.changes.set("column");
    }
  }

  /** The toolbar's Changes: the column, or collapsed again. */
  toggleChanges(): void {
    this.changes.set(this.changes() === "collapsed" ? "column" : "collapsed");
  }

  /** ⌥C: collapsed → column → column with the diff → collapsed. */
  cycleChanges(): void {
    this.changes.set(nextChangesState(this.changes()));
  }

  /** E: the Expand review of the selected card's changes. */
  expand(): void {
    this.expandAsk.update((n) => n + 1);
  }

  /** A message waiting for its harness session's chat to come up in the detail pane. */
  private readonly outbox = signal<{ address: string; text: string } | null>(null);

  /**
   * Sends `text` to a harness session as one turn (a review): its card is shown
   * in Agent mode and the text goes in once its chat is up. False when no card
   * holds that session.
   */
  sendToSession(address: string, text: string): boolean {
    const card = this.cards().find((c) => c.chat?.address === address);
    if (!card) return false;
    this.outbox.set({ address, text });
    this.reveal(card.id);
    return true;
  }

  private readonly flushOutbox = effect(() => {
    const out = this.outbox();
    const live = this.chatLive();
    if (!out || !live || live.address !== out.address) return;
    untracked(() => {
      this.outbox.set(null);
      void live.state.send(out.text);
    });
  });
}
