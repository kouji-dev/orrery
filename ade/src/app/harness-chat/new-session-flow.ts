import { Injectable, computed, inject, signal } from "@angular/core";

import { CloudService } from "../cloud/cloud.service";
import { DeckService } from "../deck/deck.service";
import { HarnessFleetService } from "../deck/harness-fleet.service";
import type { ChatTabTarget } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { HARNESS_BACKEND, type ProviderKind, type ProviderSaved, type ProvidersState } from "./harness-backend";
import { HarnessChatService, message } from "./harness-chat.service";
import { HarnessMissingService, isHarnessMissing } from "./harness-missing";

/** The dialog's steps, in order. The provider step only for this machine, until it has `providers.default`. */
export type NewSessionStep = "machine" | "repo" | "provider" | "prompt";

/** `local`, or a Cloud machine's id. */
export const LOCAL = "local";

export interface MachineOption {
  id: string;
  name: string;
  sub: string;
  icon: "cpu" | "server";
  /** Why it cannot be picked, or null. */
  off: string | null;
}

export interface RepoOption {
  /** A path on this machine, a repository the machine reported, or "" (the node's own workspace). */
  value: string;
  label: string;
  sub: string;
}

/** The levels `providers.<name>.reasoning` takes (harness decision 0049); "" leaves it to the provider. */
export const REASONING_LEVELS = ["off", "low", "medium", "high"] as const;

/** Provider kinds with no reasoning parameter: the key would be accepted and ignored (decision 0049 §4). */
const NO_REASONING = new Set(["openai-compat", "vllm", "fixture"]);
/** Provider kinds that take an endpoint (`baseUrl`): required, or optional (a local default). */
const ENDPOINT: Record<string, "required" | "optional"> = { "openai-compat": "required", vllm: "required", ollama: "optional" };
const ENDPOINT_HINT: Record<string, string> = { ollama: "http://localhost:11434", vllm: "http://localhost:8000/v1" };
/** What each kind's model field suggests. Free text: the harness takes any id the provider serves. */
const MODEL_HINT: Record<string, string> = {
  anthropic: "claude-sonnet-4-5",
  openai: "gpt-5",
  gemini: "gemini-2.5-pro",
  ollama: "qwen3:8b",
};

function baseName(p: string): string {
  return p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? p;
}

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Agent mode's New session (platform plan 09 B): machine → repository →
 * provider → first prompt, then `sessions.new {repo, prompt}` on that machine,
 * and the session opens in Agent mode's chat (never IDE mode).
 *
 * The provider step is this machine's only, and only until it has
 * `providers.default`: it writes the user layer's keys through the harness CLI
 * (`orrery providers add <kind> --use …`, harness decision 0003), so the file
 * alone reproduces it. Another machine's providers come from Orrery Cloud →
 * Agent defaults (platform decision 0007): the dialog says so and links there.
 *
 * Provided by the dialog (one per open); the specs drive it directly.
 */
@Injectable()
export class NewSessionFlow {
  private readonly backend = inject(HARNESS_BACKEND);
  readonly cloud = inject(CloudService);
  private readonly projects = inject(ProjectsStore);
  private readonly harness = inject(HarnessChatService);
  private readonly missingHook = inject(HarnessMissingService);
  private readonly fleet = inject(HarnessFleetService);
  private readonly deck = inject(DeckService);
  private readonly ui = inject(UiStore);

  readonly step = signal<NewSessionStep>("machine");
  readonly machine = signal<string>(LOCAL);
  readonly machinesLoading = signal(true);

  /** This machine's providers (null while reading, or when the read failed). */
  readonly providers = signal<ProvidersState | null>(null);
  readonly providersLoading = signal(true);
  readonly providersError = signal<string | null>(null);
  /** Why this machine has no harness (the install offer listens to the same thing). */
  readonly missing = this.missingHook.missing;

  readonly repo = signal("");
  /** Folders picked with Browse…, offered beside the projects. */
  private readonly browsed = signal<string[]>([]);
  /** Another machine: a git URL typed (wins over the list). */
  readonly gitUrl = signal("");

  readonly kind = signal("");
  readonly apiKey = signal("");
  readonly baseUrl = signal("");
  readonly model = signal("");
  readonly reasoning = signal("");
  readonly saving = signal(false);
  readonly saved = signal<ProviderSaved | null>(null);
  readonly providerError = signal<string | null>(null);
  /** The last save was checked against the provider and failed: offer to save unchecked. */
  readonly canSaveUnchecked = signal(false);

  readonly prompt = signal("");
  readonly starting = signal(false);
  readonly startError = signal<string | null>(null);

  // ---------- machines ----------

  readonly machines = computed<MachineOption[]>(() => {
    const node = this.harness.node();
    const out: MachineOption[] = [
      {
        id: LOCAL,
        name: "This machine",
        sub: this.missing() ? "the Orrery Harness is not installed here" : node ? `local node · v${node.version}` : "local node",
        icon: "cpu",
        off: this.missing() ? "The Orrery Harness is not installed on this machine" : null,
      },
    ];
    if (!this.cloud.signedIn()) return out;
    // The Cloud entry for this very machine is "This machine": listed once.
    const mine = this.fleet.thisMachineIds?.() ?? new Set<string>();
    for (const m of this.cloud.machines()) {
      if (mine.has(m.id)) continue;
      const offline = m.presence === "offline";
      out.push({
        id: m.id,
        name: m.name,
        sub: offline ? "offline · start it there with orrery node up" : `through the relay · ${m.os || m.kind || "machine"}`,
        icon: "server",
        off: offline ? `${m.name} is offline: start its node there with \`orrery node up\`` : null,
      });
    }
    return out;
  });
  /** What the machine step says under the list: signed out, no machines, the cloud's error. */
  readonly machinesNote = computed<string | null>(() => {
    if (this.machinesLoading()) return null;
    const e = this.cloud.error();
    if (e) return e.message;
    if (!this.cloud.signedIn()) return "Sign in to Orrery Cloud (Settings → Cloud) to start sessions on your other machines.";
    if (!this.cloud.machines().length) return "No other machine on your account yet: add one in Orrery Cloud → Add a machine.";
    return null;
  });
  readonly machineName = computed(() => (this.machine() === LOCAL ? "this machine" : this.cloud.machineName(this.machine())));
  readonly isLocal = computed(() => this.machine() === LOCAL);

  // ---------- repository ----------

  readonly repoOptions = computed<RepoOption[]>(() => {
    const where = this.machine();
    if (where === LOCAL) {
      const projects = this.projects.all().map((p) => ({ value: p.path, label: p.name, sub: p.path }));
      const seen = new Set(projects.map((p) => p.value));
      const picked = this.browsed()
        .filter((b) => !seen.has(b))
        .map((b) => ({ value: b, label: baseName(b), sub: b }));
      return [...projects, ...picked, { value: "", label: "The node's workspace", sub: "no repository: the folder the node runs in" }];
    }
    // A path on THIS machine means nothing there: only what that machine reported.
    const repos = new Set<string>(this.cloud.machineById().get(where)?.repos ?? []);
    for (const s of this.cloud.sessions()) if (s.machine_id === where && s.repo) repos.add(s.repo);
    const name = this.cloud.machineName(where);
    return [...[...repos].sort().map((r) => ({ value: r, label: baseName(r), sub: r })), { value: "", label: `${name}'s workspace`, sub: "no repository: the folder its node runs in" }];
  });
  /** The repository `sessions.new` names: a typed git URL first, else the pick. */
  readonly repoAsk = computed(() => (!this.isLocal() && this.gitUrl().trim()) || this.repo());

  // ---------- provider ----------

  /** Whether this run shows the provider step: this machine, without `providers.default`. */
  readonly needsProvider = computed(() => this.isLocal() && !this.missing() && (this.providersLoading() || !this.providers()?.default || !!this.saved()));
  readonly steps = computed<NewSessionStep[]>(() => (this.needsProvider() ? ["machine", "repo", "provider", "prompt"] : ["machine", "repo", "prompt"]));
  readonly kinds = computed<ProviderKind[]>(() => this.providers()?.kinds ?? []);
  readonly picked = computed(() => this.kinds().find((k) => k.id === this.kind()) ?? null);
  /** A key field: unless the harness says the provider needs none (`orrery providers`: "none needed");
   *  an OpenAI-compatible endpoint keeps an optional one, since some are keyed. */
  readonly needsKey = computed(() => {
    const k = this.picked();
    return !!k && (!/^n(one|ot) needed$/.test(k.key) || k.kind === "openai-compat");
  });
  /** The endpoint field's example, for the provider picked. */
  readonly endpointPlaceholder = computed(() => ENDPOINT_HINT[this.picked()?.kind ?? ""] ?? "http://localhost:8080/v1");
  readonly endpoint = computed(() => ENDPOINT[this.picked()?.kind ?? ""] ?? null);
  readonly hasReasoning = computed(() => !NO_REASONING.has(this.picked()?.kind ?? ""));
  readonly keyPlaceholder = computed(() => {
    const v = this.picked()?.reads[0];
    return v ? `$${v}, or the key itself` : "$MY_API_KEY, or the key itself";
  });
  readonly modelPlaceholder = computed(() => MODEL_HINT[this.picked()?.kind ?? ""] ?? "model id");
  readonly canSave = computed(() => !!this.picked() && !this.saving() && (this.endpoint() !== "required" || !!this.baseUrl().trim()));
  /** The provider in use on this machine, once known (shown on the prompt step). */
  readonly providerLine = computed(() => {
    if (!this.isLocal()) return null;
    const s = this.saved();
    if (s) return `${s.default}${s.model ? ` · ${s.model}` : ""}`;
    return this.providers()?.default ?? null;
  });

  /** Orrery Cloud → Agent defaults for the machine picked (platform decision 0007). */
  readonly agentDefaultsUrl = computed(() => {
    const base = this.cloud.status()?.cloudUrl?.replace(/\/+$/, "");
    if (!base || this.isLocal()) return null;
    return `${base}/extensions?machine=${encodeURIComponent(this.machine())}&tab=agents`;
  });
  /** Orrery Cloud's Providers tab for the picked machine (platform decision 0012 §7). */
  readonly providersUrl = computed(() => this.agentDefaultsUrl()?.replace(/tab=agents$/, "tab=providers") ?? null);
  /** Where the note's button goes: Providers when the machine has none, else Agent defaults. */
  readonly cloudLink = computed(() => {
    if (this.remoteProvider() === false) {
      const url = this.providersUrl();
      return url ? { url, label: "Set one in Cloud" } : null;
    }
    const url = this.agentDefaultsUrl();
    return url ? { url, label: "Open Agent defaults" } : null;
  });
  /** Whether Orrery Cloud gives the picked machine a default provider: null while unknown. */
  readonly remoteProvider = signal<boolean | null>(null);
  readonly remoteProviderNote = computed(() => {
    if (this.isLocal()) return null;
    const has = this.remoteProvider();
    if (has) return null;
    return has === false
      ? `No provider yet on ${this.machineName()} — type /providers in the session or set one in Cloud.`
      : `${this.machineName()} uses the providers set in Orrery Cloud → Agent defaults (or its own config.toml).`;
  });

  /** Ask Orrery Cloud whether the picked machine has a default provider; a later pick wins. */
  private async checkRemoteProvider(id: string): Promise<void> {
    this.remoteProvider.set(null);
    const ask = this.backend.cloudMachineHasProvider?.bind(this.backend);
    if (!ask || id === LOCAL) return;
    const has = await ask(id).catch(() => null);
    if (this.machine() === id) this.remoteProvider.set(has);
  }

  // ---------- open ----------

  /** Read what the dialog draws: the machines (Cloud) and this machine's providers. */
  async load(): Promise<void> {
    void this.harness.localIfRunning().catch(() => null);
    const cloud = this.cloud.refresh().finally(() => this.machinesLoading.set(false));
    await Promise.all([cloud, this.loadProviders()]);
    if (this.missing() && this.machine() === LOCAL) {
      const first = this.machines().find((m) => !m.off);
      if (first) {
        this.machine.set(first.id);
        void this.checkRemoteProvider(first.id);
      }
    }
    this.pickDefaultRepo();
  }

  private async loadProviders(): Promise<void> {
    this.providersLoading.set(true);
    this.providersError.set(null);
    try {
      const p = await this.backend.providers();
      this.providers.set(p);
      this.missingHook.found();
      if (!this.kind()) this.kind.set(p.kinds.find((k) => k.setUp)?.id ?? p.kinds[0]?.id ?? "");
    } catch (e) {
      const why = message(e);
      if (isHarnessMissing(why)) this.missingHook.harnessMissing(why);
      else this.providersError.set(why);
    } finally {
      this.providersLoading.set(false);
      // read while the provider step showed: one is set after all, so on to the prompt
      if (this.step() === "provider" && !this.needsProvider()) this.step.set("prompt");
    }
  }

  // ---------- steps ----------

  pickMachine(id: string): void {
    const m = this.machines().find((x) => x.id === id);
    if (!m || m.off) return;
    if (id !== this.machine()) {
      this.machine.set(id);
      this.gitUrl.set("");
      this.startError.set(null);
      this.pickDefaultRepo();
      void this.checkRemoteProvider(id);
    }
  }

  /** Whether the person picked a repository on this machine (else the first offered is). */
  private repoPicked = false;

  pickRepo(value: string): void {
    this.repoPicked = true;
    this.repo.set(value);
  }

  private pickDefaultRepo(): void {
    const offered = this.repoOptions().map((o) => o.value);
    if (!this.repoPicked || !offered.includes(this.repo())) {
      this.repoPicked = false;
      this.repo.set(offered[0] ?? "");
    }
  }

  async browse(): Promise<void> {
    const dir = await this.projects.pickDirectory(this.repo() || undefined);
    if (!dir) return;
    this.browsed.update((b) => (b.includes(dir) ? b : [...b, dir]));
    this.pickRepo(dir);
  }

  /** Whether Next / Enter may leave the current step. */
  readonly canAdvance = computed(() => {
    switch (this.step()) {
      case "machine":
        return !this.machines().find((m) => m.id === this.machine())?.off;
      case "repo":
        return true;
      case "provider":
        return !!this.saved() || this.canSave();
      case "prompt":
        return !this.starting();
    }
  });

  back(): void {
    const steps = this.steps();
    const i = steps.indexOf(this.step());
    if (i > 0) this.step.set(steps[i - 1]!);
  }

  /** Enter / Next: the next step; on the provider step, save first; on the last, start. */
  async advance(): Promise<void> {
    if (!this.canAdvance()) return;
    const step = this.step();
    if (step === "provider" && !this.saved()) {
      if (!(await this.saveProvider())) return;
    }
    if (step === "prompt") {
      await this.start();
      return;
    }
    const steps = this.steps();
    const next = steps[steps.indexOf(this.step()) + 1];
    if (next) this.step.set(next);
  }

  /** `orrery providers add <kind> --use …` on this machine; true once the user config holds it. */
  async saveProvider(verify = true): Promise<boolean> {
    const k = this.picked();
    if (!k || this.saving()) return false;
    this.saving.set(true);
    this.providerError.set(null);
    this.canSaveUnchecked.set(false);
    try {
      const saved = await this.backend.setProvider({
        kind: k.id,
        apiKey: this.needsKey() ? this.apiKey().trim() || null : null,
        baseUrl: this.endpoint() ? this.baseUrl().trim() || null : null,
        model: this.model().trim() || null,
        reasoning: this.hasReasoning() ? this.reasoning() || null : null,
        verify,
      });
      this.saved.set(saved);
      this.providers.update((p) => (p ? { ...p, default: saved.default } : p));
      return true;
    } catch (e) {
      const why = message(e);
      if (isHarnessMissing(why)) this.missingHook.harnessMissing(why);
      this.providerError.set(why);
      this.canSaveUnchecked.set(verify && !isHarnessMissing(why));
      return false;
    } finally {
      this.saving.set(false);
    }
  }

  async openAgentDefaults(): Promise<void> {
    const url = this.cloudLink()?.url;
    if (!url) return;
    try {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(url);
    } catch {
      this.ui.flash(`Open ${url} in your browser`);
    }
  }

  // ---------- start ----------

  /** Set once the session started: the dialog closes on it. */
  readonly started = signal<ChatTabTarget | null>(null);

  async start(): Promise<void> {
    if (this.starting()) return;
    this.starting.set(true);
    this.startError.set(null);
    const text = this.prompt().trim();
    const repo = this.repoAsk() || null;
    const ask = { repo, prompt: text || null };
    try {
      let target: ChatTabTarget;
      let prompted: boolean;
      if (this.isLocal()) {
        const made = await this.harness.startLocalSession(ask);
        prompted = !!made.prompted;
        this.fleet.noteThisMachine?.(made.machine);
        const r = made.repo ?? repo;
        target = { via: "local", address: made.id, ...(r ? { repo: r } : {}), ...(made.branch ? { branch: made.branch } : {}) };
      } else {
        const where = this.machine();
        const made = await this.harness.startRelaySession(where, ask);
        prompted = !!made.prompted;
        const r = made.repo ?? repo;
        target = { via: "relay", address: `${where}/${made.id}`, machineName: this.machineName(), ...(r ? { repo: r } : {}), ...(made.branch ? { branch: made.branch } : {}) };
      }
      this.started.set(target);
      void this.show(target, text && !prompted ? text : null);
    } catch (e) {
      const why = message(e);
      if (isHarnessMissing(why)) {
        this.missingHook.harnessMissing(why);
        this.startError.set("The Orrery Harness is not installed on this machine: install it, or set ORRERY_HARNESS_BIN to its path.");
      } else {
        this.startError.set(`${this.machineName() === "this machine" ? "This machine" : this.machineName()} did not start the session: ${why}`);
      }
    } finally {
      this.starting.set(false);
    }
  }

  /**
   * The new session in Agent mode: its card selected once the rail lists it,
   * and the first message sent when the node could not take it itself.
   */
  private async show(target: ChatTabTarget, firstMessage: string | null): Promise<void> {
    this.deck.setFace("deck");
    const id = `harness:${target.via}:${target.address}`;
    for (let i = 0; i < 20 && !this.deck.cards().some((c) => c.id === id); i += 1) {
      await this.fleet.refresh();
      if (this.deck.cards().some((c) => c.id === id)) break;
      await delay(250);
    }
    if (!this.deck.cards().some((c) => c.id === id)) {
      this.ui.flash(`Started ${target.address}: it shows on the rail once ${target.via === "local" ? "the node" : "Orrery Cloud"} lists it`);
      return;
    }
    if (firstMessage) this.deck.sendToSession(target.address, firstMessage);
    else this.deck.reveal(id);
  }
}
