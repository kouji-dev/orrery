import type { KeptPage } from "@orrery/client";
import { type CloudEvent, SseParser, type SseEvent, cloudEventOf } from "@orrery/client/cloud-events";
import { Injectable, computed, inject, signal } from "@angular/core";

import {
  type CloudAccount,
  type CloudContinue,
  type CloudError,
  type CloudHandoff,
  type CloudMachine,
  type CloudSession,
  type CloudStatus,
  HARNESS_BACKEND,
  type LoginStart,
  cloudError,
} from "../harness-chat/harness-backend";
import { sameJson } from "../utils";
import { type CloudLink, linkAfterFailure, noEventStream } from "./cloud-link";

/** How often the fleet polls Cloud while the event stream is down (decision 0024 §3): "retry in …" when polling only. */
const POLL_EVERY_MS = 15_000;

/** Where a sign-in stands. */
export type SignInPhase =
  | { phase: "idle" }
  | { phase: "starting"; relay: string }
  | { phase: "waiting"; relay: string; start: LoginStart }
  | { phase: "error"; relay: string; message: string };

const RELAY_KEY = "orrery.cloud.relay";

function rememberedRelay(): string {
  try {
    return globalThis.localStorage?.getItem(RELAY_KEY) ?? "";
  } catch {
    return "";
  }
}

/**
 * Orrery Cloud from the ADE (platform plan 05): the sign-in, the machines and
 * sessions on the account, and what to say when the cloud cannot be reached or
 * refuses the token.
 *
 * The token never reaches this side except for one relay connection's
 * `Hello` (`relayTicket`): the Rust side keeps it in an owner-only file under
 * the app data dir and makes the control-plane calls (`src-tauri/src/cloud`).
 * The relay address typed here is a convenience the sign-in form remembers;
 * the one that counts is the one stored with the token.
 */
@Injectable({ providedIn: "root" })
export class CloudService {
  private readonly backend = inject(HARNESS_BACKEND);

  readonly status = signal<CloudStatus | null>(null, { equal: sameJson });
  readonly signIn = signal<SignInPhase>({ phase: "idle" });
  readonly machines = signal<CloudMachine[]>([], { equal: sameJson });
  readonly sessions = signal<CloudSession[]>([], { equal: sameJson });
  /** The last cloud call's failure, split into what happened and what to do. */
  readonly error = signal<CloudError | null>(null);
  readonly loading = signal(false);
  readonly relayDraft = signal(rememberedRelay());

  readonly signedIn = computed(() => !!this.status()?.signedIn);
  /** The signed-in account (`GET /me`); null signed out or not read yet. */
  readonly account = signal<CloudAccount | null>(null, { equal: sameJson });
  /** The person logged in to this computer; null unknown. */
  readonly osUser = signal<string | null>(null);
  /**
   * The person using this ADE, by name, for the chat's `you`: the signed-in
   * Cloud account's name (else its GitHub login, else its email), else the OS user.
   */
  readonly you = computed(() => {
    const a = this.account();
    return a?.name?.trim() || a?.github_login?.trim() || a?.email?.trim() || this.osUser()?.trim() || null;
  });
  private osUserRead = false;

  /** One page of a kept session's log, for an offline machine's session (platform decision 0013). */
  sessionLog(session: string, after?: string): Promise<KeptPage> {
    if (!this.backend.cloudSessionLog) return Promise.reject(new Error("this ADE cannot read sessions from Orrery Cloud yet"));
    return this.backend.cloudSessionLog(session, after);
  }

  /** Ask Orrery Cloud to move a session to another machine (platform decision 0014). */
  handoff(session: string, to: string): Promise<CloudHandoff> {
    if (!this.backend.cloudHandoff) return Promise.reject(new Error("this ADE cannot move sessions through Orrery Cloud yet"));
    return this.backend.cloudHandoff(session, to);
  }

  /** Where that move stands. */
  handoffStatus(session: string): Promise<CloudHandoff> {
    if (!this.backend.cloudHandoffStatus) return Promise.reject(new Error("this ADE cannot move sessions through Orrery Cloud yet"));
    return this.backend.cloudHandoffStatus(session);
  }

  /** Continue a session whose machine may be off (`POST /sessions/:id/continue`, platform decision 0023 §4). */
  continueSession(session: string): Promise<CloudContinue> {
    if (!this.backend.cloudSessionContinue) return Promise.reject(new Error("this ADE cannot continue sessions through Orrery Cloud yet"));
    return this.backend.cloudSessionContinue(session);
  }

  // ---- the one Cloud connection (platform plan 14 step 6, decision 0024) ----

  /** Where the Cloud connection stands: what the status bar and Settings show. */
  readonly link = signal<CloudLink>({ state: "signed_out" }, { equal: sameJson });
  /** The event stream is open: the fleet stops polling Cloud while it is. */
  readonly eventsUp = signal(false);
  /** Each session's lease epoch, as `lease` events said (decision 0013 §6). */
  readonly epochs = signal<Record<string, number>>({}, { equal: sameJson });
  private readonly listeners = new Set<(e: CloudEvent) => void>();
  private linkWanted = false;
  private running = false;
  /** This Cloud has no event stream (an older one): the link is what the polls say. */
  private pollOnly = false;
  private linkGen = 0;
  private streamId: number | null = null;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private attempt = 0;
  private lastEventId: string | null = null;
  private soon: Promise<void> | null = null;

  /** Hear every Cloud event (after the service re-read what it names). Returns the unsubscribe. */
  onEvent(fn: (e: CloudEvent) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** Keep the Cloud connection while signed in (idempotent; the fleet starts it with the shell). */
  startLink(): void {
    this.linkWanted = true;
    void this.refresh();
  }

  /** Connect again now (Settings' Retry, a new sign-in), the backoff from the start. */
  retryLink(): void {
    this.stopLink();
    this.attempt = 0;
    this.pollOnly = false;
    if (this.link().state === "sign_in_again") this.link.set({ state: "connecting" });
    void this.refresh();
  }

  /** Re-read the machines and sessions shortly: the events of one change come in a burst. */
  refreshSoon(): Promise<void> {
    this.soon ??= new Promise<void>((r) => setTimeout(r, 150)).then(async () => {
      this.soon = null;
      await this.refreshing;
      await this.refresh();
    });
    return this.soon;
  }

  private syncLink(): void {
    if (!this.linkWanted) return;
    if (!this.signedIn()) {
      this.stopLink();
      this.pollOnly = false;
      this.lastEventId = null;
      this.link.set({ state: "signed_out" });
      return;
    }
    if (this.running || this.pollOnly || this.link().state === "sign_in_again") return;
    void this.openLink();
  }

  private async openLink(): Promise<void> {
    if (!this.backend.cloudEvents) {
      this.pollOnly = true;
      this.link.set(this.error() ? this.polledLink(this.error()!) : { state: "connected" });
      return;
    }
    this.running = true;
    const gen = ++this.linkGen;
    this.link.set({ state: "connecting" });
    const parser = new SseParser();
    try {
      const id = await this.backend.cloudEvents(this.lastEventId, (m) => {
        if (gen !== this.linkGen) return;
        if (m.t === "chunk") for (const e of parser.push(m.data)) this.heard(e, parser);
        else this.dropped(gen, m.error);
      });
      if (gen !== this.linkGen) {
        void this.backend.cloudEventsClose?.(id);
        return;
      }
      this.streamId = id;
      this.attempt = 0;
      this.eventsUp.set(true);
      this.link.set({ state: "connected" });
      // What changed while it was down.
      void this.refreshSoon();
    } catch (e) {
      if (gen === this.linkGen) this.failed(cloudError(e));
    }
  }

  private heard(e: SseEvent, parser: SseParser): void {
    if (parser.lastEventId) this.lastEventId = parser.lastEventId;
    const ev = cloudEventOf(e);
    if (!ev) return;
    if (ev.kind === "lease") this.epochs.update((m) => ({ ...m, [ev.session_id]: ev.epoch }));
    // An event is a hint: re-read what it names through the routes the ADE already uses.
    if (ev.kind !== "config") void this.refreshSoon();
    for (const l of this.listeners) l(ev);
  }

  private dropped(gen: number, error: string | null): void {
    if (gen !== this.linkGen) return;
    this.linkGen += 1;
    this.failed(cloudError(error ?? "unreachable: Orrery Cloud closed the event stream"));
  }

  private failed(e: CloudError): void {
    this.streamId = null;
    this.eventsUp.set(false);
    if (noEventStream(e)) {
      this.running = false;
      this.pollOnly = true;
      this.link.set({ state: "connected" });
      return;
    }
    const next = linkAfterFailure(e, this.attempt, Date.now());
    this.link.set(next);
    if (next.state !== "unreachable") {
      this.running = false;
      return;
    }
    this.attempt += 1;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      if (this.running) void this.openLink();
    }, Math.max(0, next.retryAt - Date.now()));
  }

  private stopLink(): void {
    this.running = false;
    this.linkGen += 1;
    if (this.retryTimer) clearTimeout(this.retryTimer);
    this.retryTimer = null;
    const id = this.streamId;
    this.streamId = null;
    this.eventsUp.set(false);
    if (id !== null) void this.backend.cloudEventsClose?.(id);
  }

  /** The link as a poll's failure says it, when Cloud has no stream. */
  private polledLink(e: CloudError): CloudLink {
    const l = linkAfterFailure(e, 0, Date.now());
    return l.state === "unreachable" ? { ...l, retryAt: Date.now() + POLL_EVERY_MS } : l;
  }

  /** Machines by id, for naming a session's machine. */
  readonly machineById = computed(() => new Map(this.machines().map((m) => [m.id, m])));

  private pollTimer: ReturnType<typeof setTimeout> | null = null;
  private refreshing: Promise<void> | null = null;

  /** Read the sign-in, then the machines and sessions when signed in. */
  refresh(): Promise<void> {
    this.refreshing ??= (async () => {
      this.loading.set(true);
      try {
        void this.readOsUser();
        const status = await this.backend.cloudStatus().catch(() => ({ signedIn: false }) as CloudStatus);
        const was = this.status();
        this.status.set(status);
        this.syncLink();
        if (!status.signedIn) {
          this.account.set(null);
          this.machines.set([]);
          this.sessions.set([]);
          this.error.set(null);
          return;
        }
        // The account once per sign-in, not on every refresh.
        if (!this.account() || was?.accountId !== status.accountId || was?.cloudUrl !== status.cloudUrl) void this.readAccount();
        const [m, s] = await Promise.all([this.backend.cloudMachines(), this.backend.cloudSessions()]);
        this.machines.set(m.machines ?? []);
        this.sessions.set(s.sessions ?? []);
        this.error.set(null);
        if (this.pollOnly && this.linkWanted) this.link.set({ state: "connected" });
      } catch (e) {
        const err = cloudError(e);
        this.error.set(err);
        if (this.pollOnly && this.linkWanted) this.link.set(this.polledLink(err));
      } finally {
        this.loading.set(false);
        this.refreshing = null;
      }
    })();
    return this.refreshing;
  }

  private async readAccount(): Promise<void> {
    try {
      const me = await this.backend.cloudMe?.();
      this.account.set(me?.account ?? null);
    } catch {
      /* an older cloud or a refused token: the OS user names the person meanwhile */
    }
  }

  /** Read the OS user once (the chat's `you` when no Cloud account is signed in). */
  async readOsUser(): Promise<void> {
    if (this.osUserRead) return;
    this.osUserRead = true;
    this.osUser.set((await this.backend.osUserName?.().catch(() => null)) ?? null);
  }

  /** Start the device-code sign-in: show the code, open the web app, poll until it is settled. */
  async startSignIn(relay: string, cloud?: string | null): Promise<void> {
    this.cancelSignIn();
    const r = relay.trim();
    this.relayDraft.set(r);
    try {
      globalThis.localStorage?.setItem(RELAY_KEY, r);
    } catch {
      /* private window: asked again next time */
    }
    this.signIn.set({ phase: "starting", relay: r });
    try {
      const start = await this.backend.cloudLoginStart(r, cloud ?? null);
      this.signIn.set({ phase: "waiting", relay: r, start });
      void openInBrowser(start.verificationUriComplete || start.verificationUri);
      this.schedulePoll(r, start, start.interval);
    } catch (e) {
      this.signIn.set({ phase: "error", relay: r, message: cloudError(e).message });
    }
  }

  cancelSignIn(): void {
    if (this.pollTimer) clearTimeout(this.pollTimer);
    this.pollTimer = null;
    if (this.signIn().phase !== "error") this.signIn.set({ phase: "idle" });
  }

  async signOut(): Promise<void> {
    this.cancelSignIn();
    await this.backend.cloudLogout();
    await this.refresh();
  }

  /** The machine a session runs on, by id. */
  machineName(id: string): string {
    return this.machineById().get(id)?.name ?? id;
  }

  private schedulePoll(relay: string, start: LoginStart, seconds: number): void {
    this.pollTimer = setTimeout(() => void this.poll(relay, start, seconds), Math.max(0, seconds) * 1000);
  }

  private async poll(relay: string, start: LoginStart, seconds: number): Promise<void> {
    const cur = this.signIn();
    if (cur.phase !== "waiting" || cur.start.deviceCode !== start.deviceCode) return;
    try {
      const p = await this.backend.cloudLoginPoll(relay, start.cloudUrl, start.deviceCode);
      switch (p.state) {
        case "signed_in":
          this.pollTimer = null;
          this.signIn.set({ phase: "idle" });
          // A new token: the connection starts over (a refused one stopped it).
          this.retryLink();
          await this.refresh();
          return;
        case "denied":
        case "expired":
          this.pollTimer = null;
          this.signIn.set({ phase: "error", relay, message: p.message ?? (p.state === "denied" ? "The sign-in was denied in the web app; start again." : "The code expired; start again for a new one.") });
          return;
        case "slow_down":
          return this.schedulePoll(relay, start, seconds + 5);
        default:
          return this.schedulePoll(relay, start, seconds);
      }
    } catch {
      // a network hiccup: keep polling until the code expires
      this.schedulePoll(relay, start, seconds);
    }
  }
}

/** Open the web app's approval page in the person's browser (Tauri opener; a plain window in a browser build). */
async function openInBrowser(url: string): Promise<void> {
  try {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } catch {
    /* no Tauri (a browser build, the e2e): the code and the link are on screen */
  }
}
