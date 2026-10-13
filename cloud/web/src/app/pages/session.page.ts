import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { KjSheetRef, KjSheetService } from "@kouji-ui/components";
import { type ChatConnection, type ChatState, OrreryChatComponent, OrrerySessionRailComponent } from "@orrery/chat";

import { DEFAULT_AGENT } from "../lib/catalog";
import { ConsentSheetComponent, type ConsentItem, InfoSheetComponent } from "../shell/sheets";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { SESSION_STREAMS } from "../state/session-streams";
import { ThemeService } from "../state/theme";
import { UiStore } from "../state/ui.store";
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
  imports: [OrreryChatComponent, OrrerySessionRailComponent, SessionActivityComponent],
  host: { class: "page session-page" },
  template: `
    @if (status(); as st) {
      <div class="session-status" role="status"><span class="live-dot"></span>{{ st }}</div>
    }
    @if (connection(); as c) {
      <orrery-chat class="cw-chat" [theme]="theme.resolved()" [connection]="c" [address]="address()" [machine]="machineName()" (ready)="chat.set($event)">
        @if (!layout.phone()) {
          <div class="cw-rail-col">
            <orrery-session-rail [theme]="theme.resolved()" [state]="chat()" [openIn]="openIn()" />
            <cw-session-activity [machine]="machine()!" [session]="session()!" [live]="live()" />
          </div>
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
  /** Pinned, not inherited: with `inherit` the chat derives its code ground from black, dark on Paper. */
  protected readonly theme = inject(ThemeService);
  private readonly streams = inject(SESSION_STREAMS);
  private readonly sheets = inject(KjSheetService);

  protected readonly chat = signal<ChatState | null>(null);
  protected readonly connection = signal<ChatConnection | null>(null);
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
      data: { state: this.chat(), openIn: this.openIn(), machine: this.machine(), session: this.session(), live: this.live(), id: this.session(), dot: this.summary()?.state, theme: this.theme.resolved() },
    });
    this.sheet.afterClosed$.subscribe(() => this.ui.sessionInfo.set(false));
  }

  private closeSheet(): void {
    this.sheet?.close();
    this.sheet = null;
  }
}
