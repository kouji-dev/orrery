import { Injectable, computed, inject, signal } from "@angular/core";

import {
  type CloudError,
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
  /** Machines by id, for naming a session's machine. */
  readonly machineById = computed(() => new Map(this.machines().map((m) => [m.id, m])));

  private pollTimer: ReturnType<typeof setTimeout> | null = null;
  private refreshing: Promise<void> | null = null;

  /** Read the sign-in, then the machines and sessions when signed in. */
  refresh(): Promise<void> {
    this.refreshing ??= (async () => {
      this.loading.set(true);
      try {
        const status = await this.backend.cloudStatus().catch(() => ({ signedIn: false }) as CloudStatus);
        this.status.set(status);
        if (!status.signedIn) {
          this.machines.set([]);
          this.sessions.set([]);
          this.error.set(null);
          return;
        }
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
