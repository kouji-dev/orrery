import { DestroyRef, Injectable, computed, inject, signal } from "@angular/core";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import type { Billing, ConfigLayer, Instance, InstanceSize, Machine, Me, SessionSummary, Sizes, SshKey, Token } from "../api/types";
import { byRepo, instancesLabel, machineView, newestNode, onlineLabel, sessionView } from "../lib/views";

/** How a resource stands: never loaded, loading, loaded, or failed with the server's words. */
export type Load = "idle" | "loading" | "ready" | "failed";

/** How often the machine list and session summaries refresh (presence moves every heartbeat). */
export const POLL_MS = 10_000;

/**
 * Everything the shell and the pages draw from, as signals. One fetch per
 * resource, shared; the pages call `refresh*` after they write.
 */
@Injectable({ providedIn: "root" })
export class CloudStore {
  private readonly api = inject(CloudApi);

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

  readonly load = signal<Load>("idle");
  readonly error = signal<string | null>(null);
  /** False while the API is unreachable (the status bar's relay item). */
  readonly reachable = signal(true);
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

  /** Who is signed in; `null` when nobody is (401). Other failures throw. */
  async loadMe(): Promise<Me | null> {
    try {
      const me = await this.api.me();
      this.me.set(me);
      return me;
    } catch (e) {
      if (e instanceof ApiError && e.unauthorized) {
        this.me.set(null);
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
      this.load.set("ready");
      this.error.set(null);
      this.reachable.set(true);
      void this.loadMachineConfigs(machines);
    } catch (e) {
      this.error.set(errorText(e));
      this.reachable.set(!(e instanceof ApiError && e.status === 0));
      if (this.load() !== "ready") this.load.set("failed");
    }
  }

  private async poll(): Promise<void> {
    try {
      const [machines, sessions] = await Promise.all([this.api.machines(), this.api.sessions()]);
      this.machinesRaw.set(machines);
      this.sessionsRaw.set(sessions);
      this.now.set(Date.now() / 1000);
      this.reachable.set(true);
    } catch (e) {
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

  private async loadMachineConfigs(machines: readonly Machine[]): Promise<void> {
    const results = await Promise.allSettled(machines.map((m) => this.api.machineConfig(m.id)));
    const next: Record<string, ConfigLayer> = {};
    results.forEach((r, i) => {
      if (r.status === "fulfilled") next[machines[i]!.id] = r.value;
    });
    this.machineConfigs.set(next);
  }
}
