import { ChangeDetectionStrategy, Component, effect, inject, input, signal, untracked } from "@angular/core";
import { RouterLink } from "@angular/router";
import { KjButtonComponent, KjCheckboxComponent } from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrIconComponent, OrrMarkComponent } from "@orrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import { ago } from "../lib/format";
import type { PairInfo } from "../api/types";
import { normalizeCode } from "./add-machine.page";

type Phase = "enter" | "checking" | "confirm" | "approved" | "denied" | "failed";

/**
 * Pairing approval (`verification_uri` = `/pair?code=…`, plan 03): a machine
 * or a client (the phone, the ADE, a TUI) printed a device code; the person
 * signed in here sees what is asking and approves or denies it.
 */
@Component({
  selector: "cw-pair-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrMarkComponent, RouterLink, KjButtonComponent, KjCheckboxComponent, KjInput],
  host: { class: "auth-page" },
  template: `
    <main class="auth-card cw-card" aria-labelledby="pair-title">
      <div class="auth-brand"><orr-mark [size]="32" plate /><span class="word big"><span class="o">O</span>rrery</span><span class="sub">Cloud</span></div>
      <h1 id="pair-title">Pair a device</h1>
      @switch (phase()) {
        @case ("confirm") {
          @if (info(); as i) {
            <p class="muted lh">{{ i.kind === 'node' ? 'A machine' : 'A screen' }} wants to join your account:</p>
            <div class="pair-who">
              <orr-icon [name]="i.kind === 'node' ? 'monitor' : 'phone'" size="md" color="var(--ui-ink)" />
              <div class="col"><b class="w500">{{ i.name }}</b><span class="small muted">{{ i.kind === 'node' ? 'machine' : 'client' }}@if (i.os) { · {{ i.os }}} · code <span class="mono">{{ code() }}</span></span></div>
            </div>
            <p class="small muted pair-origin">From {{ i.source_ip ?? 'an unknown address' }}, {{ ago(i.started_at) === 'now' ? 'just now' : ago(i.started_at) + ' ago' }}</p>
            @if (i.kind === 'node') {
              <p class="small muted pair-sends">Joining sends this machine's configuration to Orrery Cloud, keys included.</p>
              @if (i.take_over; as t) {
                <label class="pair-takeover"><kj-checkbox size="sm" [checked]="takeOver()" (checkedChange)="takeOver.set($event)" /><span>Replace <b>{{ t.machine_name }}</b>: the same computer and home, offline now. Its sessions stay.</span></label>
              }
            }
            <p class="small faint">Only approve a code you just saw on your own device, from where you are.</p>
            <div class="row-gap">
              <kj-button kjVariant="default" [kjLoading]="busy()" (click)="decide(true)"><orr-icon name="check" size="sm" />Approve</kj-button>
              <kj-button kjVariant="danger-soft" [kjDisabled]="busy()" (click)="decide(false)">Deny</kj-button>
            </div>
          }
        }
        @case ("approved") {
          <div class="pair-done"><orr-icon name="check" size="md" color="var(--sem-add)" /><span><b class="w500">{{ info()?.name }}</b> is paired. It finishes on its own.</span></div>
          <kj-button kjVariant="outline" routerLink="/machines">Open Machines</kj-button>
        }
        @case ("denied") {
          <p class="muted lh">Denied. {{ info()?.name }} was not paired; its code no longer works.</p>
          <kj-button kjVariant="ghost" (click)="restart()">Pair another device</kj-button>
        }
        @default {
          <p class="muted lh">Type the code your device printed.</p>
          <div class="row-gap">
            <label class="sr-only" for="pair-code">Device code</label>
            <input kjInput id="pair-code" class="o-input o-input--lg code-field" autocomplete="off" spellcheck="false" placeholder="ABCD-EFGH" [value]="code()" (input)="code.set(normalize($any($event.target).value))" (keydown.enter)="check()" />
            <kj-button kjVariant="default" [kjDisabled]="code().length !== 9" [kjLoading]="phase() === 'checking'" (click)="check()">Continue</kj-button>
          </div>
          @if (phase() === 'failed') { <div class="err-line" role="alert">{{ error() }}</div> }
        }
      }
    </main>
  `,
})
export class PairPage {
  /** `?code=` from `verification_uri_complete`. */
  readonly codeParam = input<string | undefined>(undefined, { alias: "code" });

  private readonly api = inject(CloudApi);
  protected readonly code = signal("");
  protected readonly phase = signal<Phase>("enter");
  protected readonly info = signal<PairInfo | null>(null);
  protected readonly error = signal("");
  protected readonly busy = signal(false);
  protected readonly takeOver = signal(false);
  protected readonly normalize = normalizeCode;
  protected readonly ago = ago;

  constructor() {
    effect(() => {
      const c = this.codeParam();
      if (c)
        untracked(() => {
          this.code.set(normalizeCode(c));
          void this.check();
        });
    });
  }

  async check(): Promise<void> {
    if (this.code().length !== 9) return;
    this.phase.set("checking");
    try {
      this.info.set(await this.api.pairInfo(this.code()));
      this.phase.set("confirm");
    } catch (e) {
      this.error.set(errorText(e));
      this.phase.set("failed");
    }
  }

  async decide(approve: boolean): Promise<void> {
    this.busy.set(true);
    try {
      if (approve) await this.api.pairApprove(this.code(), this.takeOver());
      else await this.api.pairDeny(this.code());
      this.phase.set(approve ? "approved" : "denied");
    } catch (e) {
      this.error.set(errorText(e));
      this.phase.set("failed");
    } finally {
      this.busy.set(false);
    }
  }

  protected restart(): void {
    this.code.set("");
    this.info.set(null);
    this.phase.set("enter");
  }
}
