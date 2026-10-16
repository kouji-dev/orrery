import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, signal } from "@angular/core";
import { Router, RouterLink } from "@angular/router";
import {
  KjButtonComponent,
  KjCheckboxComponent,
  KjOptionComponent,
  KjSelectComponent,
} from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrChoiceComponent, OrrChoicesComponent, OrrDotComponent, OrrIconComponent, OrrSegComponent, OrrSkeletonComponent, type SegOption } from "@orrery/ui";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import type { Instance, Machine, PairInfo } from "../api/types";
import { type InstallFrom, type JoinOs, JOIN_OS, detectJoinOs, installCommand, isLocalCloud, joinCommand, provisioningSteps, upCommand } from "../lib/catalog";
import { money, monthly, shownMonthly } from "../lib/format";
import { sizeSpec } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { LocalChangesComponent } from "../ui/local-changes.component";

/** How often provisioning and a fresh pairing are polled. */
export const PROVISION_POLL_MS = 2000;

/** Which of the five steps an instance state is on (design/CloudApp-12). */
export function stepIndex(state: Instance["state"]): number {
  switch (state) {
    case "creating":
      return 0;
    case "installing":
      return 1;
    case "joining":
      return 3;
    case "ready":
    case "off":
      return 4;
    default:
      return -1;
  }
}

/**
 * Connect a computer: `idle` (the commands, the code field), `checking` (the
 * code is being approved), `waiting` (paired, its node not dialled in yet),
 * `done` (online), `failed` (the code was refused).
 */
export type PairPhase = "idle" | "checking" | "waiting" | "done" | "failed";

/** A machine counts as online once its node has dialled the relay. */
export function isOnline(m: Pick<Machine, "presence"> | undefined): boolean {
  return !!m && m.presence !== "offline";
}

/** `cloud-orrery-<n>`, the first n not taken. */
export function nextInstanceName(taken: readonly string[]): string {
  const names = new Set(taken);
  let n = 1;
  while (names.has(`cloud-orrery-${n}`)) n += 1;
  return `cloud-orrery-${n}`;
}

/** `kq7m4txp` → `KQ7M-4TXP`, as the node prints it. */
export function normalizeCode(raw: string): string {
  const s = raw.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 8);
  return s.length > 4 ? `${s.slice(0, 4)}-${s.slice(4)}` : s;
}

/**
 * Add a machine (design/CloudApp-11, -12): connect a computer with a device
 * code (free), or create an instance (priced monthly, decision 0005) and
 * follow its five provisioning steps to Ready.
 */
@Component({
  selector: "cw-add-machine-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSkeletonComponent, OrrDotComponent, OrrIconComponent, OrrSegComponent,
    KjCheckboxComponent,
    LocalChangesComponent,
    OrrChoicesComponent,
    OrrChoiceComponent,
    KjInput,RouterLink, KjButtonComponent, KjSelectComponent, KjOptionComponent],
  host: { class: "page" },
  template: `
    <div class="page-head">
      <div class="head-text">
        <h1>Add a machine</h1>
        <p>A computer you own, or an instance we provision for you. Both run the same <code>orrery node</code>.</p>
      </div>
      <div class="head-actions">
        <kj-button kjVariant="ghost" routerLink="/machines"><orr-icon name="chevron-left" size="sm" />Machines</kj-button>
      </div>
    </div>

    <div class="cw-scroll add-grid">
      <section class="cw-card add-card" id="connect" aria-label="Connect a computer">
        <div class="add-head">
          <orr-icon name="link" size="md" color="var(--ui-ink)" />
          <h2>Connect a computer</h2>
          <span class="add-note">free</span>
        </div>
        <p class="muted lh">Your PC, a server, a friend's box. It dials out to the relay, so there is no port to open.</p>
        <div class="add-step">
          <div class="add-step-head">
            <span class="eyebrow small">1 · {{ from() === 'source' ? 'build orrery from your checkout' : 'install orrery on that machine' }}</span>
            @if (localCloud) {
              <orr-seg class="kj-push" size="xs" label="Install from" [options]="fromOptions" [value]="from()" (valueChange)="from.set($any($event))" />
            }
            <orr-seg [class.kj-push]="!localCloud" size="xs" label="Operating system" [options]="osOptions" [value]="os()" (valueChange)="pickOs($any($event))" />
          </div>
          <div class="cmd-well mono" data-testid="install-command">
            <span class="faint">{{ prompt() }}</span>
            <span class="grow cmd-text">{{ installCmd() }}</span>
            <kj-button kjVariant="ghost" [kjAriaLabel]="'Copy the ' + osLabel() + ' install command'" (click)="copy(installCmd(), 'install')">{{ copied() === 'install' ? 'Copied' : 'Copy' }}</kj-button>
          </div>
          @if (from() === 'source') {
            <span class="o-hint" data-testid="source-hint">This Cloud runs on this computer, so there is no release to download. Run it at the root of your Orrery checkout: it builds <code>orrery</code> and keeps its path in <code>$o</code> for the next steps, in the same {{ os() === 'windows' ? 'PowerShell' : 'shell' }}. An installed <code>orrery</code> is left alone.</span>
          } @else {
            <span class="o-hint">{{ osHint() }} Already installed? Skip it.</span>
          }
        </div>
        <div class="add-step">
          <span class="eyebrow small">2 · join this account</span>
          <div class="cmd-well mono" data-testid="join-command">
            <span class="faint">{{ prompt() }}</span>
            <span class="grow cmd-text">{{ joinCmd() }}</span>
            <kj-button kjVariant="ghost" kjAriaLabel="Copy the join command" (click)="copy(joinCmd(), 'join')">{{ copied() === 'join' ? 'Copied' : 'Copy' }}</kj-button>
          </div>
          <span class="o-hint">It prints a code and a link. Open the link, or type the code below.</span>
        </div>
        <div class="add-step">
          <span class="eyebrow small">3 · approve the code it prints</span>
          <div class="row-gap">
            <label class="sr-only" for="a-code">Device code</label>
            <input kjInput id="a-code" class="o-input o-input--lg code-field" autocomplete="off" spellcheck="false" placeholder="ABCD-EFGH" [value]="code()" (input)="onCode($any($event.target).value)" (keydown.enter)="approve()" />
            <kj-button kjVariant="default" [kjDisabled]="code().length !== 9 || pair() === 'checking' || pair() === 'waiting'" [kjLoading]="pair() === 'checking'" (click)="approve()">Approve</kj-button>
          </div>
        </div>
        <div class="add-step">
          <span class="eyebrow small">4 · {{ from() === 'source' ? 'start its node (rerun it after a rebuild)' : 'start its node, now and at every login' }}</span>
          <div class="cmd-well mono" data-testid="up-command">
            <span class="faint">{{ prompt() }}</span>
            <span class="grow cmd-text">{{ upCmd() }}</span>
            <kj-button kjVariant="ghost" kjAriaLabel="Copy the start command" (click)="copy(upCmd(), 'up')">{{ copied() === 'up' ? 'Copied' : 'Copy' }}</kj-button>
          </div>
        </div>
        <div class="add-step" role="status" aria-label="Connection">
          @switch (pair()) {
            @case ("idle") { <div class="muted">The code expires in 10 minutes. Opened the link it prints instead? This page notices.</div> }
            @case ("checking") { <div class="pair-wait"><orr-dot state="running" pulse />Approving the code…</div> }
            @case ("waiting") {
              <div class="pair-wait"><orr-dot state="running" pulse /><span><b class="w500">{{ pairedName() }}</b> is paired. Waiting for it to come online…</span></div>
              <p class="o-hint pair-help"><b>Not coming online?</b> Run <code>{{ upCmd() }}</code> on it (step 4); <code>orrery node status</code> says whether its node runs, and <code>~/.orrery/node/node.log</code> why it stopped. It dials <code>{{ relayShown() }}</code> out: a proxy or a firewall that blocks it keeps it offline.</p>
            }
            @case ("done") {
              <div class="pair-done">
                <orr-icon name="check" size="md" color="var(--sem-add)" />
                <span><b class="w500">{{ pairedName() }}</b> {{ pairedId() ? 'is online' : 'is connected' }}@if (pairedOs(); as o) { · {{ o }}}</span>
                <kj-button kjVariant="outline" class="kj-push" [routerLink]="pairedId() ? ['/machines', pairedId()] : ['/machines']">Open</kj-button>
                @if (pairedId()) {
                  <kj-button kjVariant="default" (click)="ui.openNewSession({ machine: pairedId()! })"><orr-icon name="plus" size="sm" />New session on it</kj-button>
                }
              </div>
            }
            @case ("failed") { <div class="err-line" role="alert">{{ pairError() }}</div> }
          }
        </div>
        @if (pairedId() && pairedChanges()) {
          <div class="add-step pair-changes">
            <cw-local-changes [machine]="pairedId()!" />
          </div>
        }
      </section>

      <section class="cw-card add-card accent-line" id="instance" aria-label="Create an instance">
        <div class="add-head">
          <orr-icon name="cloud" size="md" color="var(--ui-ink)" />
          <h2>Create an instance</h2>
          <span class="add-note">billed monthly · cancel any time</span>
        </div>
        @if (!creating()) {
          <p class="muted lh">A VPS we provision and keep running for you. It is yours: same machine every time, SSH if you want it. Sessions on it run in containers from the universal image, so any repo works.</p>
          @if (store.sizeList().length === 0) {
            <div class="o-choices o-choices--card size-grid" style="--n: 3" aria-busy="true" aria-label="Loading sizes">
              @for (i of [1, 2, 3]; track i) { <div class="o-choice o-choice--card skel-size"><orr-skeleton [lines]="3" /></div> }
            </div>
          } @else {
            <orr-choices class="size-grid" card [columns]="3" label="Size" [value]="chosen()?.id ?? null" (valueChange)="size.set($any($event))">
              @for (z of store.sizeList(); track z.id) {
                <orr-choice [value]="z.id">
                  <span class="size-top"><b class="o-choice__title">{{ z.label }}</b><span class="size-price mono">{{ shownMonthly(z.display, z.total_cents, z.currency) }}</span></span>
                  <span class="mono small ink2">{{ spec(z) }}</span>
                  <span class="o-choice__sub">{{ z.fits }}</span>
                </orr-choice>
              }
            </orr-choices>
          }
          <div class="two-col">
            <div>
              <label class="o-label field-label" for="i-name">Name</label>
              <input kjInput id="i-name" class="o-input o-input--mono" [value]="name()" (input)="nameEdited.set(true); name.set($any($event.target).value)" />
            </div>
            <div>
              <label class="o-label field-label" id="i-region-l">Region</label>
              <kj-select aria-labelledby="i-region-l" [value]="region()" (valueChange)="region.set($any($event))">
                @for (r of regions(); track r) {
                  <kj-option [value]="r" [kjLabel]="r">{{ r }}</kj-option>
                }
              </kj-select>
            </div>
          </div>
          @if (chosen(); as z) {
            <div class="breakdown">
              <span class="k">Hetzner {{ z.server_type ?? z.id }}</span><span class="v">{{ money(z.provider_cents, z.currency) }}/mo</span>
              <span class="k">Orrery service</span><span class="v">{{ money(z.fee_cents, z.currency) }}/mo</span>
              <span class="k">You pay</span><span class="v"><b class="price mono">{{ shownMonthly(z.display, z.total_cents, z.currency) }}</b>@if (z.display?.approximate) { <span class="faint"> · billed {{ monthly(z.total_cents, z.currency) }}</span>} · first invoice today, then monthly</span>
              <span class="k">Providers</span><span class="v trunc">your keys set in Orrery Cloud are synced to it on first boot</span>
            </div>
          }
          @if (store.sshKeys().length > 0) {
            <div class="d-ssh" aria-label="SSH keys">
              <span class="o-label field-label">SSH · optional, keys only</span>
              @for (k of store.sshKeys(); track k.id) {
                <label><kj-checkbox size="sm" [checked]="sshPick().includes(k.id)" (checkedChange)="pickSsh(k.id, $event)" /><span>{{ k.name }}</span><span class="mono faint small trunc">{{ k.fingerprint }}</span></label>
              }
            </div>
          }
          @if (cardNeeded()) {
            <div class="err-line" role="alert">Add a card before your first instance: it is billed monthly.
              <kj-button kjVariant="outline" [kjLoading]="cardBusy()" (click)="addCard()">Add a card</kj-button></div>
          }
          @if (createError(); as e) { <div class="err-line" role="alert">{{ e }}</div> }
          <div class="row-end">
            <kj-button kjVariant="default" [kjDisabled]="!chosen() || !validName()" [kjLoading]="submitting()" (click)="create()">
              <orr-icon name="cloud" size="sm" />Create {{ name() }} · {{ chosen() ? shownMonthly(chosen()!.display, chosen()!.total_cents, chosen()!.currency) : '' }}
            </kj-button>
          </div>
          @if (!validName() && name()) { <div class="err-line">Use a–z, 0–9 and “-”, up to 48 characters, like <code>cloud-orrery-2</code>.</div> }
        } @else {
          <ol class="steps" aria-label="Provisioning">
            @for (s of steps(); track $index) {
              <li class="step" [attr.data-state]="s.state"><span class="step-glyph mono">{{ s.glyph }}</span>{{ s.label }}</li>
            }
          </ol>
          @if (instance()?.state === 'failed') {
            <div class="err-line" role="alert">{{ instance()?.failure ?? 'Provisioning failed.' }} The server was deleted and billing stopped.</div>
            <div class="row-gap"><kj-button kjVariant="outline" (click)="reset()">Try again</kj-button></div>
          }
          @if (ready()) {
            <div class="row-gap">
              <kj-button kjVariant="default" [routerLink]="instance()?.machine_id ? ['/machines', instance()!.machine_id] : ['/machines']">Open {{ instance()?.name }}</kj-button>
              <kj-button kjVariant="outline" (click)="ui.openNewSession({ machine: instance()?.machine_id ?? undefined })"><orr-icon name="plus" size="sm" />New session on it</kj-button>
            </div>
          }
        }
      </section>
    </div>
  `,
})
export class AddMachinePage {
  protected readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  protected readonly money = money;
  protected readonly monthly = monthly;
  protected readonly shownMonthly = shownMonthly;
  protected readonly spec = sizeSpec;

  // ── connect ──────────────────────────────────────────────────────────
  protected readonly code = signal("");
  protected readonly pair = signal<PairPhase>("idle");
  protected readonly pairInfo = signal<PairInfo | null>(null);
  protected readonly pairError = signal("");
  protected readonly pairedId = signal<string | null>(null);
  /** Which command was copied last (its button says so for a moment). */
  protected readonly copied = signal<"install" | "join" | "up" | null>(null);
  protected readonly osOptions: SegOption[] = JOIN_OS.map((o) => ({ value: o.id, label: o.label }));
  protected readonly os = signal<JoinOs>(detectJoinOs(typeof navigator === "undefined" ? "" : navigator.userAgent));
  protected readonly osLabel = computed(() => JOIN_OS.find((o) => o.id === this.os())?.label ?? "");
  protected readonly osHint = computed(() => JOIN_OS.find((o) => o.id === this.os())?.hint ?? "");
  /** The relay `/me` names (nodes dial it), else this origin. */
  protected readonly relayShown = computed(() => this.store.relayUrl() ?? (typeof location === "undefined" ? "relay.example.dev" : location.origin));
  /** This app serves the API, so its origin is the cloud the node talks to. */
  protected readonly joinCmd = computed(() => joinCommand(this.relayShown(), typeof location === "undefined" ? null : location.origin, this.os(), this.from()));
  /** A Cloud on this computer has no release: it offers a build of the checkout, and opens on it. */
  protected readonly localCloud = typeof location !== "undefined" && isLocalCloud(location.hostname);
  protected readonly fromOptions: SegOption[] = [
    { value: "source", label: "From this checkout" },
    { value: "release", label: "From a release" },
  ];
  protected readonly from = signal<InstallFrom>(this.localCloud ? "source" : "release");
  protected readonly installCmd = computed(() => installCommand(this.os(), this.from()));
  protected readonly upCmd = computed(() => upCommand(this.os(), this.from()));
  protected readonly prompt = computed(() => (this.os() === "windows" ? "PS>" : "$"));
  private readonly pairedMachine = computed(() => this.store.machines().find((m) => m.id === this.pairedId()));
  /** What the machine had when it joined, against Cloud's (platform decision 0012 §2), right here. */
  protected readonly pairedChanges = computed(() => {
    const id = this.pairedId();
    return !!id && (this.store.changes()[id] ?? []).some((c) => c.origin === "join");
  });
  protected readonly pairedName = computed(() => this.pairedMachine()?.name ?? this.pairInfo()?.name ?? "The machine");
  protected readonly pairedOs = computed(() => this.pairedMachine()?.os ?? this.pairInfo()?.os ?? null);
  /** Computers known when the page first saw the list: a new one is the one being connected. */
  private known: Set<string> | null = null;
  private watch: ReturnType<typeof setInterval> | null = null;

  // ── instance ─────────────────────────────────────────────────────────
  /** The picked size; empty (or a name the catalogue no longer has) picks the first. */
  protected readonly size = signal("");
  protected readonly region = signal("fsn1");
  protected readonly name = signal("");
  protected readonly nameEdited = signal(false);
  protected readonly submitting = signal(false);
  protected readonly createError = signal<string | null>(null);
  protected readonly sshPick = signal<string[]>([]);
  protected readonly cardBusy = signal(false);
  /** Stripe is on and no card is on file (`card_required`), or the server just answered 402. */
  protected readonly cardRefused = signal(false);
  protected readonly cardNeeded = computed(() => this.cardRefused() || (!!this.store.sizes()?.card_required && !this.store.billing()?.card));
  protected readonly instance = signal<Instance | null>(null);
  protected readonly creating = computed(() => this.instance() !== null);
  protected readonly ready = computed(() => this.instance()?.state === "ready");
  protected readonly regions = computed(() => this.store.sizes()?.regions ?? ["fsn1", "nbg1", "hel1"]);
  protected readonly chosen = computed(() => {
    const list = this.store.sizeList();
    return list.find((z) => z.id === this.size()) ?? list.at(0) ?? null;
  });
  protected readonly validName = computed(() => /^[a-z0-9](?:[a-z0-9-]{0,46}[a-z0-9])?$/.test(this.name()));
  protected readonly steps = computed(() => {
    const inst = this.instance();
    const at = inst ? stepIndex(inst.state) : -1;
    const failed = inst?.state === "failed";
    return provisioningSteps(inst?.region ?? this.region()).map((label, i) => {
      const done = at > i || at >= 4;
      const now = at === i && at < 4;
      return { label, glyph: done ? "✓" : now ? "●" : failed && i === 0 ? "✗" : "○", state: done ? "done" : now ? "now" : "todo" };
    });
  });

  private timer: ReturnType<typeof setInterval> | null = null;

  constructor() {
    this.ui.crumbs.set(["Machines", "Add a machine"]);
    void this.store.refreshSshKeys().catch(() => undefined);
    void this.store.refreshBilling().catch(() => undefined);
    effect(() => {
      // Suggest the next free name once the machines are known, until the person types one.
      if (this.store.load() !== "ready" || this.nameEdited()) return;
      this.name.set(nextInstanceName(this.store.machines().map((m) => m.name)));
    });
    inject(DestroyRef).onDestroy(() => {
      this.stopPolling();
      this.stopWatch();
    });
    // Approved through the link the command prints (another tab, a phone):
    // a computer that was not there when the page opened is the one.
    this.watch = setInterval(() => void this.noticeNew(), PROVISION_POLL_MS);
  }

  private stopWatch(): void {
    if (this.watch !== null) clearInterval(this.watch);
    this.watch = null;
  }

  private async noticeNew(): Promise<void> {
    if (this.pair() !== "idle" || this.store.load() !== "ready") return;
    if (this.known === null) {
      this.known = new Set(this.store.machinesRaw().map((m) => m.id));
      return;
    }
    try {
      await this.store.refreshMachines();
    } catch {
      return;
    }
    if (this.pair() !== "idle") return;
    const fresh = this.store.machinesRaw().find((m) => m.kind === "computer" && !this.known!.has(m.id));
    if (fresh) this.followOnline(fresh.id);
  }

  protected pickOs(os: JoinOs): void {
    this.os.set(os);
  }

  /** Paired: wait for its node to dial in, then say it is online. */
  private followOnline(id: string): void {
    this.stopWatch();
    this.pairedId.set(id);
    this.pair.set("waiting");
    this.poll(async () => {
      await this.store.refreshMachines();
      // Its join summary lands as it joins: the import / conflict rows show as soon as they do.
      await this.store.refreshChanges(id).catch(() => undefined);
      const m = this.store.machinesRaw().find((x) => x.id === id);
      if (!m || !isOnline(m)) return false;
      this.pair.set("done");
      this.toasts.ok(`${m.name} is online`);
      return true;
    });
  }

  protected onCode(raw: string): void {
    this.code.set(normalizeCode(raw));
    if (this.pair() === "failed") this.pair.set("idle");
  }

  protected async copy(text: string, which: "install" | "join" | "up"): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      this.copied.set(which);
      setTimeout(() => this.copied.update((c) => (c === which ? null : c)), 1600);
    } catch {
      this.toasts.error("The browser blocked the clipboard: select the command and copy it.");
    }
  }

  async approve(): Promise<void> {
    const code = this.code();
    if (code.length !== 9) return;
    this.pair.set("checking");
    try {
      const info = await this.api.pairInfo(code);
      this.pairInfo.set(info);
      const before = new Set(this.store.machinesRaw().map((m) => m.id));
      await this.api.pairApprove(code);
      if (info.kind === "client") {
        // A terminal or an app, not a machine: nothing comes online.
        this.pair.set("done");
        this.toasts.ok(`${info.name} connected`);
        return;
      }
      this.stopWatch();
      this.pair.set("waiting");
      // The node polls for its token, then registers: find it, then wait for it online.
      this.poll(async () => {
        await this.store.refreshMachines();
        const fresh = this.store.machinesRaw().find((m) => !before.has(m.id));
        if (fresh) this.followOnline(fresh.id);
        return false;
      });
    } catch (e) {
      this.pairError.set(errorText(e));
      this.pair.set("failed");
    }
  }

  async create(): Promise<void> {
    const z = this.chosen();
    if (!z || !this.validName()) return;
    this.submitting.set(true);
    this.createError.set(null);
    try {
      const inst = await this.api.createInstance(this.name(), z.id, this.region(), this.sshPick());
      this.instance.set(inst);
      this.poll(async () => {
        const cur = await this.api.instance(inst.id);
        this.instance.set(cur);
        if (cur.state === "ready") {
          this.toasts.ok(`${cur.name} is ready · ${shownMonthly(cur.price.display, cur.price.monthly_cents, cur.price.currency)}`);
          await this.store.refreshMachines();
          return true;
        }
        return cur.state === "failed" || cur.state === "destroyed";
      });
    } catch (e) {
      if (e instanceof ApiError && (e.status === 402 || e.code === "card_required")) this.cardRefused.set(true);
      else this.createError.set(errorText(e));
    } finally {
      this.submitting.set(false);
    }
  }

  protected pickSsh(id: string, on: boolean): void {
    this.sshPick.update((l) => (on ? [...l.filter((x) => x !== id), id] : l.filter((x) => x !== id)));
  }

  protected async addCard(): Promise<void> {
    this.cardBusy.set(true);
    try {
      location.assign(await this.api.cardSetupUrl());
    } catch (e) {
      this.createError.set(errorText(e));
      this.cardBusy.set(false);
    }
  }

  protected reset(): void {
    this.instance.set(null);
    this.stopPolling();
  }

  private poll(tick: () => Promise<boolean>): void {
    this.stopPolling();
    const run = async () => {
      try {
        if (await tick()) this.stopPolling();
      } catch (e) {
        this.toasts.error(errorText(e));
        this.stopPolling();
      }
    };
    this.timer = setInterval(() => void run(), PROVISION_POLL_MS);
    void run();
  }

  private stopPolling(): void {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
  }
}
