import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, input, signal, untracked, viewChild } from "@angular/core";
import { KjSheetRef, KjSheetService } from "@kouji-ui/components";
import { type ChatConnection, type ChatState, OrreryChatComponent, OrrerySessionRailComponent } from "@orrery/chat";
import { type ChangesState, OrrChangesPanelComponent, OrrDotComponent, OrrPaneResizerComponent, type ReviewFile, fileLines, sameReviewFiles } from "@orrery/ui";

import { DEFAULT_AGENT } from "../lib/catalog";
import { CommandsSheetComponent, type CommandsSheetData, ConsentSheetComponent, type ConsentItem, InfoSheetComponent } from "../shell/sheets";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { RelayConnection, SESSION_STREAMS } from "../state/session-streams";
import { RAIL_WIDTH, UiStore } from "../state/ui.store";
import { SessionActivityComponent } from "../ui/session-activity.component";

/**
 * A session (design/CloudApp-03…06; the phone's chat, design/PhoneApp-05…08).
 * The same chat every client has (platform decision 0002 §4): `@orrery/chat`'s
 * `orrery-chat` draws the header, transcript, consent, dock and input; the rail
 * (plan, live changes, agents, context, open in) is `orrery-session-rail` on
 * the same stream. The web app only says which session, where it runs, and —
 * at phone width — puts consent and the rail in bottom sheets.
 */
@Component({
  selector: "cw-session-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrreryChatComponent, OrrerySessionRailComponent, OrrChangesPanelComponent, OrrDotComponent, OrrPaneResizerComponent, SessionActivityComponent],
  host: { class: "page session-page" },
  template: `
    @if (status(); as st) {
      <div class="session-status" role="status"><orr-dot state="running" pulse />{{ st }}</div>
    }
    @if (connection(); as c) {
      <orrery-chat
        class="cw-chat"
        [connection]="c"
        [address]="address()"
        [machine]="machineName()"
        [variant]="layout.phone() ? 'phone' : 'session'"
        [changesView]="!layout.phone()"
        [alsoIn]="machineName()"
        [you]="store.youName()"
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
  private readonly sheets = inject(KjSheetService);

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
  /** Starting on the node, reconnecting to the relay: what the chat is waiting for. */
  protected readonly status = signal<string | null>(null);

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
    const st = this.summary()?.state;
    return st === "running" || st === "waiting";
  });
  private readonly summary = computed(() => this.store.sessions().find((x) => x.id === this.session() && x.machine === this.machine()) ?? null);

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
      untracked(() => {
        this.closeSheet();
        this.shownFor = new Set();
        this.chat.set(null);
        this.changes.set("collapsed");
        this.changePath.set(null);
        this.status.set(null);
        this.connection.set(m && s ? this.streams.open(m, s, (st) => this.status.set(st)) : null);
      });
    });
    effect(() => {
      const s = this.session();
      const repo = this.summary()?.repo;
      this.ui.crumbs.set(s ? [repo && repo !== "—" ? repo.split("/").pop()! : "Sessions", s] : ["Sessions"]);
      this.ui.phoneSession.set(
        s ? { id: s, sub: `${this.machineName() ?? ""} · ${this.summary()?.agent ?? DEFAULT_AGENT}`, state: this.summary()?.state ?? "running", label: this.summary()?.label ?? "" } : null,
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
      this.closeSheet();
      this.ui.phoneSession.set(null);
    });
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
        where: `${this.machineName() ?? ""} · agent ${this.summary()?.agent ?? DEFAULT_AGENT}`,
        answer: (prompt: string, answer: Parameters<ChatState["answer"]>[1]) => void chat?.answer(prompt, answer),
      },
    });
  }

  private openInfo(): void {
    this.closeSheet();
    this.sheet = this.sheets.open(InfoSheetComponent, {
      ariaLabel: "Session details",
      data: { state: this.chat(), openIn: this.openIn(), machine: this.machine(), session: this.session(), live: this.live(), id: this.session(), dot: this.summary()?.state },
    });
    this.sheet.afterClosed$.subscribe(() => this.ui.sessionInfo.set(false));
  }

  private closeSheet(): void {
    this.sheet?.close();
    this.sheet = null;
  }
}

/** A file's read is kept per path and counts: a new edit reads it again. */
function readKey(f: { path: string; add?: number; del?: number }): string {
  return `${f.path} @ ${f.add ?? 0}/${f.del ?? 0}`;
}
