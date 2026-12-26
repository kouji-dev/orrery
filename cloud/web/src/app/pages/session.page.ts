import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, input, signal, untracked, viewChild } from "@angular/core";
import { KjButtonComponent, KjSheetRef, KjSheetService } from "@kouji-ui/components";
import { Router } from "@angular/router";
import { type ChatConnection, type ChatState, OrreryChatComponent, OrreryKeptSessionComponent, OrrerySessionRailComponent } from "@getorrery/chat";
import { type KeptEntry, type SessionCursor, readKept, resumeFrom } from "@getorrery/client";
import { type ChangesState, OrrChangesPanelComponent, OrrDotComponent, OrrPaneResizerComponent, type ReviewFile, fileLines, sameReviewFiles } from "@getorrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import { DEFAULT_AGENT } from "../lib/catalog";
import { CommandsSheetComponent, type CommandsSheetData, ConsentSheetComponent, type ConsentItem, InfoSheetComponent } from "../shell/sheets";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { LayoutService } from "../state/layout";
import { RelayConnection, SESSION_STREAMS } from "../state/session-streams";
import { RAIL_WIDTH, UiStore } from "../state/ui.store";
import { SessionActivityComponent } from "../ui/session-activity.component";

/**
 * A session (design/CloudApp-03…06; the phone's chat, design/PhoneApp-05…08).
 * The same chat every client has (platform decision 0002 §4): `@getorrery/chat`'s
 * `orrery-chat` draws the header, transcript, consent, dock and input; the rail
 * (plan, live changes, agents, context, open in) is `orrery-session-rail` on
 * the same stream. The web app only says which session, where it runs, and —
 * at phone width — puts consent and the rail in bottom sheets.
 */
@Component({
  selector: "cw-session-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, OrreryChatComponent, OrreryKeptSessionComponent, OrrerySessionRailComponent, OrrChangesPanelComponent, OrrDotComponent, OrrPaneResizerComponent, SessionActivityComponent],
  host: { class: "page session-page" },
  template: `
    @if (link(); as l) {
      <div class="session-status" [attr.role]="l.stuck ? 'alert' : 'status'" data-testid="link-status">
        @if (!l.stuck) { <orr-dot state="running" pulse /> }
        <span>{{ l.text }}</span>
        @if (l.stuck) { <button type="button" class="o-btn o-btn--outline" [class.o-btn--tap]="layout.phone()" (click)="reconnect()">Reconnect</button> }
      </div>
    }
    @if (status(); as st) {
      <div class="session-status" role="status"><orr-dot state="running" pulse />{{ st }}</div>
    }
    @if (moveAsk(); as ask) {
      <!-- [handoff] untracked = "ask" (platform decision 0014 §4): the files, then the person's answer. -->
      <div class="session-status" role="alert">
        {{ ask.files.length }} untracked file{{ ask.files.length === 1 ? "" : "s" }} on {{ machineName() }}: {{ ask.files.join(", ") }}
        <kj-button kjVariant="outline" kjSize="sm" (click)="moveTo(ask.to, 'include')">Move them too</kj-button>
        <kj-button kjVariant="ghost" kjSize="sm" (click)="moveTo(ask.to, 'skip')">Leave them here</kj-button>
      </div>
    }
    @if (offline()) {
      <div class="session-status continue-bar" role="status" data-testid="continue-bar">
        @if (continueCmd(); as c) {
          <span>Start Orrery on <b>{{ machineName() }}</b>, then this session continues:</span>
          <code class="mono">{{ c }}</code>
        } @else if (waiting()) {
          <orr-dot state="running" pulse />Powering on {{ machineName() }}… this page continues when it is online.
        } @else {
          <kj-button kjVariant="default" kjSize="sm" [kjLoading]="continuing()" (click)="continueHere()">Start &amp; continue</kj-button>
          @if (onlineTargets().length) {
            <span class="muted small">or move to</span>
            @for (t of onlineTargets(); track t.id) {
              <kj-button kjVariant="outline" kjSize="sm" (click)="moveTo(t.id)">{{ t.name }}</kj-button>
            }
          }
        }
      </div>
      <!-- Its machine is offline: the session as Cloud keeps it, read-only (platform decision 0013 §7). -->
      <orrery-kept-session
        class="cw-chat"
        [entries]="keptEntries()"
        [machine]="machineName()"
        [offlineSince]="kept()?.offline_since ?? machineSeen()"
        [unsynced]="kept()?.unsynced ?? summary()?.unsynced ?? null"
        [loading]="keptLoading()"
        [error]="keptError()"
        [you]="store.youName()"
        [variant]="layout.phone() ? 'phone' : 'session'"
        (handoff)="moveToCloud()"
      />
    } @else if (connection(); as c) {
      <orrery-chat
        class="cw-chat"
        [connection]="c"
        [address]="address()"
        [machine]="machineName()"
        [variant]="layout.phone() ? 'phone' : 'session'"
        [changesView]="!layout.phone()"
        [alsoIn]="machineName()"
        [you]="store.youName()"
        [moveTargets]="moveTargets()"
        (moveTo)="moveTo($event)"
        (ready)="chat.set($event)"
        (openChanges)="openChanges($event)"
        (commandsRequest)="openCommands($event)"
      >
        @if (!layout.phone()) {
          @if (changes() !== "expanded") {
            <orr-pane-resizer side="right" label="Resize the session panel" [width]="ui.railWidth()" (widthChange)="ui.setRailWidth($event)" (reset)="ui.setRailWidth(railDefault)" />
          }
          @if (changes() !== "collapsed") {
            <!-- "open changes →" / a changed file: the changes view (App-00's, shared by every client) -->
            <orr-changes-panel
              class="cw-changes"
              [style.width.px]="changes() === 'expanded' ? null : ui.railWidth()"
              [files]="reviewFiles()"
              [(state)]="changes"
              [(selected)]="changePath"
              [mode]="ui.fileListMode()"
              (modeChange)="ui.setFileListMode($event)"
              [reviewTitle]="'Review · ' + (session() ?? '')"
              [openable]="false"
              [emptyText]="diffNote()"
            />
          } @else {
            <div class="cw-rail-col" [style.width.px]="ui.railWidth()">
              <orrery-session-rail [state]="chat()" [openIn]="openIn()" [mode]="ui.fileListMode()" (modeChange)="ui.setFileListMode($event)" (openChange)="openChanges($event)" />
              <cw-session-activity [machine]="machine()!" [session]="session()!" [live]="live()" />
            </div>
          }
        }
      </orrery-chat>
    }
  `,
})
export class SessionPage {
  readonly machine = input<string | undefined>(undefined);
  readonly session = input<string | undefined>(undefined);
  /** `?review=1`: open the waiting consent at once (the needs-you card, a push). */
  readonly review = input<string | undefined>(undefined);

  protected readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  protected readonly layout = inject(LayoutService);
  protected readonly railDefault = RAIL_WIDTH;
  private readonly streams = inject(SESSION_STREAMS);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly sheets = inject(KjSheetService);
  private readonly router = inject(Router);
  /** The account's other machines, for the header's "Move to…" (platform decision 0014 §9). */
  protected readonly moveTargets = computed(() =>
    this.store.machinesRaw()
      .filter((m) => m.id !== this.machine() && m.presence !== "offline")
      .map((m) => ({ id: m.id, name: m.name, presence: m.presence })),
  );
  /** Every online machine but this one, instances and computers alike (decision 0023 §4). */
  protected readonly onlineTargets = this.moveTargets;
  protected readonly continuing = signal(false);
  /** An instance is powering on: the page waits for it, then continues. */
  protected readonly waiting = signal(false);
  /** An own computer is off: what to run on it. */
  protected readonly continueCmd = signal<string | null>(null);
  private gone = false;
  /** The source asked about its untracked files: which, and where to. */
  protected readonly moveAsk = signal<{ to: string; files: string[] } | null>(null);

  protected readonly chat = signal<ChatState | null>(null);
  /** The changes view beside the chat: collapsed (the rail shows), the file list, or list + diff. */
  protected readonly changes = signal<ChangesState>("collapsed");
  protected readonly changePath = signal<string | null>(null);
  protected readonly connection = signal<ChatConnection | null>(null);
  /** Both sides of a file, read on its node, by path · counts; a string says why not. */
  private readonly read = signal<ReadonlyMap<string, { old: string; new: string } | string>>(new Map());
  /** A file read on the node shows as IDE mode does (Monaco); one being read shows the spinner; one that could not be read keeps the transcript's diff. */
  protected readonly reviewFiles = computed<ReviewFile[]>(
    () => {
      const wanted = this.wanted();
      return (this.chat()?.changes() ?? []).map((f) => {
        const got = this.read().get(readKey(f));
        if (typeof got === "object") return { ...f, lines: f.lines.length > 0 ? f.lines : fileLines(got.old, got.new), before: got.old, after: got.new };
        return got === undefined && wanted.has(f.path) ? { ...f, reading: true } : f;
      });
    },
    { equal: sameReviewFiles },
  );
  private readonly panel = viewChild(OrrChangesPanelComponent);
  /** The files on screen, read on the node: the panel's, and while the review dialog is open all of its (N / P walks every change). */
  private readonly wanted = computed(() => {
    const out = new Set<string>();
    if (!(this.connection() instanceof RelayConnection) || this.changes() === "collapsed") return out;
    const shown = this.shown();
    if (shown) out.add(shown.path);
    for (const p of this.panel()?.reviewing() ?? []) out.add(p);
    return out;
  });
  private readonly shown = computed(() => {
    const files = this.chat()?.changes() ?? [];
    return files.find((f) => f.path === this.changePath()) ?? files[0] ?? null;
  });
  protected readonly diffNote = computed(() => {
    const f = this.shown();
    const got = f ? this.read().get(readKey(f)) : undefined;
    if (typeof got === "string" && !f!.lines.length) return `Could not read ${f!.path} on ${this.machineName() ?? "its machine"}: ${got}`;
    return f && got === undefined ? `Reading ${f.path} on ${this.machineName() ?? "its machine"}…` : "No changes in this file.";
  });
  /** A move's step, or the session read again: what the page is waiting for. */
  protected readonly status = signal<string | null>(null);
  /** Starting on the node, reconnecting to the relay; `stuck` when it waits for the person. */
  protected readonly link = signal<{ text: string; stuck: boolean } | null>(null);

  protected readonly address = computed(() => `${this.machine()}/${this.session()}`);
  protected readonly machineName = computed(() => {
    const id = this.machine();
    return this.store.machines().find((m) => m.id === id)?.name ?? id ?? null;
  });
  protected readonly openIn = computed(() => {
    const name = this.machineName();
    return name ? [name, this.layout.phone() ? "this phone" : "this browser"] : ["this browser"];
  });
  /** Running or waiting: the activity refreshes every few seconds. */
  protected readonly live = computed(() => {
    const st = this.summaryView()?.state;
    return st === "running" || st === "waiting";
  });
  private readonly summaryView = computed(() => this.store.sessions().find((x) => x.id === this.session() && x.machine === this.machine()) ?? null);
  protected readonly summary = computed(() => this.store.sessionsRaw().find((x) => x.id === this.session() && x.machine_id === this.machine()) ?? null);

  /** The session as Cloud keeps it (`GET /sessions/kept`), when it does. */
  protected readonly kept = computed(() => this.store.kept().find((k) => k.id === this.session()) ?? null);
  /** Its machine is offline: the session is read from Cloud, not through the relay. */
  protected readonly offline = computed(() => this.store.machinesRaw().find((x) => x.id === this.machine())?.presence === "offline");
  protected readonly machineSeen = computed(() => this.store.machinesRaw().find((x) => x.id === this.machine())?.last_seen_at ?? null);
  /** The kept log read so far, deduplicated on `(epoch, seq)`. */
  protected readonly keptEntries = signal<KeptEntry[]>([]);
  protected readonly keptLoading = signal(false);
  protected readonly keptError = signal<string | null>(null);
  /** Which session the cursor is for. */
  private held: string | null = null;
  /** This page's cursor (platform decision 0013 §6): the epoch the live frames are under, the last kept entry read. */
  private cursor: SessionCursor = {};
  private keptAt: SessionCursor = {};
  private seen = new Set<string>();

  /** The first consent waiting in the transcript. */
  private readonly pendingConsent = computed<ConsentItem | null>(() => {
    const items = this.chat()?.items() ?? [];
    return (items.find((i) => i.kind === "consent" && !i.answering) as ConsentItem | undefined) ?? null;
  });

  private sheet: KjSheetRef<unknown> | null = null;
  private shownFor = new Set<string>();

  constructor() {
    effect(() => {
      const m = this.machine();
      const s = this.session();
      const offline = this.offline();
      // Whether the machine is online is known once the lists loaded: no relay attach before.
      const known = this.store.load() === "ready" || this.store.stale();
      // The lease epoch Cloud holds: when it moves (a handoff, a node restarted or
      // replaced), the frames held are partial and the session is read again.
      const epoch = this.kept()?.epoch;
      untracked(() => {
        const key = `${m}/${s}`;
        const same = key === this.held;
        const live = same && !offline && this.connection() !== null;
        if (!known && same) return;
        if (live && !resumeFrom(this.cursor, epoch).replay) {
          this.cursor = { ...this.cursor, epoch };
          return;
        }
        if (!same) {
          this.held = key;
          this.keptAt = {};
          this.seen = new Set();
          this.keptEntries.set([]);
        }
        this.cursor = { epoch };
        this.closeSheet();
        this.shownFor = new Set();
        this.chat.set(null);
        this.changes.set("collapsed");
        this.changePath.set(null);
        this.status.set(live ? "The session moved to another epoch; reading it again…" : null);
        // The one before hangs up, or it would go on reconnecting for nobody.
        void this.connection()?.close?.();
        this.link.set(null);
        const open = m && s && known && !offline;
        const mine: ChatConnection | null = open
          ? this.streams.open(m, s, (text, stuck = false) => {
              if (this.connection() !== mine) return;
              this.status.set(null);
              this.link.set(text === null ? null : { text, stuck });
            })
          : null;
        this.connection.set(mine);
      });
    });
    // Moved (platform decision 0014), from here or from any screen: the page
    // follows the lease to the machine that holds the session now.
    effect(() => {
      const k = this.kept();
      const m = this.machine();
      const s = this.session();
      if (!k || !m || !s || k.lease !== "held" || k.machine_id === m) return;
      untracked(() => void this.router.navigate(["/sessions", k.machine_id, s]));
    });
    // Offline: read the kept log, and again every few seconds for what is new.
    effect((onCleanup) => {
      const s = this.session();
      if (!this.offline() || !s) return;
      let stop = false;
      const read = async () => {
        this.keptLoading.set(this.keptEntries().length === 0);
        try {
          const got = await readKept((after) => this.api.sessionLog(s, after), this.keptAt, this.seen);
          if (stop) return;
          this.keptAt = got.cursor;
          if (got.entries.length) this.keptEntries.update((e) => [...e, ...got.entries]);
          this.keptError.set(null);
        } catch (e) {
          if (!stop) this.keptError.set(`Could not read the session from Orrery Cloud: ${errorText(e)}`);
        } finally {
          if (!stop) this.keptLoading.set(false);
        }
      };
      untracked(() => void read());
      const t = setInterval(() => void read(), KEPT_POLL_MS);
      onCleanup(() => {
        stop = true;
        clearInterval(t);
      });
    });
    effect(() => {
      const s = this.session();
      const repo = this.summaryView()?.repo;
      this.ui.crumbs.set(s ? [repo && repo !== "—" ? repo.split("/").pop()! : "Sessions", s] : ["Sessions"]);
      this.ui.phoneSession.set(
        s ? { id: s, sub: `${this.machineName() ?? ""} · ${this.summaryView()?.agent ?? DEFAULT_AGENT}`, state: this.summaryView()?.state ?? "running", label: this.summaryView()?.label ?? "" } : null,
      );
    });
    // The files on screen: both sides read on their node, once per change.
    const inFlight = new Set<string>();
    effect(() => {
      const wanted = this.wanted();
      const files = this.chat()?.changes() ?? [];
      const conn = this.connection();
      if (!(conn instanceof RelayConnection)) return;
      for (const f of files) {
        const key = readKey(f);
        if (!wanted.has(f.path) || inFlight.has(key) || untracked(this.read).has(key)) continue;
        inFlight.add(key);
        const put = (v: { old: string; new: string } | string) => {
          inFlight.delete(key);
          this.read.update((m) => new Map(m).set(key, v));
        };
        conn.readDiff(f.path).then(
          (d) => put(d),
          (e: unknown) => put(e instanceof Error ? e.message : String(e)),
        );
      }
    });
    // Phone, or opened from a push (`?review=1`): a consent goes to the bottom sheet, once per prompt.
    effect(() => {
      const item = this.pendingConsent();
      const phone = this.layout.phone() || !!this.review();
      untracked(() => {
        if (!phone || !item || this.shownFor.has(item.prompt.id)) return;
        this.shownFor.add(item.prompt.id);
        this.openConsent(item);
      });
    });
    // Phone: the header's details button.
    effect(() => {
      const open = this.ui.sessionInfo();
      untracked(() => {
        if (open) this.openInfo();
      });
    });
    inject(DestroyRef).onDestroy(() => {
      this.gone = true;
      void this.connection()?.close?.();
      this.closeSheet();
      this.ui.phoneSession.set(null);
    });
  }

  protected reconnect(): void {
    const c = this.connection();
    if (c instanceof RelayConnection) c.reconnect();
  }

  /** The kept view's "Move" button: to an online instance, else any online machine. */
  protected moveToCloud(): void {
    const online = this.moveTargets();
    const to = online.find((m) => this.store.machinesRaw().find((x) => x.id === m.id)?.kind === "instance") ?? online[0];
    if (!to) {
      this.toasts.error("No machine is online to move it to: use Start & continue, or add one (Add machine).");
      return;
    }
    void this.moveTo(to.id);
  }

  /**
   * Start & continue (decision 0023 §4): Cloud says whether the machine is up (attach), an instance
   * is powering on (wait for it), or an own computer has to be started by hand (the command).
   */
  protected async continueHere(): Promise<void> {
    const s = this.session();
    if (!s) return;
    this.continuing.set(true);
    try {
      let r = await this.api.continueSession(s);
      if (r.action === "start_node") {
        this.continueCmd.set(r.command ?? "orrery node up");
        return;
      }
      if (r.action === "powering_on") {
        this.waiting.set(true);
        while (!this.gone && this.offline()) {
          await new Promise((res) => setTimeout(res, 3000));
          await this.store.refreshMachines().catch(() => undefined);
        }
        this.waiting.set(false);
        if (this.gone) return;
        r = await this.api.continueSession(s);
      }
      await this.store.refreshMachines();
      if (r.machine_id !== this.machine()) await this.router.navigate(["/sessions", r.machine_id, s]);
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.waiting.set(false);
      this.continuing.set(false);
    }
  }

  /**
   * Move the session (platform decision 0014): Cloud's job, followed step by
   * step in the status line until the other machine holds it, then the page
   * follows it there. A refusal says why, with the files it names.
   */
  protected async moveTo(to: string, untracked?: "include" | "skip"): Promise<void> {
    const s = this.session();
    if (!s) return;
    this.moveAsk.set(null);
    try {
      let job = await this.api.handoff(s, to, untracked);
      while (job.state !== "done") {
        if (job.state === "failed") {
          this.status.set(null);
          const files = job.detail?.files ?? [];
          if (job.code === "untracked_ask" && files.length) {
            this.moveAsk.set({ to, files });
            return;
          }
          this.toasts.error(`Not moved: ${job.error ?? "the move failed"}${files.length ? ` (${files.join(", ")})` : ""}`);
          return;
        }
        this.status.set(`Moving to ${job.target.name}${job.step ? ` · ${job.step}` : "…"}`);
        await new Promise((r) => setTimeout(r, 1000));
        job = await this.api.handoffStatus(s);
      }
      this.status.set(null);
      this.toasts.ok(`Moved to ${job.target.name}`);
      await this.router.navigate(["/sessions", job.target.machine_id, s]);
    } catch (e) {
      this.status.set(null);
      this.toasts.error(`Not moved: ${errorText(e)}`);
    }
  }

  /** "open changes →" (null: every file) or a file (its diff beside the list). */
  protected openChanges(path: string | null): void {
    if (path) {
      this.changePath.set(path);
      this.changes.set("expanded");
    } else if (this.changes() === "collapsed") {
      this.changes.set("column");
    }
  }

  /** The phone's `/` button: the Commands sheet (design/PhoneApp-10). */
  protected openCommands(req: CommandsSheetData): void {
    this.closeSheet();
    this.sheet = this.sheets.open(CommandsSheetComponent, { ariaLabel: "Commands", data: req });
  }

  private openConsent(item: ConsentItem): void {
    this.closeSheet();
    const chat = this.chat();
    this.sheet = this.sheets.open(ConsentSheetComponent, {
      ariaLabel: "Permission request",
      data: {
        item,
        where: `${this.machineName() ?? ""} · agent ${this.summaryView()?.agent ?? DEFAULT_AGENT}`,
        answer: (prompt: string, answer: Parameters<ChatState["answer"]>[1]) => void chat?.answer(prompt, answer),
      },
    });
  }

  private openInfo(): void {
    this.closeSheet();
    this.sheet = this.sheets.open(InfoSheetComponent, {
      ariaLabel: "Session details",
      data: { state: this.chat(), openIn: this.openIn(), machine: this.machine(), session: this.session(), live: this.live(), id: this.session(), dot: this.summaryView()?.state },
    });
    this.sheet.afterClosed$.subscribe(() => this.ui.sessionInfo.set(false));
  }

  private closeSheet(): void {
    this.sheet?.close();
    this.sheet = null;
  }
}

/** How often an offline session's kept log is read again. */
export const KEPT_POLL_MS = 15_000;

/** A file's read is kept per path and counts: a new edit reads it again. */
function readKey(f: { path: string; add?: number; del?: number }): string {
  return `${f.path} @ ${f.add ?? 0}/${f.del ?? 0}`;
}
