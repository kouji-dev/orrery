import type { KeptPage } from "@orrery/client";
import { Injectable, computed, inject, signal } from "@angular/core";

import {
  type CloudAccount,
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
      } catch (e) {
        this.error.set(cloudError(e));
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
