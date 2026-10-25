import { DestroyRef, Injectable, Injector, computed, inject, signal } from "@angular/core";

import { CloudService } from "../cloud/cloud.service";
import { HARNESS_BACKEND, type NodeSessionRow } from "../harness-chat/harness-backend";
import { HarnessMissingService, isHarnessMissing } from "../harness-chat/harness-missing";
import type { ChatTabTarget, Project } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { sameJson } from "../utils";
import type { FleetWatchers } from "./fleet-watchers";
import type { session } from "@orrery/cells";
import type { CloudEvent } from "@orrery/client/cloud-events";

type SetupView = session.SetupView;

/** A consent prompt waiting on a harness session. */
export interface HarnessPrompt {
  id: string;
  reason: string;
  /** When this client first saw it (ms). */
  at: number;
}

/** What the watchers learn from a session's frames. */
export interface WatchState {
  running: boolean;
  finished: boolean;
  prompts: HarnessPrompt[];
  lastTool?: string;
  error?: string;
  /** The live changes (`orrery.session.changes`, platform plan 07): absent until the session streams them. */
  changes?: { files: number; add: number; del: number };
  /** A container session's setup (decision 0046 §3), as its `orrery.session.setup` events fold. */
  setup?: SetupView;
}

/** One harness session, as the deck and Needs you see it. */
export interface FleetSession extends WatchState {
  /** `local:<id>` or `relay:<machine>/<id>`. */
  key: string;
  target: ChatTabTarget;
  name: string;
  group: string;
  groupKey: string;
  /** `local`, or the machine's name. */
  machine: string;
  startedMs?: number;
  /** The control plane's summary (relayed sessions). */
  cloudState?: string;
  /** Its machine is offline: the session is read from Cloud (platform decision 0013 §7). */
  offline?: boolean;
  needsYou?: boolean;
  repo?: string;
  /** What it has cost so far (USD): its `sessions.list` row, or Orrery Cloud's (the heartbeat). Absent when unpriced. */
  costUsd?: number;
  /** How full its context window is, 0–100, from the same row. Absent when the host knows no limit. */
  ctxPct?: number;
}

const LOCAL_EVERY_MS = 4_000;
const CLOUD_EVERY_MS = 15_000;
/**
 * While Cloud's event stream is down, at most this many relayed sessions are watched at once (each
 * is one relay socket). With the stream up, the events say which sessions are busy, and every busy
 * one is watched (decision 0024; plan 14 step 5).
 */
const RELAY_WATCH_CAP = 8;
/** What a relayed session is doing when it is worth a watcher: its prompts and its live state. */
const BUSY = new Set(["running", "waiting"]);

const EMPTY: WatchState = { running: false, finished: false, prompts: [] };

/** A row's cost and context, kept only when the row says them (absent, not `null`: one shape for equal data). */
function usageOf(r: { cost_usd?: number | null; ctx_pct?: number | null }): Pick<FleetSession, "costUsd" | "ctxPct"> {
  return {
    ...(typeof r.cost_usd === "number" ? { costUsd: r.cost_usd } : {}),
    ...(typeof r.ctx_pct === "number" ? { ctxPct: r.ctx_pct } : {}),
  };
}

function baseName(p: string): string {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}

/** The project a session works in: its repository path or name. */
export function projectFor(projects: readonly Project[], repo: string | null | undefined): Project | undefined {
  if (!repo) return undefined;
  const norm = (s: string) => s.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  const r = norm(repo);
  return projects.find((p) => norm(p.path) === r) ?? projects.find((p) => p.name.toLowerCase() === baseName(r) || (p.repo && norm(p.repo) === r));
}

/**
 * Every harness session the ADE can reach (platform plan 05): this machine's
 * node — only when one already runs; the deck never starts one — and, when
 * signed in to Orrery Cloud, the sessions on the account's other machines.
 *
 * Discovery is here (`sessions.list` over IPC, the cloud's `/sessions`); the
 * frames are watched by `FleetWatchers`, loaded on first use so
 * `@orrery/client` stays out of the initial bundle. A watcher is one more
 * client on the session: it sees prompts raised and settled anywhere, which is
 * how Needs you learns that another screen answered first.
 */
/** The node's own session, not yet run: no turn has priced or moved it. */
export function unusedDefault(r: NodeSessionRow): boolean {
  return !!r.default && r.cost_usd == null && (!r.state || r.state === "idle");
}

@Injectable({ providedIn: "root" })
export class HarnessFleetService {
  private readonly backend = inject(HARNESS_BACKEND);
  private readonly cloud = inject(CloudService);
  private readonly projects = inject(ProjectsStore);
  private readonly injector = inject(Injector);

  /** The node's `sessions.list`, polled: an unchanged answer keeps the array (no card, rail or column re-renders). */
  private readonly localRows = signal<NodeSessionRow[]>([], { equal: sameJson });
  private readonly watch = signal<Record<string, WatchState>>({});
  private watchers: FleetWatchers | null = null;
  private loading: Promise<FleetWatchers> | null = null;
  private started = false;
  private timers: ReturnType<typeof setInterval>[] = [];

  /** Cloud machine ids learned from a `sessions.new` on this node (the reply's `machine`, the id once joined). */
  private readonly notedMachines = signal<string[]>([]);

  /**
   * The Cloud machine(s) that are this machine: the machine id a session of this node was
   * reported under, found by the same session id on both sides (a joined node's sessions,
   * its own default one included, are in `/sessions` too), plus any `sessions.new` reply's id.
   */
  readonly thisMachineIds = computed<ReadonlySet<string>>(() => {
    const ids = new Set<string>(this.notedMachines());
    const local = new Set(this.localRows().map((r) => r.id));
    if (this.cloud.signedIn()) for (const s of this.cloud.sessions()) if (local.has(s.id)) ids.add(s.machine_id);
    return ids;
  });

  /** Remember the machine id a local `sessions.new` answered with (ignored unless it is a Cloud machine). */
  noteThisMachine(id: string | null | undefined): void {
    if (!id || this.notedMachines().includes(id)) return;
    this.notedMachines.update((a) => [...a, id]);
  }

  /**
   * Every harness session, with what its watcher saw. Held while equal: the polls and the watchers
   * rebuild it with nothing moved, and a new array would re-render every deck card and the changes column.
   */
  readonly sessions = computed<FleetSession[]>(
    () => {
      const projects = this.projects.all();
      const watch = this.watch();
      const out: FleetSession[] = [];
      for (const r of this.localRows()) {
        // The node's own session (where a bare `attach` lands) is nobody's until it has run (decision 0011 §3).
        if (unusedDefault(r)) continue;
        const key = `local:${r.id}`;
        // What it is about: the repository it was started on, not its worktree's folder.
        const about = r.repo?.repo ?? r.label;
        const proj = projectFor(projects, about);
        out.push({
          ...EMPTY,
          ...watch[key],
          key,
          target: { via: "local", address: r.id, ...(proj ? { repo: proj.path } : about ? { repo: about } : {}) },
          name: r.id,
          group: proj?.name ?? (about ? baseName(about) : "this machine"),
          groupKey: proj ? `project:${proj.id}` : about ? `repo:${baseName(about).toLowerCase()}` : "machine:local",
          machine: "local",
          startedMs: r.started_ms,
          repo: about,
          ...usageOf(r),
        });
      }
      if (this.cloud.signedIn()) {
        // This machine's own sessions are listed once, as local (IPC, no relay).
        const mine = this.thisMachineIds();
        for (const s of this.cloud.sessions()) {
          if (mine.has(s.machine_id)) continue;
          const machine = this.cloud.machineName(s.machine_id);
          const address = `${s.machine_id}/${s.id}`;
          const key = `relay:${address}`;
          const proj = projectFor(projects, s.repo);
          out.push({
            ...EMPTY,
            ...watch[key],
            key,
            target: { via: "relay", address, machineName: machine, ...(s.repo ? { repo: s.repo } : {}) },
            name: s.title || s.id,
            group: proj?.name ?? (s.repo ? baseName(s.repo) : machine),
            groupKey: proj ? `project:${proj.id}` : s.repo ? `repo:${baseName(s.repo).toLowerCase()}` : `machine:${s.machine_id}`,
            machine,
            cloudState: s.state,
            ...(this.cloud.machineById().get(s.machine_id)?.presence === "offline" ? { offline: true } : {}),
            needsYou: !!s.needs_you && !(key in watch),
            ...(s.repo ? { repo: s.repo } : {}),
            ...usageOf(s),
          });
        }
      }
      return out;
    },
    { equal: sameJson },
  );

  /** Every prompt waiting on a harness session. */
  readonly prompts = computed(() => this.sessions().flatMap((s) => s.prompts.map((p) => ({ session: s, prompt: p }))));

  /** Start discovering (idempotent; the shell calls it once). */
  start(): void {
    if (this.started) return;
    this.started = true;
    void this.syncLocal();
    this.cloud.startLink();
    void this.syncCloud();
    // Polling is the fallback (decision 0024 §3): Cloud's while its event stream is down, the
    // local node's while no event covers it (this computer not joined, or the stream down).
    this.timers.push(setInterval(() => !this.eventsCoverLocal() && void this.syncLocal(), LOCAL_EVERY_MS));
    this.timers.push(setInterval(() => !this.cloud.eventsUp() && void this.syncCloud(), CLOUD_EVERY_MS));
    this.offEvents = this.cloud.onEvent((e) => void this.heard(e));
    this.injector.get(DestroyRef).onDestroy(() => this.stop());
  }

  stop(): void {
    for (const t of this.timers) clearInterval(t);
    this.timers = [];
    this.offEvents?.();
    this.offEvents = null;
    this.started = false;
    this.watchers?.closeAll();
  }

  private waking: Promise<void> | null = null;
  private offEvents: (() => void) | null = null;

  /** Cloud's events cover this machine's sessions: it is joined and the stream is up. */
  private eventsCoverLocal(): boolean {
    return this.cloud.eventsUp() && this.thisMachineIds().size > 0;
  }

  /** A Cloud event: re-read this node when it names one of its sessions, then the watchers. */
  private async heard(e: CloudEvent): Promise<void> {
    const local = e.kind === "reset" || ((e.kind === "session" || e.kind === "lease") && this.thisMachineIds().has(e.machine_id));
    await Promise.all([local ? this.syncLocal() : null, this.cloud.refreshSoon()]);
    await this.syncWatchers();
  }

  /**
   * Agent mode is the harness (decision 0011): opening it brings this machine's node up, so the
   * sessions it holds (hibernated ones included) are listed without a new session first. No
   * harness: the install offer hears it. Once per launch; a node already up costs one status call.
   */
  wake(): Promise<void> {
    this.waking ??= (async () => {
      try {
        await this.backend.ensureNode(null);
        this.injector.get(HarnessMissingService).found();
        await this.syncLocal();
      } catch (e) {
        const why = e instanceof Error ? e.message : String(e);
        if (isHarnessMissing(why)) this.injector.get(HarnessMissingService).harnessMissing(why);
        this.waking = null; // a later open tries again (installed meanwhile, say)
      }
    })();
    return this.waking;
  }

  /** Look again now (after a new session, say). */
  async refresh(): Promise<void> {
    await Promise.all([this.syncLocal(), this.syncCloud()]);
  }

  /** Answer a prompt from Needs you. The first answer from any screen wins; a late one is refused by the host. */
  async answer(key: string, prompt: string, answer: "allow-once" | "allow-always" | "deny"): Promise<void> {
    const w = await this.ensureWatchers();
    await w.answer(key, prompt, answer);
  }

  /** A watcher's news about one session. */
  patch(key: string, patch: Partial<WatchState>): void {
    const m = this.watch();
    const next = { ...EMPTY, ...m[key], ...patch };
    if (m[key] && sameJson(m[key], next)) return; // a frame that changed nothing the rail shows
    this.watch.set({ ...m, [key]: next });
  }

  /** A watcher stopped: forget what it saw (the next sync opens it again). */
  forget(key: string): void {
    this.watch.update((m) => {
      if (!(key in m)) return m;
      const { [key]: _gone, ...rest } = m;
      return rest;
    });
  }

  private async syncLocal(): Promise<void> {
    try {
      const node = await this.backend.nodeStatus();
      if (!node) {
        this.localRows.set([]);
      } else {
        const answer = (await this.backend.control(node.http, node.token, { t: "sessions.list" })) as { sessions?: NodeSessionRow[] } | null;
        this.localRows.set(answer?.sessions ?? []);
      }
    } catch {
      this.localRows.set([]);
    }
    await this.syncWatchers();
  }

  private async syncCloud(): Promise<void> {
    await this.cloud.refresh();
    await this.syncWatchers();
  }

  private async syncWatchers(): Promise<void> {
    const offline = new Set(this.cloud.machines().filter((m) => m.presence === "offline").map((m) => m.id));
    const events = this.cloud.eventsUp();
    const summary = new Map(this.cloud.sessions().map((s) => [`relay:${s.machine_id}/${s.id}`, s]));
    let relayed = 0;
    const wanted = this.sessions().filter((s) => {
      if (s.target.via === "local") return true;
      const machine = s.target.address.split("/")[0]!;
      if (offline.has(machine)) return false;
      if (events) {
        // The stream says when an idle one wakes: watch the busy ones, every one of them.
        const c = summary.get(s.key);
        return !!c && (!!c.needs_you || BUSY.has(c.state) || s.prompts.length > 0 || s.running);
      }
      if (relayed >= RELAY_WATCH_CAP) return false;
      relayed += 1;
      return true;
    });
    if (!wanted.length && !this.watchers) return;
    const w = await this.ensureWatchers();
    w.sync(wanted.map((s) => ({ key: s.key, target: s.target })));
  }

  private ensureWatchers(): Promise<FleetWatchers> {
    if (this.watchers) return Promise.resolve(this.watchers);
    this.loading ??= import("./fleet-watchers").then((m) => {
      this.watchers = new m.FleetWatchers(this.injector, this);
      return this.watchers;
    });
    return this.loading;
  }
}
