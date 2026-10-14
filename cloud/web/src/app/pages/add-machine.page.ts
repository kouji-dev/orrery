import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, signal } from "@angular/core";
import { Router, RouterLink } from "@angular/router";
import {
  KjButtonComponent,
  KjCheckboxComponent,
  KjOptionComponent,
  KjSelectComponent,
} from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrChoiceComponent, OrrChoicesComponent, OrrDotComponent, OrrIconComponent, OrrSkeletonComponent } from "@orrery/ui";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import type { Instance, PairInfo } from "../api/types";
import { provisioningSteps } from "../lib/catalog";
import { money, monthly, shownMonthly } from "../lib/format";
import { sizeSpec } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";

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

export type PairPhase = "idle" | "checking" | "waiting" | "done" | "failed";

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
  imports: [OrrSkeletonComponent, OrrDotComponent, OrrIconComponent, 
    KjCheckboxComponent,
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
          <span class="eyebrow small">1 · on that machine</span>
          <div class="cmd-well mono">
            <span class="faint">$</span>
            <span class="grow">{{ joinCommand() }}</span>
            <kj-button kjVariant="ghost" (click)="copy()">{{ copied() ? 'Copied' : 'Copy' }}</kj-button>
          </div>
        </div>
        <div class="add-step">
          <span class="eyebrow small">2 · type the code it prints</span>
          <div class="row-gap">
            <label class="sr-only" for="a-code">Device code</label>
            <input kjInput id="a-code" class="o-input o-input--lg code-field" autocomplete="off" spellcheck="false" placeholder="ABCD-EFGH" [value]="code()" (input)="onCode($any($event.target).value)" (keydown.enter)="approve()" />
            <kj-button kjVariant="default" [kjDisabled]="code().length !== 9 || pair() === 'checking' || pair() === 'waiting'" [kjLoading]="pair() === 'checking'" (click)="approve()">Approve</kj-button>
          </div>
        </div>
        @switch (pair()) {
          @case ("idle") { <div class="muted">The code expires in 10 minutes.</div> }
          @case ("waiting") {
            <div class="pair-wait"><orr-dot state="running" pulse />Waiting for {{ pairInfo()?.name ?? 'the machine' }} to answer…</div>
          }
          @case ("done") {
            <div class="pair-done">
              <orr-icon name="check" size="md" color="var(--sem-add)" />
              <span><b class="w500">{{ pairedName() }}</b> connected@if (pairInfo()?.os) { · {{ pairInfo()!.os }}}</span>
              <kj-button kjVariant="outline" class="kj-push" [routerLink]="pairedId() ? ['/machines', pairedId()] : ['/machines']">Open</kj-button>
            </div>
          }
          @case ("failed") { <div class="err-line" role="alert">{{ pairError() }}</div> }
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
  protected readonly copied = signal(false);
  /** The relay `/me` names (nodes dial it), else this origin. */
  protected readonly joinCommand = computed(() => {
    const relay = this.store.relayUrl();
    const where = relay ?? (typeof location === "undefined" ? "relay.example.dev" : location.origin);
    return `orrery node join ${where}`;
  });
  protected readonly pairedName = computed(() => this.store.machines().find((m) => m.id === this.pairedId())?.name ?? this.pairInfo()?.name ?? "machine");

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
    inject(DestroyRef).onDestroy(() => this.stopPolling());
  }

  protected onCode(raw: string): void {
    this.code.set(normalizeCode(raw));
    if (this.pair() === "failed") this.pair.set("idle");
  }

  protected async copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(this.joinCommand());
      this.copied.set(true);
      setTimeout(() => this.copied.set(false), 1600);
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
      await this.api.pairApprove(code);
      const before = new Set(this.store.machinesRaw().map((m) => m.id));
      this.pair.set("waiting");
      this.poll(async () => {
        await this.store.refreshMachines();
        const fresh = this.store.machinesRaw().find((m) => !before.has(m.id));
        if (fresh || info.kind === "client") {
          this.pairedId.set(fresh?.id ?? null);
          this.pair.set("done");
          this.toasts.ok(`${fresh?.name ?? info.name} connected`);
          return true;
        }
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
