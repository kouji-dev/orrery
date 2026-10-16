import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { KjButtonComponent, KjCheckboxComponent } from "@kouji-ui/components";
import { OrrIconComponent, OrrSegComponent, type SegOption } from "@orrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import type { LocalChange, ResolveChanges } from "../api/types";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";

/** Which value a key keeps: the machine's (uploaded to Cloud) or Cloud's (written back to the machine). */
export type Pick = "machine" | "cloud";

/** `••••x9Qa`, `"gemini"`, or what a removal reads as. */
export function shownValue(v: string | null, side: Pick): string {
  if (v !== null) return v;
  return side === "machine" ? "removed here" : "not set";
}

/**
 * The resolve body for the picked rows: ticked rows go up (`machine`) or come
 * down (`cloud`); an unticked row is left out, so it stays pending.
 */
export function resolveBody(rows: readonly { key: string; on: boolean; pick: Pick }[], scope: "account" | "machine" = "account"): ResolveChanges {
  const on = rows.filter((r) => r.on);
  const body: ResolveChanges = { upload: on.filter((r) => r.pick === "machine").map((r) => r.key), use_cloud: on.filter((r) => r.pick === "cloud").map((r) => r.key) };
  if (scope === "machine") body.scope = "machine";
  return body;
}

/**
 * A joined machine's local changes (platform decision 0012 §2, §4), answered here:
 *
 * - **Join** rows (what the machine had when it joined): one row per key, the machine's value
 *   against Cloud's, secrets masked; pick per row or all at once, untick to leave it pending.
 * - **Hand** edits (typed into its `config.toml` since): **Sync to Cloud** or **Use Cloud's**.
 *
 * Until answered the machine keeps its own value. A flow's change is answered by Cloud on its own.
 */
@Component({
  selector: "cw-local-changes",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent, KjCheckboxComponent, OrrIconComponent, OrrSegComponent],
  host: { class: "local-changes", "[attr.data-machine]": "machine()" },
  template: `
    @if (joinRows().length) {
      <section class="lc-join" role="group" [attr.aria-label]="joinTitle()">
        <div class="lc-head">
          <b>{{ joinTitle() }}</b>
          <span class="muted lh">{{ joinHint() }}</span>
        </div>
        <div class="lc-bulk row-gap wrap">
          <kj-button kjVariant="outline" kjSize="sm" (click)="all('machine')">All from machine</kj-button>
          <kj-button kjVariant="outline" kjSize="sm" (click)="all('cloud')">All from Cloud</kj-button>
        </div>
        <div class="lc-table" role="table" [attr.aria-label]="'Keys on ' + name()">
          <div class="lc-row lc-cols" role="row">
            <span role="columnheader"><span class="sr-only">Include</span></span>
            <span role="columnheader">Key</span>
            <span role="columnheader">{{ name() }}</span>
            <span role="columnheader">Orrery Cloud</span>
            <span role="columnheader">Keep</span>
          </div>
          @for (r of joinRows(); track r.key) {
            <div class="lc-row" role="row" [attr.data-key]="r.key" [class.off]="!r.on">
              <span role="cell"><label class="lc-tick"><kj-checkbox size="sm" [checked]="r.on" (checkedChange)="tick(r.key, $event)" /><span class="sr-only">Include {{ r.key }}</span></label></span>
              <span role="cell" class="mono lc-key">{{ r.key }}</span>
              <span role="cell" class="mono lc-val" data-side="machine" [class.picked]="r.on && r.pick === 'machine'"><span class="lc-side" aria-hidden="true">{{ name() }} </span><span class="lc-v">{{ shown(r.shown, 'machine') }}</span></span>
              <span role="cell" class="mono lc-val" data-side="cloud" [class.picked]="r.on && r.pick === 'cloud'"><span class="lc-side" aria-hidden="true">Cloud </span><span class="lc-v">{{ shown(r.cloud, 'cloud') }}</span></span>
              <span role="cell"><orr-seg size="xs" [label]="'Keep for ' + r.key" [options]="pickOptions" [value]="r.pick" (valueChange)="pickRow(r.key, $any($event))" /></span>
            </div>
          }
        </div>
        <div class="row-gap wrap lc-foot">
          <kj-button kjVariant="default" [kjDisabled]="picked() === 0" [kjLoading]="busy()" (click)="apply('account')">{{ applyLabel() }}</kj-button>
          @if (uploads() > 0) {
            <kj-button kjVariant="ghost" [kjDisabled]="busy()" (click)="apply('machine')">Keep on {{ name() }} only</kj-button>
          }
          <span class="o-hint">{{ footHint() }}</span>
        </div>
      </section>
    }
    @for (c of handRows(); track c.key) {
      <div class="o-banner o-banner--attn lc-hand" role="note" [attr.data-key]="c.key">
        <orr-icon name="alert" size="sm" />
        <span class="o-banner__body">
          <b>{{ name() }}</b> {{ verb(c) }} <code>{{ c.key }}</code> locally
          <span class="lc-vs mono">{{ shown(c.shown, 'machine') }} · Cloud: {{ shown(c.cloud, 'cloud') }}</span>
          <span class="lc-why">It keeps its own value until you answer.</span>
        </span>
        <span class="row-gap lc-acts">
          <kj-button kjVariant="default" kjSize="sm" [kjLoading]="busyKey() === c.key" (click)="answer(c.key, 'machine')">Sync to Cloud</kj-button>
          <kj-button kjVariant="outline" kjSize="sm" [kjDisabled]="busyKey() === c.key" (click)="answer(c.key, 'cloud')">Use Cloud's</kj-button>
        </span>
      </div>
    }
    @if (error(); as e) {
      <div class="err-line" role="alert">{{ e }}</div>
    }
  `,
})
export class LocalChangesComponent {
  /** The machine's id. */
  readonly machine = input.required<string>();

  private readonly store = inject(CloudStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);

  protected readonly pickOptions: SegOption[] = [
    { value: "machine", label: "Machine" },
    { value: "cloud", label: "Cloud" },
  ];
  protected readonly shown = shownValue;

  protected readonly name = computed(() => this.store.machinesRaw().find((m) => m.id === this.machine())?.name ?? this.machine());
  private readonly list = computed<LocalChange[]>(() => this.store.changes()[this.machine()] ?? []);
  /** Per key: ticked, and which side. Default: ticked, the machine's. */
  private readonly picks = signal<Record<string, { on: boolean; pick: Pick }>>({});
  protected readonly joinRows = computed(() =>
    this.list()
      .filter((c) => c.origin === "join")
      .map((c) => ({ ...c, on: this.picks()[c.key]?.on ?? true, pick: this.picks()[c.key]?.pick ?? ("machine" as Pick) })),
  );
  protected readonly handRows = computed(() => this.list().filter((c) => c.origin === "hand"));
  /** Cloud has none of them: an import, not a conflict. */
  private readonly importOnly = computed(() => this.joinRows().every((r) => r.cloud === null));
  protected readonly joinTitle = computed(() => (this.importOnly() ? `Found on ${this.name()}` : `${this.name()} and Orrery Cloud differ`));
  protected readonly joinHint = computed(() =>
    this.importOnly()
      ? "Its own setup, not in Orrery Cloud yet. Upload it and every machine gets it; untick what should wait."
      : "Pick per key which value every machine gets. Keys are uploaded only on your confirm; secrets stay masked.",
  );
  protected readonly picked = computed(() => this.joinRows().filter((r) => r.on).length);
  protected readonly uploads = computed(() => this.joinRows().filter((r) => r.on && r.pick === "machine").length);
  protected readonly applyLabel = computed(() => {
    const n = this.picked();
    if (n === 0) return "Nothing ticked";
    return this.importOnly() && this.uploads() === n ? `Upload ${n} to Orrery Cloud` : `Apply ${n} ${n === 1 ? "key" : "keys"}`;
  });
  protected readonly footHint = computed(() => {
    const skipped = this.joinRows().length - this.picked();
    return skipped > 0 ? `${skipped} unticked: ${this.name()} keeps its own, and it stays here to answer.` : "Every machine has the result within seconds.";
  });

  protected readonly busy = signal(false);
  protected readonly busyKey = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);

  constructor() {
    // Another machine: its own picks, and its changes now.
    effect(() => {
      const id = this.machine();
      untracked(() => {
        this.picks.set({});
        this.error.set(null);
        void this.store.refreshChanges(id).catch(() => undefined);
      });
    });
  }

  protected verb(c: LocalChange): string {
    return c.kind === "added" ? "added" : c.kind === "removed" ? "removed" : "changed";
  }

  protected tick(key: string, on: boolean): void {
    this.picks.update((p) => ({ ...p, [key]: { on, pick: p[key]?.pick ?? "machine" } }));
  }

  protected pickRow(key: string, pick: Pick): void {
    this.picks.update((p) => ({ ...p, [key]: { on: true, pick } }));
  }

  protected all(pick: Pick): void {
    this.picks.set(Object.fromEntries(this.joinRows().map((r) => [r.key, { on: true, pick }])));
  }

  async apply(scope: "account" | "machine"): Promise<void> {
    const body = resolveBody(this.joinRows(), scope);
    if (body.upload.length + body.use_cloud.length === 0) return;
    this.busy.set(true);
    await this.send(body, scope === "machine" ? `Kept on ${this.name()} only` : `Answered · every machine gets it within seconds`);
    this.busy.set(false);
  }

  async answer(key: string, pick: Pick): Promise<void> {
    this.busyKey.set(key);
    await this.send(pick === "machine" ? { upload: [key], use_cloud: [] } : { upload: [], use_cloud: [key] }, pick === "machine" ? `${key} synced to Orrery Cloud` : `${this.name()} takes Cloud's ${key}`);
    this.busyKey.set(null);
  }

  private async send(body: ResolveChanges, ok: string): Promise<void> {
    const id = this.machine();
    this.error.set(null);
    try {
      const left = await this.api.resolveChanges(id, body);
      this.store.setChanges(id, left.changes ?? []);
      this.toasts.ok(ok);
      // Cloud's layer moved for an upload: the pages read it again.
      if (body.upload.length) void this.store.refreshUserConfig().catch(() => undefined);
      if (body.scope === "machine" || body.use_cloud.length) void this.store.refreshMachineConfig(id).catch(() => undefined);
    } catch (e) {
      this.error.set(errorText(e));
    }
  }
}
