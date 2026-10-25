import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { KjButtonComponent } from "@kouji-ui/components";

import { CloudApi, errorText } from "../api/cloud-api";
import type { ConfigHistoryEntry } from "../api/types";
import { ago } from "../lib/format";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";

/** Who and where an entry came from, in words: `studio-pc, by hand`, `the web`, `restore`. */
export function entryWho(e: Pick<ConfigHistoryEntry, "origin" | "by_client">, machine: string | null): string {
  const how = e.origin === "hand" ? "by hand" : e.origin === "flow" ? "in a setup flow" : e.origin === "join" ? "when it joined" : e.origin === "restore" ? "restored" : "";
  const who = machine ?? (e.by_client === "web" ? "the web" : e.by_client);
  return [who, how].filter(Boolean).join(", ");
}

/** `a → b`, a removal and an addition read as such (secrets arrive masked). */
export function entryChange(e: Pick<ConfigHistoryEntry, "prev_shown" | "new_shown">): string {
  return `${e.prev_shown ?? "not set"} → ${e.new_shown ?? "removed"}`;
}

/**
 * Config history (decision 0022): changes sync both ways on their own, last write wins; this lists
 * who changed which key, from where, and what it was before, with **Restore**. `machine` narrows to
 * one machine's layer; without it, the account layer.
 */
@Component({
  selector: "cw-config-history",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjButtonComponent],
  host: { class: "config-history", "[attr.data-machine]": "machine()" },
  template: `
    <div class="hist-head"><b>History</b><span class="muted small">Changes sync on their own; the last write wins. Restore puts a key's previous value back.</span></div>
    @for (e of shown(); track e.id) {
      <div class="hist-row" [attr.data-key]="e.key">
        <span class="mono hist-key trunc" [title]="e.key">{{ e.key }}</span>
        <span class="mono hist-val trunc">{{ change(e) }}</span>
        <span class="muted small hist-who trunc">{{ who(e) }} · {{ ago(e.at) === 'now' ? 'just now' : ago(e.at) + ' ago' }}</span>
        <kj-button kjVariant="outline" kjSize="sm" [kjLoading]="busy() === e.id" [kjDisabled]="busy() !== null" [kjAriaLabel]="'Restore ' + e.key" (click)="restore(e)">Restore</kj-button>
      </div>
    } @empty {
      <p class="muted small hist-empty">{{ loaded() ? 'No changes yet.' : 'Loading…' }}</p>
    }
    @if (entries().length > limit()) {
      <kj-button kjVariant="ghost" kjSize="sm" (click)="limit.set(limit() + 10)">Show more</kj-button>
    }
    @if (error(); as e) {
      <div class="err-line" role="alert">{{ e }}</div>
    }
  `,
})
export class ConfigHistoryComponent {
  /** A machine's layer; `null`: the account's. */
  readonly machine = input<string | null>(null);

  private readonly api = inject(CloudApi);
  private readonly store = inject(CloudStore);
  private readonly toasts = inject(Toasts);

  protected readonly ago = ago;
  protected readonly change = entryChange;
  protected readonly entries = signal<ConfigHistoryEntry[]>([]);
  protected readonly loaded = signal(false);
  protected readonly limit = signal(8);
  protected readonly busy = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly shown = computed(() => this.entries().slice(0, this.limit()));

  constructor() {
    // Another layer, or a `config` event: read again.
    effect(() => {
      const id = this.machine();
      this.store.configTick();
      untracked(() => void this.load(id));
    });
  }

  protected who(e: ConfigHistoryEntry): string {
    const m = e.by_machine_id ? (this.store.machinesRaw().find((x) => x.id === e.by_machine_id)?.name ?? e.by_machine_id) : null;
    return entryWho(e, m);
  }

  private async load(machine: string | null): Promise<void> {
    try {
      const all = await this.api.configHistory(machine ? { machine } : {});
      this.entries.set(all.filter((e) => (machine ? e.machine_id === machine : e.layer === "account")));
      this.error.set(null);
    } catch (e) {
      this.error.set(errorText(e));
    } finally {
      this.loaded.set(true);
    }
  }

  protected async restore(e: ConfigHistoryEntry): Promise<void> {
    this.busy.set(e.id);
    this.error.set(null);
    try {
      await this.api.restoreHistory(e.id);
      this.toasts.ok(`${e.key} restored · every machine has it within seconds`);
      await this.load(this.machine());
    } catch (err) {
      this.error.set(errorText(err));
    } finally {
      this.busy.set(null);
    }
  }
}
