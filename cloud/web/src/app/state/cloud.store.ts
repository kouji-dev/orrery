import { DestroyRef, Injectable, Injector, computed, inject, signal } from "@angular/core";
import { Router } from "@angular/router";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import type { Billing, ConfigLayer, Instance, InstanceSize, KeptSession, LocalChange, Machine, Me, SessionSummary, Sizes, SshKey, Token } from "../api/types";
import { byRepo, instancesLabel, machineView, newestNode, onlineLabel, sessionView } from "../lib/views";
import { RelayToken } from "./relay-token";

/** How a resource stands: never loaded, loading, loaded, or failed with the server's words. */
export type Load = "idle" | "loading" | "ready" | "failed";

/** How often the machine list and session summaries refresh (presence moves every heartbeat). */
export const POLL_MS = 10_000;

/** The last list this browser loaded, for the offline shell (decisions log 103). */
const SNAPSHOT_KEY = "orrery.cloud.snapshot.v1";
interface Snapshot {
  at: number;
  me: Me | null;
  machines: Machine[];
  sessions: SessionSummary[];
}

/**
 * Everything the shell and the pages draw from, as signals. One fetch per
 * resource, shared; the pages call `refresh*` after they write.
 */
@Injectable({ providedIn: "root" })
export class CloudStore {
  private readonly api = inject(CloudApi);
  private readonly injector = inject(Injector);

  readonly me = signal<Me | null>(null);
  readonly machinesRaw = signal<Machine[]>([]);
  readonly sessionsRaw = signal<SessionSummary[]>([]);
  readonly instances = signal<Instance[]>([]);
  readonly sizes = signal<Sizes | null>(null);
  readonly billing = signal<Billing | null>(null);
  readonly tokens = signal<Token[]>([]);
  readonly userConfig = signal<ConfigLayer | null>(null);
  readonly machineConfigs = signal<Record<string, ConfigLayer>>({});
  readonly sshKeys = signal<SshKey[]>([]);
  /** The sessions Cloud keeps in full, offline machines' too (platform decision 0013); none from an older server. */
  readonly kept = signal<KeptSession[]>([]);
  /** Each machine's local changes awaiting an answer (platform decision 0012); none for a server without the route. */
  readonly changes = signal<Record<string, LocalChange[]>>({});

  readonly load = signal<Load>("idle");
  readonly error = signal<string | null>(null);
  /** False while the API is unreachable (the status bar's relay item). */
  readonly reachable = signal(true);
  /** True while the lists come from the last load this browser kept (offline), not from the server. */
  readonly stale = signal(false);
  /** When the lists were last loaded from the server (epoch seconds), `null` before the first load. */
  readonly syncedAt = signal<number | null>(null);
  /** Seconds, refreshed with every poll so "40s ago" moves. */
  readonly now = signal(Date.now() / 1000);

  private timer: ReturnType<typeof setInterval> | null = null;

  readonly machines = computed(() =>
    this.machinesRaw().map((m) =>
      machineView(m, {
        machines: this.machinesRaw(),
        instances: this.instances(),
        sizes: this.sizes()?.sizes ?? [],
        user: this.userConfig(),
        machineConfigs: this.machineConfigs(),
        now: this.now(),
      }),
    ),
  );
  readonly sessions = computed(() => this.sessionsRaw().map((s) => sessionView(s, this.machinesRaw(), this.now())));
  readonly repos = computed(() => byRepo(this.sessions()));
  readonly needs = computed(() => this.sessions().filter((s) => s.needsYou));
  readonly onlineLabel = computed(() => onlineLabel(this.machines()));
  readonly instancesLabel = computed(() => instancesLabel(this.machines()));
  readonly version = computed(() => newestNode(this.machinesRaw()));
  readonly sizeList = computed<InstanceSize[]>(() => this.sizes()?.sizes ?? []);
  /** The person's display currency (`PATCH /me`); prices are billed in EUR. */
  readonly displayCurrency = computed(() => this.me()?.account.display_currency ?? "EUR");
  /** The relay nodes and clients reach (`/me` → `relay.url`). */
  readonly relayUrl = computed(() => this.me()?.relay?.url ?? null);
  /** The signed-in person by name (name, else GitHub login, else email); `null` signed out. The chat's `you`. */
  readonly youName = computed(() => {
    const a = this.me()?.account;
    return a?.name || a?.github_login || a?.email || null;
  });

  /** Who is signed in; `null` when nobody is (401). Other failures throw. */
  async loadMe(): Promise<Me | null> {
    try {
      const me = await this.api.me();
      this.me.set(me);
      return me;
    } catch (e) {
      if (e instanceof ApiError && e.unauthorized) {
        this.me.set(null);
        this.forget();
        return null;
      }
      throw e;
    }
  }

  /** Load everything the shell shows, then keep it fresh. */
  async start(destroy?: DestroyRef): Promise<void> {
    await this.refresh();
    if (this.timer === null) {
      this.timer = setInterval(() => void this.poll(), POLL_MS);
      destroy?.onDestroy(() => this.stop());
    }
  }

  stop(): void {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
  }

  async refresh(): Promise<void> {
    if (this.load() !== "ready") this.load.set("loading");
    try {
      const [machines, sessions, instances, sizes, user] = await Promise.all([
        this.api.machines(),
        this.api.sessions(),
        this.api.instances(),
        this.sizes() ? Promise.resolve(this.sizes()!) : this.api.sizes().catch(() => null),
        this.api.userConfig(),
      ]);
      this.machinesRaw.set(machines);
      this.sessionsRaw.set(sessions);
      this.instances.set(instances);
      if (sizes) this.sizes.set(sizes);
      this.userConfig.set(user);
      this.now.set(Date.now() / 1000);
      this.syncedAt.set(this.now());
      this.load.set("ready");
      this.error.set(null);
      this.reachable.set(true);
      if (this.stale()) {
        this.stale.set(false);
        // The account came from the snapshot: ask for it again.
        void this.loadMe().catch(() => undefined);
      }
      this.keep();
      void this.loadMachineConfigs(machines);
      void this.loadChanges(machines);
      void Promise.resolve()
        .then(() => this.api.keptSessions())
        .then(
          (k) => this.kept.set(k),
          () => undefined,
        );
    } catch (e) {
      if (this.signedOutBy(e)) return;
      this.error.set(errorText(e));
      const unreachable = e instanceof ApiError && e.status === 0;
      this.reachable.set(!unreachable);
      if (this.load() !== "ready" && !(unreachable && this.restore())) this.load.set("failed");
    }
  }

  /**
   * A 401 while signed in: the session expired (30 days, `token_expired`) or
   * was revoked. Stop polling, forget the account and the snapshot, and go to
   * sign in saying why, coming back here afterwards. True when that happened.
   */
  private signedOutBy(e: unknown): boolean {
    if (!(e instanceof ApiError && e.unauthorized)) return false;
    this.stop();
    this.me.set(null);
    this.forget();
    const router = this.injector.get(Router, null);
    if (router) {
      const here = router.url && router.url !== "/" && !router.url.startsWith("/sign-in") ? router.url : undefined;
      void router.navigate(["/sign-in"], { queryParams: { expired: e.code === "token_expired" ? "1" : "0", ...(here ? { next: here } : {}) } });
    }
    return true;
  }

  /** Drop the kept snapshot and the relay tickets (sign-out, account closed, or the server says nobody is signed in). */
  forget(): void {
    try {
      localStorage.removeItem(SNAPSHOT_KEY);
    } catch {
      /* no storage */
    }
    void this.injector.get(RelayToken, null)?.clear();
  }

  /** Keep what the offline shell shows: the account, machines and sessions. Never configs, keys or tokens. */
  private keep(): void {
    const snap: Snapshot = { at: this.syncedAt() ?? Date.now() / 1000, me: this.me(), machines: this.machinesRaw(), sessions: this.sessionsRaw() };
    try {
      localStorage.setItem(SNAPSHOT_KEY, JSON.stringify(snap));
    } catch {
      /* no storage, or full: the offline shell shows no list */
    }
  }

  /** The server is unreachable before anything loaded: show the kept snapshot, marked stale. */
  private restore(): boolean {
    let snap: Snapshot | null = null;
    try {
      const raw = localStorage.getItem(SNAPSHOT_KEY);
      snap = raw ? (JSON.parse(raw) as Snapshot) : null;
    } catch {
      snap = null;
    }
    if (!snap || !Array.isArray(snap.sessions) || !Array.isArray(snap.machines)) return false;
    if (!this.me() && snap.me) this.me.set(snap.me);
    this.machinesRaw.set(snap.machines);
    this.sessionsRaw.set(snap.sessions);
    this.syncedAt.set(snap.at);
    this.now.set(Date.now() / 1000);
    this.stale.set(true);
    this.load.set("ready");
    return true;
  }

  private async poll(): Promise<void> {
    // Reconnected after an offline start: load everything, not only the lists.
    if (this.stale()) return this.refresh();
    try {
      const [machines, sessions] = await Promise.all([this.api.machines(), this.api.sessions()]);
      this.machinesRaw.set(machines);
      this.sessionsRaw.set(sessions);
      this.now.set(Date.now() / 1000);
      this.syncedAt.set(this.now());
      this.reachable.set(true);
      this.keep();
      void this.loadChanges(machines);
    } catch (e) {
      if (this.signedOutBy(e)) return;
      this.reachable.set(!(e instanceof ApiError && e.status === 0));
    }
  }

  async refreshMachines(): Promise<void> {
    const [machines, instances] = await Promise.all([this.api.machines(), this.api.instances()]);
    this.machinesRaw.set(machines);
    this.instances.set(instances);
  }

  async refreshSessions(): Promise<void> {
    this.sessionsRaw.set(await this.api.sessions());
  }

  async refreshUserConfig(): Promise<ConfigLayer> {
    const layer = await this.api.userConfig();
    this.userConfig.set(layer);
    return layer;
  }

  async refreshMachineConfig(id: string): Promise<ConfigLayer> {
    const layer = await this.api.machineConfig(id);
    this.machineConfigs.update((m) => ({ ...m, [id]: layer }));
    return layer;
  }

  setUserConfig(layer: ConfigLayer): void {
    this.userConfig.set(layer);
  }

  setMachineConfig(id: string, layer: ConfigLayer): void {
    this.machineConfigs.update((m) => ({ ...m, [id]: layer }));
  }

  /** After the display currency moved: every price the server converts. */
  async refreshPrices(): Promise<void> {
    const [sizes, instances, billing] = await Promise.all([this.api.sizes(), this.api.instances(), this.api.billing().catch(() => null)]);
    this.sizes.set(sizes);
    this.instances.set(instances);
    if (billing) this.billing.set(billing);
  }

  async refreshSshKeys(): Promise<void> {
    this.sshKeys.set(await this.api.sshKeys());
  }

  async refreshBilling(): Promise<void> {
    this.billing.set(await this.api.billing());
  }

  async refreshTokens(): Promise<void> {
    this.tokens.set(await this.api.tokens());
  }

  /** One machine's local changes, again (after an answer, or a page that needs them now). */
  async refreshChanges(id: string): Promise<LocalChange[]> {
    const list = (await this.api.machineChanges(id)).changes;
    this.setChanges(id, list);
    return list;
  }

  setChanges(id: string, list: LocalChange[]): void {
    this.changes.update((m) => ({ ...m, [id]: list }));
  }

  /** Every online machine's local changes; an offline one keeps what it had (its node reports nothing new). */
  private async loadChanges(machines: readonly Machine[]): Promise<void> {
    const live = machines.filter((m) => m.presence !== "offline" || !(m.id in this.changes()));
    const results = await Promise.allSettled(live.map((m) => this.api.machineChanges(m.id)));
    const next: Record<string, LocalChange[]> = {};
    for (const m of machines) if (this.changes()[m.id]) next[m.id] = this.changes()[m.id]!;
    results.forEach((r, i) => {
      if (r.status === "fulfilled") next[live[i]!.id] = r.value.changes ?? [];
    });
    this.changes.set(next);
  }

  private async loadMachineConfigs(machines: readonly Machine[]): Promise<void> {
    const results = await Promise.allSettled(machines.map((m) => this.api.machineConfig(m.id)));
    const next: Record<string, ConfigLayer> = {};
    results.forEach((r, i) => {
      if (r.status === "fulfilled") next[machines[i]!.id] = r.value;
    });
    this.machineConfigs.set(next);
  }
}
