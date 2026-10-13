import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal } from "@angular/core";
import { NgTemplateOutlet } from "@angular/common";
import { Router, RouterLink } from "@angular/router";
import {
  KjAlertActionsComponent,
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertTitleComponent,
  KjButtonComponent,
  KjCheckboxComponent,
  KjConfirmPopupActionComponent,
  KjConfirmPopupActionsComponent,
  KjConfirmPopupCancelComponent,
  KjConfirmPopupComponent,
  KjConfirmPopupContentComponent,
  KjConfirmPopupMessageComponent,
  KjConfirmPopupTriggerComponent,
  KjSkeletonComponent,
} from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";

import { CloudApi, errorText } from "../api/cloud-api";
import type { Instance } from "../api/types";
import type { MachineView } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { DotComponent } from "../ui/dot.component";

/**
 * Machines (design/CloudApp-01, -02): the needs-you banner, one card per
 * machine (computers and instances together, decision 0005), every session
 * in one table, and the selected machine's detail panel.
 */
@Component({
  selector: "cw-machines-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    NgTemplateOutlet,
    RouterLink,
    KjButtonComponent,
    KjIconDirective,
    DotComponent,
    KjAlertComponent,
    KjAlertTitleComponent,
    KjAlertDescriptionComponent,
    KjAlertActionsComponent,
    KjCheckboxComponent,
    KjSkeletonComponent,
    KjConfirmPopupComponent,
    KjConfirmPopupTriggerComponent,
    KjConfirmPopupContentComponent,
    KjConfirmPopupMessageComponent,
    KjConfirmPopupActionsComponent,
    KjConfirmPopupCancelComponent,
    KjConfirmPopupActionComponent,
  ],
  host: { class: "page" },
  template: `
    @if (layout.phone()) {
      <div class="cw-scroll phone-list">
        @if (sel(); as m) {
          <div class="p-eyebrow">Machine</div>
          <div class="p-row"><span class="muted">Size</span><span class="push ink2">{{ m.size }}</span></div>
          @if (m.isInstance) { <div class="p-row"><span class="muted">Price</span><span class="push mono accent">{{ m.price }}</span></div> }
          @if (m.uptime && m.uptime !== '—') {
            <div class="p-row"><span class="muted">Up</span><span class="push mono small ink2">{{ m.uptime }}</span></div>
            <div class="p-row"><span class="muted">Latency</span><span class="push mono small ink2">{{ m.latency }}</span></div>
          } @else {
            <div class="p-row"><span class="muted">Seen</span><span class="push ink2">{{ m.seen }}</span></div>
          }
          <div class="p-row"><span class="muted">Node</span><span class="push mono small ink2">orrery {{ m.node }}</span></div>
          <div class="p-row"><span class="muted">Providers</span><span class="push ink2 trunc">{{ m.providers }}</span></div>
          <div class="p-row"><span class="muted">Repos</span><span class="push mono small ink2 trunc">{{ m.repoList }}</span></div>
          <div class="p-eyebrow">Sessions</div>
          @for (x of selSessions(); track x.key) {
            <a class="s-row" [routerLink]="['/sessions', x.machine, x.id]">
              <cw-dot [state]="x.state" />
              <span class="s-text"><span class="s-top"><b class="w500">{{ x.id }}</b><span class="st small" [attr.data-state]="x.state">{{ x.label }}</span></span>
                <span class="s-prev">{{ x.title }}</span><span class="mono small faint">{{ x.repo }} · {{ x.agent }}</span></span>
              <span class="mono small faint">{{ x.last }}</span><i kjIcon="chevron-right" class="ico-15 faint"></i>
            </a>
          } @empty {
            <p class="p-empty">No sessions on this machine.</p>
          }
          @if (m.presence !== 'offline') {
            <div class="p-pad"><kj-button kjVariant="outline" class="full big" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })">+ New session here</kj-button></div>
          }
        } @else {
          <div class="p-eyebrow">Yours</div>
          @if (store.load() === 'failed') {
            <ng-container [ngTemplateOutlet]="failedTpl" />
          }
          @if (store.load() === 'loading' || store.load() === 'idle') {
            <div aria-busy="true" aria-label="Loading machines">
              @for (i of [1, 2, 3]; track i) { <div class="s-row m-row skel-row"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="2" /></div> }
            </div>
          }
          @for (m of store.machines(); track m.id) {
            <a class="s-row m-row" [routerLink]="['/machines', m.id]">
              <cw-dot [state]="m.presence" />
              <span class="s-text">
                <span class="s-top"><b class="w500" [class.muted]="m.presence === 'offline'">{{ m.name }}</b>@if (m.isInstance) { <span class="cw-chip small-chip">instance</span> }</span>
                <span class="s-prev">{{ m.isInstance ? m.size.split(' · ')[0] + ' · ' + m.price : m.os }} · {{ m.presence === 'offline' ? m.seen : m.sessions + (m.sessions === 1 ? ' session' : ' sessions') }}</span>
              </span>
              <span class="mc-state small" [attr.data-state]="m.presence">{{ m.stateLabel }}</span>
              <i kjIcon="chevron-right" class="ico-15 faint"></i>
            </a>
          } @empty {
            @if (store.load() === 'ready') {
              <p class="p-note">No machines yet. Add one in Orrery Cloud on the web, or run <code class="cw-code">orrery node join</code> on it.</p>
            }
          }
          <p class="p-note">Instances are billed monthly. Creating one, and editing extensions or providers, happens in Orrery Cloud on the web.</p>
        }
      </div>
    } @else {
    <div class="page-head">
      <div class="head-text">
        <h1>Machines</h1>
        <p>Your computers and your instances, one list. Every one runs the same <code class="cw-code">orrery node</code>.</p>
      </div>
      <div class="head-actions">
        <kj-button kjVariant="outline" routerLink="/add" fragment="connect"><i kjIcon="link" class="ico-13"></i>Connect a computer</kj-button>
        <kj-button kjVariant="default" routerLink="/add" fragment="instance"><i kjIcon="cloud" class="ico-13"></i>Create an instance</kj-button>
      </div>
    </div>

    <div class="split">
      <div class="cw-scroll content-col">
        @switch (store.load()) {
          @case ("loading") {
            <div class="card-grid" aria-busy="true" aria-label="Loading machines">
              @for (i of [1, 2, 3]; track i) {
                <div class="cw-card machine-card skel-card">
                  <kj-skeleton kjSkeletonShape="text" kjWidth="60%" />
                  <kj-skeleton kjSkeletonShape="text-block" [kjLines]="5" />
                  <kj-skeleton kjSkeletonShape="text" kjWidth="45%" />
                </div>
              }
            </div>
          }
          @case ("failed") {
            <ng-container [ngTemplateOutlet]="failedTpl" />
          }
          @default {
            @for (s of store.needs(); track s.key) {
              <a class="needs-banner" [routerLink]="['/sessions', s.machine, s.id]">
                <span class="attn-dot big"></span>
                <span class="eyebrow attn">Needs you</span>
                <span class="nb-text"><b>{{ s.id }}</b> on {{ s.machineName }} is waiting for your answer</span>
                <span class="nb-also">also on your phone and in the ADE</span>
                <span class="btn-look primary">Review</span>
              </a>
            }

            @if (store.machines().length === 0) {
              <div class="empty-line">
                <span>No machines yet. Connect a computer you own, or create an instance we run for you.</span>
                <kj-button kjVariant="default" routerLink="/add">Add a machine</kj-button>
              </div>
            } @else {
              <div class="card-grid">
                @for (m of store.machines(); track m.id) {
                  <article class="cw-card machine-card" [class.selected]="m.id === selected()">
                    <a class="mc-name" [routerLink]="m.id === selected() ? ['/machines'] : ['/machines', m.id]" [class.offline]="m.presence === 'offline'">
                      <cw-dot [state]="m.presence" />
                      <span>{{ m.name }}</span>
                      @if (m.isInstance) { <span class="cw-chip">instance</span> }
                      <span class="mc-state" [attr.data-state]="m.presence">{{ m.stateLabel }}</span>
                    </a>
                    <div class="cw-kv">
                      <span class="k">System</span><span class="v trunc">{{ m.os }} · {{ m.where }}</span>
                      <span class="k">Size</span><span class="v trunc">{{ m.size }}</span>
                      <span class="k">Sessions</span><span class="v mono trunc">{{ m.sessions }}</span>
                      <span class="k">Providers</span><span class="v trunc">{{ m.providers }}</span>
                      <span class="k">Repos</span><span class="v mono trunc">{{ m.repoList }}</span>
                      @if (m.isInstance) {
                        <span class="k">Price</span><span class="v trunc"><b class="price">{{ m.price }}</b> · {{ m.priceDetail }}</span>
                      }
                    </div>
                    <div class="mc-actions">
                      @if (m.presence !== 'offline') {
                        <kj-button kjVariant="outline" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })"><i kjIcon="plus" class="ico-13"></i>New session</kj-button>
                        <kj-button kjVariant="ghost" [routerLink]="['/extensions']" [queryParams]="{ machine: m.id }">Configure</kj-button>
                      } @else {
                        <span class="mc-off">Run <code class="cw-code">orrery node up</code> on it to bring it back.</span>
                      }
                    </div>
                  </article>
                }
              </div>
            }

            <section class="cw-card table-card" aria-label="Sessions">
              <div class="tc-head">
                <span class="eyebrow small">Sessions</span>
                <span class="cw-count mono">{{ store.sessions().length }}</span>
                <span class="tc-note">Open in lists every screen attached right now</span>
              </div>
              <div class="tc-row tc-cols">
                <span>Session</span><span>Repo · branch</span><span>Runs on</span><span>Agent</span><span>State</span><span>Open in</span><span class="r">Last</span>
              </div>
              @for (x of store.sessions(); track x.key) {
                <a class="tc-row tc-item" [routerLink]="['/sessions', x.machine, x.id]">
                  <span class="tc-id"><cw-dot [state]="x.state" />{{ x.id }}</span>
                  <span class="mono trunc">{{ x.repo }}{{ x.branch ? ' · ' + x.branch : '' }}</span>
                  <span class="tc-on trunc">{{ x.machineName }}@if (x.onInstance) {<span class="inst">instance</span>}</span>
                  <span class="mono">{{ x.agent }}</span>
                  <span class="st" [attr.data-state]="x.state">{{ x.label }}</span>
                  <span class="dim trunc">{{ x.openIn.length ? x.openIn.join(' · ') : '—' }}</span>
                  <span class="r mono faint">{{ x.last }}</span>
                </a>
              } @empty {
                <div class="tc-empty">No sessions yet. Start one with <b>New session</b>, or run <code class="cw-code">orrery</code> on a machine.</div>
              }
            </section>
          }
        }
      </div>

      @if (sel(); as m) {
        <aside class="cw-detail" aria-label="Machine details">
          <div class="d-head">
            <cw-dot [state]="m.presence" />
            <b>{{ m.name }}</b>
            @if (m.isInstance) { <span class="cw-chip">instance</span> }
            <span class="mc-state" [attr.data-state]="m.presence">{{ m.stateLabel }}</span>
            <kj-button class="d-close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close" routerLink="/machines"><i kjIcon="x" class="ico-14"></i></kj-button>
          </div>
          @if (m.isInstance) {
            <div class="d-price">
              <span class="big-price mono">{{ m.price }}</span>
              <span>{{ m.priceDetail }} · billed monthly</span>
            </div>
          }
          <div class="cw-kv d-kv">
            <span class="k">System</span><span class="v trunc">{{ m.os }}</span>
            <span class="k">Where</span><span class="v trunc">{{ m.where }}</span>
            <span class="k">Size</span><span class="v trunc">{{ m.size }}</span>
            <span class="k">Location</span><span class="v trunc">{{ m.location }}</span>
            <span class="k">Seen</span><span class="v trunc">{{ m.seen }}</span>
            <span class="k">Uptime</span><span class="v mono trunc">{{ m.uptime }}</span>
            <span class="k">Latency</span><span class="v mono trunc">{{ m.latency }}</span>
            <span class="k">Node</span><span class="v mono trunc">orrery {{ m.node }}</span>
            <span class="k">Providers</span><span class="v trunc">{{ m.providers }}</span>
            <span class="k">Repos</span><span class="v mono trunc">{{ m.repoList }}</span>
            <span class="k">Extensions</span><span class="v mono trunc" [title]="extLine(m)">{{ extLine(m) }}</span>
          </div>
          <div class="d-section">
            <span class="eyebrow small">Sessions on this machine</span>
            @for (x of selSessions(); track x.key) {
              <a class="d-session" [routerLink]="['/sessions', x.machine, x.id]">
                <cw-dot [state]="x.state" />
                <span class="w500">{{ x.id }}</span>
                <span class="mono faint small">{{ x.repo }}</span>
                <span class="st push" [attr.data-state]="x.state">{{ x.label }}</span>
                <i kjIcon="chevron-right" class="ico-13 faint"></i>
              </a>
              @if (x.metrics || x.usage) {
                <span class="d-session-metrics mono faint" [attr.title]="x.usage || null">{{ x.metrics }}{{ x.metrics && x.usage ? ' · ' : '' }}{{ x.usage }}</span>
              }
              @if (x.state === 'running' || x.state === 'waiting') {
                <kj-button kjVariant="ghost" class="start d-stop" [kjAriaLabel]="'Stop ' + x.id" [kjLoading]="busy()" (click)="stop(m, x.id)"><i kjIcon="stop" class="ico-13"></i>Stop {{ x.id }}</kj-button>
              }
            } @empty {
              <span class="muted">No sessions yet.</span>
            }
            @if (m.presence !== 'offline') {
              <kj-button kjVariant="outline" class="full" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })"><i kjIcon="plus" class="ico-13"></i>New session here</kj-button>
            }
          </div>
          <div class="d-section">
            <span class="eyebrow small">Machine</span>
            <kj-button kjVariant="ghost" class="start" [routerLink]="['/extensions']" [queryParams]="{ machine: m.id }"><i kjIcon="layers" class="ico-13"></i>Extensions, agents &amp; providers</kj-button>
            @if (m.presence !== 'offline') {
              <kj-button kjVariant="ghost" class="start" [kjLoading]="busy()" (click)="restart(m, false)"><i kjIcon="relay" class="ico-13"></i>{{ m.restarting ? 'Restart asked · waiting for the node' : 'Restart orrery node' }}</kj-button>
            }
            @if (m.isInstance) {
              @if (m.presence === 'offline' && m.instanceState === 'ready') {
                <kj-button kjVariant="ghost" class="start" [kjLoading]="busy()" (click)="restart(m, true)"><i kjIcon="commit" class="ico-13"></i>Reboot the server</kj-button>
              }
              <div class="d-ssh" aria-label="SSH access">
                <span class="small muted">SSH · port 22 {{ sshOpen(m) ? 'open to the keys below' : 'shut' }}</span>
                @for (k of store.sshKeys(); track k.id) {
                  <label><kj-checkbox size="sm" [checked]="sshOn(m, k.id)" (checkedChange)="toggleSsh(m, k.id, $event)" /><span class="trunc">{{ k.name }}</span><span class="mono faint small trunc">{{ k.fingerprint }}</span></label>
                } @empty {
                  <kj-button kjVariant="ghost" class="start" routerLink="/settings" fragment="ssh"><i kjIcon="key" class="ico-13"></i>SSH access · add your key</kj-button>
                }
              </div>
              @if (m.instanceState === 'off') {
                <kj-button kjVariant="ghost" class="start" [kjLoading]="busy()" (click)="powerOn(m)"><i kjIcon="play" class="ico-13"></i>Power on</kj-button>
              } @else {
                <kj-button kjVariant="ghost" class="start" [kjLoading]="busy()" (click)="powerOff(m)"><i kjIcon="stop" class="ico-13"></i>Power off · disk kept</kj-button>
              }
              <kj-confirm-popup [kjDestructive]="true" (kjConfirmed)="destroy(m)">
                <kj-confirm-popup-trigger #delTrig="kjConfirmPopupTrigger">
                  <kj-button kjVariant="danger-soft" class="start full"><i kjIcon="x" class="ico-13"></i>Destroy instance · stops billing</kj-button>
                </kj-confirm-popup-trigger>
                <kj-confirm-popup-content [kjFor]="delTrig">
                  <kj-confirm-popup-message>Destroy {{ m.name }}? Its server, disk and sessions are deleted and billing stops. This cannot be undone.</kj-confirm-popup-message>
                  <kj-confirm-popup-actions>
                    <kj-confirm-popup-cancel>Keep it</kj-confirm-popup-cancel>
                    <kj-confirm-popup-action>Destroy</kj-confirm-popup-action>
                  </kj-confirm-popup-actions>
                </kj-confirm-popup-content>
              </kj-confirm-popup>
            }
          </div>
        </aside>
      }
    </div>
    }

    <ng-template #failedTpl>
      <kj-alert class="load-error" kjVariant="error" kjSize="sm" kjAlertRole="alert">
        <kj-alert-title>Could not load your machines.</kj-alert-title>
        <kj-alert-description>{{ store.error() }}</kj-alert-description>
        <kj-alert-actions><kj-button kjVariant="outline" (click)="store.refresh()">Try again</kj-button></kj-alert-actions>
      </kj-alert>
    </ng-template>
  `,
})
export class MachinesPage {
  /** The route's `:id`, when a machine is selected. */
  readonly id = input<string | undefined>(undefined);

  protected readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  protected readonly layout = inject(LayoutService);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  protected readonly busy = signal(false);

  protected readonly selected = computed(() => this.id() ?? null);
  protected readonly sel = computed(() => this.store.machines().find((m) => m.id === this.selected()) ?? null);
  protected readonly selSessions = computed(() => this.store.sessions().filter((s) => s.machine === this.selected()));

  constructor() {
    effect(() => {
      const m = this.sel();
      this.ui.crumbs.set(m ? ["Machines", m.name] : ["Machines"]);
    });
    void this.store.refreshSshKeys().catch(() => undefined);
  }

  /** `git 1.4.0 · web-search 0.3.1 (off)`, from the node's report. */
  protected extLine(m: MachineView): string {
    if (m.extensions.length === 0) return "not reported yet";
    return m.extensions.map((e) => `${e.id}${e.version ? " " + e.version : ""}${e.enabled ? "" : " (off)"}`).join(" · ");
  }

  private inst(m: MachineView): Instance | null {
    return this.store.instances().find((i) => i.id === m.instanceId) ?? null;
  }

  protected sshOn(m: MachineView, key: string): boolean {
    return (this.inst(m)?.ssh_keys ?? []).some((k) => k.id === key);
  }

  protected sshOpen(m: MachineView): boolean {
    return (this.inst(m)?.ssh_keys ?? []).length > 0;
  }

  protected async toggleSsh(m: MachineView, key: string, on: boolean): Promise<void> {
    const cur = (this.inst(m)?.ssh_keys ?? []).map((k) => k.id).filter((k) => k !== key);
    const next = on ? [...cur, key] : cur;
    await this.act(async () => {
      const r = await this.api.setInstanceSshKeys(m.instanceId!, next);
      this.toasts.ok(r.port_22 === "open" ? `${m.name}: port 22 open to ${r.ssh_keys.length} ${r.ssh_keys.length === 1 ? "key" : "keys"}` : `${m.name}: SSH shut`);
    });
  }

  protected async stop(m: MachineView, session: string): Promise<void> {
    await this.act(async () => {
      const r = await this.api.stopSession(m.id, session);
      this.toasts.ok(r.state === "cancelled" ? `${session} cancelled before it started` : `${session} stopping on ${m.name}`);
      await this.store.refreshSessions();
    });
  }

  protected async restart(m: MachineView, hard: boolean): Promise<void> {
    await this.act(async () => {
      const r = await this.api.restartMachine(m.id, hard);
      this.toasts.ok(
        hard ? `${m.name}: the server is rebooting` : r.woken ? `${m.name}: orrery node is restarting` : `${m.name}: restart queued · the node picks it up at its next heartbeat`,
      );
    });
  }

  protected async powerOff(m: MachineView): Promise<void> {
    if (!m.instanceId) return;
    await this.act(async () => {
      await this.api.powerOff(m.instanceId!);
      this.toasts.ok(`${m.name} powering off · its disk and sessions are kept; billing continues until destroyed`);
    });
  }

  protected async powerOn(m: MachineView): Promise<void> {
    if (!m.instanceId) return;
    await this.act(async () => {
      await this.api.powerOn(m.instanceId!);
      this.toasts.ok(`${m.name} powering on`);
    });
  }

  protected async destroy(m: MachineView): Promise<void> {
    if (!m.instanceId) return;
    await this.act(async () => {
      await this.api.destroyInstance(m.instanceId!);
      this.toasts.ok(`${m.name} destroyed · billing stopped`);
      await this.router.navigate(["/machines"]);
    });
  }

  private async act(fn: () => Promise<void>): Promise<void> {
    this.busy.set(true);
    try {
      await fn();
      await this.store.refreshMachines();
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }
}
