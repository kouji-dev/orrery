import { OrrIconComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, DestroyRef, Injector, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";
import { session } from "@orrery/cells";
import { type ChatReview, type ChatState, OrreryChatComponent, OrreryKeptSessionComponent, OrrerySessionRailComponent, chatHead } from "@orrery/chat";
import { type KeptEntry, type SessionCursor, readKept } from "@orrery/client";

import { AgentReviewService, HARNESS_REVIEW_PREFIX } from "../agents/agent-review.service";
import { ReviewStore } from "../agents/review.store";
import { CloudService } from "../cloud/cloud.service";
import { groupByFile } from "../workspace/review/send-review.component";
import { DeckService } from "../deck/deck.service";
import { setupLabel } from "../deck/deck-model";
import type { ChatTabTarget } from "../models";
import { UiStore } from "../ui/ui.store";
import { sameJson } from "../utils";
import { HarnessChatService, type OpenedChat, message } from "./harness-chat.service";
import { SessionChangesComponent } from "./session-changes.component";
import { HarnessSessionPickerComponent, type PickedSession } from "./session-picker.component";

/**
 * A chat tab (platform plan 05): `@orrery/chat` attached to a harness
 * session through `@orrery/client`. The session is on the local node, or on
 * any machine through the relay; both draw the same.
 *
 * Every Tier 1 element (banner, thread, message, input, footer, status,
 * overlay, dock, consent, …: harness decision 0042) is drawn by `orrery-chat`
 * — the banner too, except in Agent mode, where the deck's header draws its
 * facts (`chatHead`) so a session has one header, and the deck's changes
 * column draws its changes (`chatLive`);
 * the ADE says which session, and puts the rail beside it. Terminals stay for
 * the external agents (Claude Code, Codex, pi): this tab is the harness's own.
 */
@Component({
  selector: "app-harness-chat-panel",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, KjButtonComponent, KjSkeletonComponent, OrreryChatComponent, OrreryKeptSessionComponent, OrrerySessionRailComponent, HarnessSessionPickerComponent, SessionChangesComponent],
  host: { class: "hc-panel", "[attr.data-via]": "target()?.via ?? null" },
  template: `
    @if (target(); as t) {
      <!-- the deck draws its own header for a fixed session -->
      @if (!session()) {
      <header class="hc-bar" aria-label="Chat session">
        <orr-icon [name]="t.via === 'local' ? 'cpu' : 'globe'" size="sm" />
        <span class="hc-addr" data-testid="hc-address">{{ t.address }}</span>
        <span class="chip chip-sm">{{ t.via === "local" ? "local node" : (t.machineName ?? "relay") }}</span>
        @if (t.repo) { <span class="hc-repo" [title]="t.repo">{{ repoName(t.repo) }}</span> }
        @if (t.branch) { <span class="chip chip-sm">{{ t.branch }}</span> }
        @if (setupWord(); as w) { <span class="chip chip-sm hc-setup" data-testid="hc-setup" [attr.data-failed]="w === 'setup failed' ? '' : null">{{ w }}</span> }
        @if (chat()) {
          <kj-button kjVariant="outline" kjSize="sm" data-testid="hc-open-changes" [attr.aria-pressed]="view() === 'changes'" (click)="toggleChanges()" title="Review this session's changes here">
            <orr-icon name="diff" size="sm" /> Changes @if (changeCount() > 0) { <span class="chip chip-sm">{{ changeCount() }}</span> }
          </kj-button>
        }
        @if (!session()) {
          <kj-button kjVariant="ghost" kjSize="sm" class="hc-switch" data-testid="hc-switch" (click)="switchSession()">
            <orr-icon name="chevronD" size="sm" /> Switch session
          </kj-button>
        }
      </header>
      }
      @if (offline(); as off) {
        <!-- Its machine is offline: the session as Orrery Cloud keeps it, read-only (platform decision 0013 §7). -->
        <orrery-kept-session class="hc-chat" variant="agent" [entries]="keptEntries()" [machine]="off.name" [offlineSince]="off.since" [unsynced]="off.unsynced"
          [loading]="keptLoading()" [error]="keptError()" [status]="keptStatus()" [you]="cloud.you()" [targets]="moveTargets()" [canContinue]="true" [note]="keptNote()"
          (handoff)="moveTo($event.to)" (continued)="continueHere()" />
      } @else if (openError(); as e) {
        <div class="hc-fail" role="alert">
          <p>{{ e }}</p>
          <kj-button kjVariant="outline" (click)="reopen()">Retry</kj-button>
          @if (!session()) { <kj-button kjVariant="ghost" (click)="switchSession()">Pick another session</kj-button> }
        </div>
      } @else if (opened(); as o) {
        @if (view() === "changes" && chat(); as st) {
          <app-session-changes class="hc-changes" [state]="st" [readDiff]="readDiff()" [(path)]="changesPath" (back)="view.set('chat')" />
        }
        <orrery-chat class="hc-chat" [class.hc-away]="view() === 'changes'" [banner]="!session()" [connection]="o.connection" [address]="o.address" [machine]="o.machine" [you]="cloud.you()"
          [changesView]="!!session()" (openChanges)="openChanges($event)" (ready)="onReady($event)"
          [review]="reviewQueue()" (reviewEdit)="editReview($event)" (reviewRemove)="removeReview($event)" (reviewNote)="reviewNote.set($event)" (reviewSend)="sendReview($event)" (reviewDiscard)="discardReview()">
          <orrery-session-rail [state]="chat()" [openIn]="openIn()" [machine]="machine()" [mode]="ui.diffTreeMode() ? 'tree' : 'flat'" (modeChange)="ui.diffTreeMode.set($event === 'tree')" (openChange)="openChanges($event)" />
        </orrery-chat>
      } @else {
        <div class="hc-wait" aria-live="polite" aria-busy="true"><span class="hc-wait-line">Connecting to {{ t.address }}…</span><kj-skeleton kjSkeletonShape="text-block" [kjLines]="4" /></div>
      }
    } @else if (tabId()) {
      <app-harness-session-picker (picked)="pick($event)" />
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; background: var(--bg); }
      .hc-bar { display: flex; align-items: center; gap: var(--sp-4); min-height: round(calc(34px * var(--density)), 1px); flex: none; padding: 0 var(--sp-6); background: var(--panel); border-bottom: 1px solid var(--hair); color: var(--ink-3); font-size: var(--fs-badge); }
      .hc-addr { font-family: var(--font-mono); font-size: var(--fs-badge); color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .hc-repo { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .hc-switch { margin-left: auto; }
      .hc-setup { color: var(--st-running); }
      .hc-setup[data-failed] { color: var(--sem-del); }
      .hc-chat { flex: 1; min-height: 0; }
      .hc-chat.hc-away { display: none; }
      .hc-changes { flex: 1; min-height: 0; container-type: inline-size; }
      .hc-wait, .hc-fail { display: flex; gap: var(--sp-4); align-items: center; padding: var(--sp-8) var(--sp-10); color: var(--ink-3); margin: 0; flex-wrap: wrap; }
      .hc-wait { flex-direction: column; align-items: stretch; }
      .hc-wait-line { font-size: var(--fs-meta); }
      .hc-fail p { flex-basis: 100%; margin: 0; color: var(--sem-del); overflow-wrap: anywhere; }
    `,
  ],
})
export class HarnessChatPanelComponent {
  /** The chat tab this panel draws (its target, or the picker). */
  readonly tabId = input<string | null>(null);
  /** A fixed session instead of a tab's (the deck's detail pane): no picker, no switching. */
  readonly session = input<ChatTabTarget | null>(null);

  protected readonly ui = inject(UiStore);
  private readonly harness = inject(HarnessChatService);
  private readonly deck = inject(DeckService);
  private readonly reviews = inject(ReviewStore);
  /** The person's name for the chat's `you`: the Cloud account, else the OS user. */
  protected readonly cloud = inject(CloudService);
  /** Read on send only: the service reaches the agents store, which a chat tab does not otherwise need. */
  private readonly injector = inject(Injector);

  protected readonly target = computed<ChatTabTarget | null>(() => this.session() ?? this.ui.tabs().find((t) => t.id === this.tabId())?.chat ?? null, {
    equal: (a, b) => a === b || (!!a && !!b && a.via === b.via && a.address === b.address),
  });
  protected readonly opened = signal<OpenedChat | null>(null);
  protected readonly openError = signal<string | null>(null);
  protected readonly chat = signal<ChatState | null>(null);
  protected readonly openIn = computed(() => {
    const t = this.target();
    return t?.via === "relay" ? [t.machineName ?? t.address.split("/")[0]!, "this ADE"] : ["this machine", "this ADE"];
  });

  /** The machine a relayed session runs on: the rail's "streaming from …". */
  protected readonly machine = computed(() => {
    const t = this.target();
    return t?.via === "relay" ? (t.machineName ?? t.address.split("/")[0] ?? null) : null;
  });
  /** Setting up / setup failed, while a container session comes up (decision 0046 §3). */
  protected readonly setupWord = computed(() => {
    const v = this.chat()?.setup();
    return setupLabel(v, !!v && session.setupBusy(v)) ?? null;
  });
  protected readonly changeCount = computed(() => this.chat()?.rail().changesTotal.files ?? 0);
  /** A relayed session whose machine is offline: read from Orrery Cloud instead (platform decision 0013 §7). */
  protected readonly offline = computed(() => {
    const t = this.target();
    if (t?.via !== "relay") return null;
    const [machine, id] = t.address.split("/");
    const m = this.cloud.machineById().get(machine!);
    if (m?.presence !== "offline") return null;
    const s = this.cloud.sessions().find((x) => x.machine_id === machine && x.id === id);
    return { id: id!, name: m.name, since: m.last_seen_at ?? null, unsynced: s?.unsynced ?? null };
  }, { equal: sameJson });
  /** The kept log read so far, each `(epoch, seq)` once. */
  protected readonly keptEntries = signal<KeptEntry[]>([]);
  protected readonly keptLoading = signal(false);
  protected readonly keptError = signal<string | null>(null);
  /** The conversation, or its changes review in its place (agent mode; readiness entry 123). */
  protected readonly view = signal<"chat" | "changes">("chat");
  protected readonly changesPath = signal<string | null>(null);
  /** A session on this machine: its workspace (the node's `sessions.list` label) is readable, so the review diffs the worktree itself. */
  protected readonly readDiff = computed(() => {
    const t = this.target();
    if (t?.via !== "local") return null;
    const ws = this.harness.sessions().find((r) => r.id === t.address)?.label;
    return ws ? (path: string) => this.harness.fileDiff(ws, path) : null;
  });

  /**
   * The Agent-mode thread's review card (App-00 `rv.has`): the line comments queued on this session's
   * changes (`ReviewStore`, key `harness:<address>`), sent as one turn. Chat tabs outside the deck
   * have no changes column to comment in, so no queue.
   */
  private readonly reviewKey = computed(() => {
    const t = this.target();
    return this.session() && t ? HARNESS_REVIEW_PREFIX + t.address : null;
  });
  protected readonly reviewNote = signal("");
  protected readonly reviewQueue = computed<ChatReview | null>(() => {
    const key = this.reviewKey();
    const t = this.target();
    if (!key || !t) return null;
    const comments = this.reviews.list(key);
    if (comments.length === 0) return null;
    return {
      agent: t.address.split("/").pop() ?? t.address,
      note: this.reviewNote(),
      files: groupByFile(comments).map((g) => ({
        path: g.file,
        rows: g.items.map((c) => ({ id: c.id, line: c.fromLine === c.toLine ? `L${c.fromLine}` : `L${c.fromLine}-${c.toLine}`, text: c.note })),
      })),
    };
  });

  protected editReview(e: { id: string; text: string }): void {
    const key = this.reviewKey();
    if (key) this.reviews.update(key, e.id, e.text);
  }

  protected removeReview(id: string): void {
    const key = this.reviewKey();
    if (key) this.reviews.remove(key, id);
  }

  protected sendReview(note: string): void {
    const key = this.reviewKey();
    if (!key) return;
    this.injector.get(AgentReviewService).sendReview(key, this.reviews.buildPayload(key, note));
    this.reviews.clear(key);
    this.reviewNote.set("");
  }

  protected discardReview(): void {
    const key = this.reviewKey();
    if (key) this.reviews.clear(key);
    this.reviewNote.set("");
  }

  /** A first message waiting for its new session's chat. */
  private pendingFirst: { address: string; text: string } | null = null;
  private generation = 0;

  /** A move of the offline session in progress, step by step. */
  protected readonly keptStatus = signal<string | null>(null);
  /** Its machine is offline: the kept view instead of the stream (flips only, not every read). */
  private readonly away = computed(() => !!this.offline());
  /** What to do to bring its machine back ("Start Orrery on …"), from `continue`. */
  protected readonly keptNote = signal<string | null>(null);

  /** Move to…: every online machine of the account but the session's own (platform decision 0023 §4). */
  protected readonly moveTargets = computed(() => {
    const from = this.target()?.address.split("/")[0];
    return this.cloud
      .machines()
      .filter((m) => m.id !== from && m.presence !== "offline")
      .map((m) => ({ id: m.id, name: m.name }));
  }, { equal: sameJson });

  /**
   * Start & continue (`POST /sessions/:id/continue`, platform decision 0023 §4): an online machine
   * attaches, an instance that is off powers on (the chat attaches when it is online), and an own
   * computer that is off says the command to run there.
   */
  protected async continueHere(): Promise<void> {
    const off = this.offline();
    if (!off) return;
    this.keptError.set(null);
    this.keptNote.set(null);
    try {
      const c = await this.cloud.continueSession(off.id);
      if (c.action === "powering_on") this.keptStatus.set(`Starting ${this.cloud.machineName(c.machine_id)}… the session opens when it is online`);
      else if (c.action === "start_node") this.keptNote.set(`Start Orrery on ${this.cloud.machineName(c.machine_id)}: run ${c.command ?? "orrery node up"} there, and the session opens here.`);
      // `attach`: the machine is online; the next read of Cloud ends the kept view and attaches.
      await this.cloud.refresh();
    } catch (e) {
      this.keptError.set(`Not continued: ${e instanceof Error ? e.message : String(e)}`);
    }
  }

  /**
   * "Move to…" (or the older "Move to cloud") on an offline machine's session (platform decision
   * 0014 §6): its node can't be asked, so Cloud is; each step shows, then the panel follows the
   * session there.
   */
  protected async moveTo(where: string): Promise<void> {
    const off = this.offline();
    const from = this.target()?.address.split("/")[0];
    if (!off || !from) return;
    const to = where === "cloud" ? this.cloud.machines().find((m) => m.id !== from && m.kind === "instance" && m.presence !== "offline") : this.cloud.machineById().get(where);
    if (!to || to.presence === "offline") {
      this.keptError.set("No other machine is online to move it to: start Orrery on one, or add one in Orrery Cloud (Add machine), then move it.");
      return;
    }
    this.keptError.set(null);
    this.keptStatus.set(`Moving to ${to.name}…`);
    try {
      let job = await this.cloud.handoff(off.id, to.id);
      while (job.state !== "done") {
        if (job.state === "failed") {
          const files = job.detail?.files ?? [];
          this.keptError.set(`Not moved: ${job.error ?? "the move failed"}${files.length ? ` (${files.join(", ")})` : ""}`);
          return;
        }
        this.keptStatus.set(`Moving to ${job.target.name}${job.step ? ` · ${job.step}` : "…"}`);
        await new Promise((r) => setTimeout(r, 1000));
        job = await this.cloud.handoffStatus(off.id);
      }
      const next: ChatTabTarget = { via: "relay", address: `${job.target.machine_id}/${off.id}`, machineName: job.target.name };
      const tab = this.tabId();
      if (tab) this.ui.setChatTarget(tab, next);
      else this.ui.openChat(next);
      void this.cloud.refresh();
    } catch (e) {
      this.keptError.set(`Not moved: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      this.keptStatus.set(null);
    }
  }

  constructor() {
    void this.cloud.readOsUser();
    // Offline: read the kept log, then again every few seconds for what is new.
    effect((onCleanup) => {
      const off = this.offline();
      this.keptEntries.set([]);
      this.keptError.set(null);
      if (!off) return;
      let stop = false;
      let at: SessionCursor = {};
      const seen = new Set<string>();
      const read = async () => {
        this.keptLoading.set(untracked(this.keptEntries).length === 0);
        try {
          const got = await readKept((after) => this.cloud.sessionLog(off.id, after), at, seen);
          if (stop) return;
          at = got.cursor;
          if (got.entries.length) this.keptEntries.update((e) => [...e, ...got.entries]);
        } catch (e) {
          if (!stop) this.keptError.set(`Could not read the session from Orrery Cloud: ${e instanceof Error ? e.message : String(e)}`);
        } finally {
          if (!stop) this.keptLoading.set(false);
        }
      };
      untracked(() => void read());
      const timer = setInterval(() => void read(), 15_000);
      onCleanup(() => {
        stop = true;
        clearInterval(timer);
      });
    });
    // The session's own stream while its machine is up; the kept view while it is off. When it
    // comes back (or a powered-on instance is online) the chat attaches again (decision 0018 §3).
    effect(() => {
      const t = this.target();
      const away = this.away();
      untracked(() => {
        if (away) {
          void this.connect(null);
        } else {
          this.keptStatus.set(null);
          this.keptNote.set(null);
          void this.connect(t);
        }
      });
    });
    // In Agent mode the deck's changes column reads this session's chat (its
    // live changes, its worktree diff when the session is on this machine).
    effect(() => {
      const t = this.target();
      const st = this.chat();
      const readDiff = this.readDiff();
      if (!this.session() || !t) return;
      untracked(() => {
        const conn = this.opened()?.connection;
        const move = conn?.handoff ? (to: string) => conn.handoff!(to) : undefined;
        if (st) this.deck.chatLive.set({ address: t.address, state: st, readDiff, ...(move ? { move } : {}) });
        else if (this.deck.chatLive()?.address === t.address) this.deck.chatLive.set(null);
      });
    });
    // In the deck the deck's header carries the banner's facts (one header,
    // design App-01): publish them for the session this panel shows.
    effect(() => {
      const t = this.target();
      const st = this.chat();
      if (!this.session() || !t) return;
      const head = st ? chatHead(st, t.address) : null;
      untracked(() => {
        const cur = this.deck.chatHead();
        // every stream frame recomputes the head: publish only what moved (the deck's header re-renders on each set)
        if (head && cur?.address === t.address && sameJson(cur.head, head)) return;
        if (head) this.deck.chatHead.set({ address: t.address, head });
        else if (this.deck.chatHead()?.address === t.address) this.deck.chatHead.set(null);
      });
    });
    inject(DestroyRef).onDestroy(() => {
      const t = this.target();
      if (this.session() && t && this.deck.chatHead()?.address === t.address) this.deck.chatHead.set(null);
      if (this.session() && t && this.deck.chatLive()?.address === t.address) this.deck.chatLive.set(null);
      this.generation += 1;
      void this.opened()?.close();
    });
  }

  protected pick(p: PickedSession): void {
    const tab = this.tabId();
    this.pendingFirst = p.firstMessage ? { address: p.target.address, text: p.firstMessage } : null;
    if (tab) this.ui.setChatTarget(tab, p.target);
  }

  protected switchSession(): void {
    const tab = this.tabId();
    if (tab) this.ui.setChatTarget(tab, null);
  }

  protected reopen(): void {
    void this.connect(this.target());
  }

  protected onReady(state: ChatState): void {
    this.chat.set(state);
    const first = this.pendingFirst;
    if (first && first.address === this.target()?.address) {
      this.pendingFirst = null;
      void state.send(first.text);
    }
  }

  /**
   * A file clicked in the rail (or an edits card's "open changes →"): in Agent
   * mode the deck's changes column opens beside the conversation, on that
   * file; in a chat tab the review shows in place. Local or relayed alike;
   * never IDE mode's diff (readiness entry 123).
   */
  protected openChanges(path?: string | null): void {
    if (this.session()) {
      this.deck.openChanges(path ?? null);
      return;
    }
    this.changesPath.set(path ?? null);
    this.view.set("changes");
  }

  /** The bar's "Changes": the review, or back to the conversation. */
  protected toggleChanges(): void {
    if (this.view() === "changes") this.view.set("chat");
    else this.openChanges();
  }

  protected repoName(path: string): string {
    return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  }

  private async connect(t: ChatTabTarget | null): Promise<void> {
    const generation = ++this.generation;
    const previous = this.opened();
    this.opened.set(null);
    this.chat.set(null);
    this.openError.set(null);
    this.view.set("chat");
    this.changesPath.set(null);
    void previous?.close();
    if (!t) return;
    try {
      if (t.via === "local" && !(await this.harness.ensureLocal())) {
        throw new Error(this.harness.nodeError() ?? "the local node did not start");
      }
      if (generation !== this.generation) return;
      const opened = await this.harness.open(t, undefined, { onReplay: () => void this.connect(this.target()) });
      if (generation !== this.generation) {
        void opened.close();
        return;
      }
      this.opened.set(opened);
    } catch (e) {
      if (generation === this.generation) this.openError.set(message(e));
    }
  }
}
