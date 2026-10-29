import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal } from "@angular/core";
import { NgTemplateOutlet } from "@angular/common";
import { Router, RouterLink } from "@angular/router";
import {
  KjButtonComponent,
  KjCheckboxComponent,
  KjConfirmPopupActionComponent,
  KjConfirmPopupActionsComponent,
  KjConfirmPopupCancelComponent,
  KjConfirmPopupComponent,
  KjConfirmPopupContentComponent,
  KjConfirmPopupMessageComponent,
  KjConfirmPopupTriggerComponent,
} from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { OrrBadgeComponent, OrrDotComponent, OrrIconComponent, OrrSkeletonComponent } from "@orrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import type { Instance } from "../api/types";
import { overridesOf } from "../lib/config";
import { dotPulses, orrDot, type MachineView } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { ConfigHistoryComponent } from "../ui/config-history.component";

/** One host and its machines, as the Machines page draws it. */
export interface HostGroup {
  id: string;
  kind: "computer" | "instance";
  name: string;
  instanceId: string | null | undefined;
  power: "on" | "off" | undefined;
  machines: MachineView[];
}

/**
 * Machines (design/CloudApp-01, -02): the needs-you banner, one card per
 * machine (computers and instances together, decision 0005), every session
 * in one table, and the selected machine's detail panel.
 */
@Component({
  selector: "cw-machines-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrSkeletonComponent, OrrBadgeComponent, OrrIconComponent, OrrDotComponent, 
    NgTemplateOutlet,
    RouterLink,
    ConfigHistoryComponent,
    KjInput,
    KjButtonComponent,
    KjCheckboxComponent,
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
          <div class="o-item o-item--tap p-row"><span class="muted">Size</span><span class="push ink2">{{ m.size }}</span></div>
          @if (m.isInstance) { <div class="o-item o-item--tap p-row"><span class="muted">Price</span><span class="push mono accent">{{ m.price }}</span></div> }
          @if (m.uptime && m.uptime !== '—') {
            <div class="o-item o-item--tap p-row"><span class="muted">Up</span><span class="push mono small ink2">{{ m.uptime }}</span></div>
            <div class="o-item o-item--tap p-row"><span class="muted">Latency</span><span class="push mono small ink2">{{ m.latency }}</span></div>
          } @else {
            <div class="o-item o-item--tap p-row"><span class="muted">Seen</span><span class="push ink2">{{ m.seen }}</span></div>
          }
          <div class="o-item o-item--tap p-row"><span class="muted">Node</span><span class="push mono small ink2">orrery {{ m.node }}</span></div>
          <div class="o-item o-item--tap p-row"><span class="muted">Providers</span><span class="push ink2 trunc">{{ m.providers }}</span></div>
          <div class="o-item o-item--tap p-row"><span class="muted">Repos</span><span class="push mono small ink2 trunc">{{ m.repoList }}</span></div>
          <div class="p-eyebrow">Config history</div>
          <div class="p-pad" aria-label="Config history"><cw-config-history [machine]="m.id" /></div>
          <div class="p-eyebrow">Sessions</div>
          @for (x of selSessions(); track x.key) {
            <a class="o-item o-item--tap s-row" [routerLink]="['/sessions', x.machine, x.id]">
              <orr-dot [state]="dot(x.state)" [pulse]="pulses(x.state)" />
              <span class="s-text"><span class="s-top"><b class="w500">{{ x.id }}</b><span class="st small" [attr.data-state]="x.state">{{ x.label }}</span></span>
                <span class="s-prev">{{ x.title }}</span><span class="mono small faint">{{ x.repo }} · {{ x.agent }}</span></span>
              <span class="mono small faint">{{ x.last }}</span><orr-icon name="chevron-right" size="md" color="var(--ink-4)" />
            </a>
          } @empty {
            <p class="p-empty">No sessions on this machine.</p>
          }
          @if (m.presence !== 'offline') {
            <div class="p-pad"><button type="button" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })" class="o-btn o-btn--outline o-btn--tap o-btn--block">+ New session here</button></div>
          }
        } @else {
          <div class="p-eyebrow">Yours</div>
          @if (store.load() === 'failed') {
            <ng-container [ngTemplateOutlet]="failedTpl" />
          }
          @if (store.load() === 'loading' || store.load() === 'idle') {
            <div aria-busy="true" aria-label="Loading machines">
              @for (i of [1, 2, 3]; track i) { <div class="o-item o-item--tap s-row m-row skel-row"><orr-skeleton [lines]="2" /></div> }
            </div>
          }
          @for (m of store.machines(); track m.id) {
            <a class="o-item o-item--tap s-row m-row" [routerLink]="['/machines', m.id]">
              <orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" />
              <span class="s-text">
                <span class="s-top"><b class="w500" [class.muted]="m.presence === 'offline'">{{ m.name }}</b>@if (m.isInstance) { <orr-badge tone="accent">instance</orr-badge> }</span>
                <span class="s-prev">{{ m.isInstance ? m.size.split(' · ')[0] + ' · ' + m.price : m.os }} · {{ m.presence === 'offline' ? m.seen : m.sessions + (m.sessions === 1 ? ' session' : ' sessions') }}</span>
              </span>
              <span class="mc-state small" [attr.data-state]="m.presence">{{ m.stateLabel }}</span>
              <orr-icon name="chevron-right" size="md" color="var(--ink-4)" />
            </a>
          } @empty {
            @if (store.load() === 'ready') {
              <p class="p-note">No machines yet. Add one in Orrery Cloud on the web, or run <code>orrery node join</code> on it.</p>
            }
          }
          <p class="p-note">Instances are billed monthly. Creating one, and editing extensions or providers, happens in Orrery Cloud on the web.</p>
        }
      </div>
    } @else {
    <div class="page-head">
      <div class="head-text">
        <h1>Machines</h1>
        <p>Your computers and your instances, one list. Every one runs the same <code>orrery node</code>.</p>
      </div>
      <div class="head-actions">
        <kj-button kjVariant="outline" routerLink="/add" fragment="connect"><orr-icon name="link" size="sm" />Connect a computer</kj-button>
        <kj-button kjVariant="default" routerLink="/add" fragment="instance"><orr-icon name="cloud" size="sm" />Create an instance</kj-button>
      </div>
    </div>

    <div class="split">
      <div class="cw-scroll content-col">
        @switch (store.load()) {
          @case ("loading") {
            <div class="card-grid" aria-busy="true" aria-label="Loading machines">
              @for (i of [1, 2, 3]; track i) {
                <div class="cw-card machine-card skel-card">
                  <orr-skeleton w="60%" />
                  <orr-skeleton [lines]="5" />
                  <orr-skeleton w="45%" />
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
                <orr-dot state="waiting" pulse />
                <span class="eyebrow attn">Needs you</span>
                <span class="nb-text"><b>{{ s.id }}</b> on {{ s.machineName }} is waiting for your answer</span>
                <span class="nb-also">also on your phone and in the ADE</span>
                <span class="o-btn o-btn--default">Review</span>
              </a>
            }

            @if (store.machines().length === 0) {
              <div class="empty-line">
                <span>No machines yet. Connect a computer you own, or create an instance we run for you.</span>
                <kj-button kjVariant="default" routerLink="/add">Add a machine</kj-button>
              </div>
            } @else {
              @for (g of groups(); track g.id) {
                <section class="host-group" [attr.data-host]="g.name" [attr.aria-label]="'Host ' + g.name">
                  <header class="host-head">
                    <orr-icon [name]="g.kind === 'instance' ? 'cloud' : 'monitor'" size="sm" />
                    <b>{{ g.name }}</b>
                    <orr-badge>{{ g.kind === 'instance' ? 'instance' : 'computer' }}</orr-badge>
                    <span class="muted small">{{ g.machines.length }} {{ g.machines.length === 1 ? 'machine' : 'machines' }}</span>
                    @if (g.kind === 'instance' && g.instanceId) {
                      <span class="kj-push row-gap">
                        @if (adding() !== g.id) {
                          <kj-button kjVariant="outline" kjSize="sm" (click)="startAdd(g.id)"><orr-icon name="plus" size="sm" />Add a machine</kj-button>
                        }
                        @if (g.power === 'off') {
                          <kj-button kjVariant="ghost" kjSize="sm" [kjLoading]="busy()" (click)="powerOn(g.instanceId, g.name, names(g.machines))"><orr-icon name="play" size="sm" />Power on · starts {{ names(g.machines) }}</kj-button>
                        } @else {
                          <kj-button kjVariant="ghost" kjSize="sm" [kjLoading]="busy()" (click)="powerOff(g.instanceId, g.name, names(g.machines))"><orr-icon name="stop" size="sm" />Power off · stops {{ names(g.machines) }}</kj-button>
                        }
                      </span>
                    }
                  </header>
                  @if (adding() === g.id && g.instanceId) {
                    <div class="host-add row-gap">
                      <label class="sr-only" for="new-machine-name">Machine name</label>
                      <input kjInput id="new-machine-name" class="o-input" autocomplete="off" spellcheck="false" placeholder="name, e.g. work" [value]="newName()" (input)="newName.set($any($event.target).value)" (keydown.enter)="addMachine(g.instanceId, g.name)" />
                      <kj-button kjVariant="default" [kjDisabled]="!newName().trim()" [kjLoading]="busy()" (click)="addMachine(g.instanceId, g.name)">Add</kj-button>
                      <kj-button kjVariant="ghost" (click)="adding.set(null)">Cancel</kj-button>
                    </div>
                  }
                  <div class="card-grid">
                    @for (m of g.machines; track m.id) {
                      <article class="cw-card machine-card" [class.selected]="m.id === selected()">
                        <a class="mc-name" [routerLink]="m.id === selected() ? ['/machines'] : ['/machines', m.id]" [class.offline]="m.presence === 'offline'">
                          <orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" />
                          <span>{{ m.name }}</span>
                          @if (m.isInstance) { <orr-badge>instance</orr-badge> }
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
                            <kj-button kjVariant="outline" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })"><orr-icon name="plus" size="sm" />New session</kj-button>
                            <kj-button kjVariant="ghost" [routerLink]="['/extensions']" [queryParams]="{ machine: m.id }">Configure</kj-button>
                          } @else {
                            <span class="mc-off">Run <code>orrery node up</code> on it to bring it back.</span>
                          }
                        </div>
                      </article>
                    }
                  </div>
                </section>
              }
            }

            <section class="cw-card table-card" aria-label="Sessions">
              <div class="tc-head">
                <span class="eyebrow small">Sessions</span>
                <orr-badge>{{ store.sessions().length }}</orr-badge>
                <span class="tc-note">Open in lists every screen attached right now</span>
              </div>
              <div class="tc-row tc-cols">
                <span>Session</span><span>Repo · branch</span><span>Runs on</span><span>Agent</span><span>State</span><span>Open in</span><span class="r">Last</span>
              </div>
              @for (x of store.sessions(); track x.key) {
                <a class="tc-row tc-item" [routerLink]="['/sessions', x.machine, x.id]">
                  <span class="tc-id"><orr-dot [state]="dot(x.state)" [pulse]="pulses(x.state)" /><span class="trunc" [title]="x.id">{{ x.id }}</span></span>
                  <span class="mono trunc">{{ x.repo }}{{ x.branch ? ' · ' + x.branch : '' }}</span>
                  <span class="tc-on trunc">{{ x.machineName }}@if (x.onInstance) {<span class="inst">instance</span>}</span>
                  <span class="mono">{{ x.agent }}</span>
                  <span class="st trunc" [attr.data-state]="x.state" [title]="x.label">{{ x.label }}</span>
                  <span class="dim trunc">{{ x.openIn.length ? x.openIn.join(' · ') : '—' }}</span>
                  <span class="r mono faint">{{ x.last }}</span>
                </a>
              } @empty {
                <div class="tc-empty">No sessions yet. Start one with <b>New session</b>, or run <code>orrery</code> on a machine.</div>
              }
            </section>
          }
        }
      </div>

      @if (sel(); as m) {
        <aside class="cw-detail" aria-label="Machine details">
          <div class="d-head">
            <orr-dot [state]="dot(m.presence)" [pulse]="pulses(m.presence)" />
            <b>{{ m.name }}</b>
            @if (m.isInstance) { <orr-badge>instance</orr-badge> }
            <span class="mc-state" [attr.data-state]="m.presence">{{ m.stateLabel }}</span>
            <kj-button class="kj-push" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close" routerLink="/machines"><orr-icon name="x" size="sm" /></kj-button>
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
          @if (selOverrides().length) {
            <div class="d-section" aria-label="Overridden here">
              <span class="eyebrow small">Its own config.toml wins</span>
              @for (o of selOverrides(); track o.key) {
                <p class="o-banner o-banner--attn override-note" role="note"><orr-icon name="alert" size="sm" /><span class="o-banner__body"><b>{{ o.machine }}</b> overrides <code>{{ o.key }}</code> locally — remove it there, or <code>orrery config unset {{ o.key }}</code></span></p>
              }
            </div>
          }
          <div class="d-section" aria-label="Config history">
            <span class="eyebrow small">Config history</span>
            <cw-config-history [machine]="m.id" />
          </div>
          <div class="d-section">
            <span class="eyebrow small">Sessions on this machine</span>
            @for (x of selSessions(); track x.key) {
              <a class="d-session" [routerLink]="['/sessions', x.machine, x.id]">
                <orr-dot [state]="dot(x.state)" [pulse]="pulses(x.state)" />
                <span class="w500">{{ x.id }}</span>
                <span class="mono faint small">{{ x.repo }}</span>
                <span class="st push" [attr.data-state]="x.state">{{ x.label }}</span>
                <orr-icon name="chevron-right" size="sm" color="var(--ink-4)" />
              </a>
              @if (x.metrics || x.usage) {
                <span class="d-session-metrics mono faint" [attr.title]="x.usage || null">{{ x.metrics }}{{ x.metrics && x.usage ? ' · ' : '' }}{{ x.usage }}</span>
              }
              @if (x.state === 'running' || x.state === 'waiting') {
                <kj-button kjVariant="ghost" class="start kj-full d-stop" [kjAriaLabel]="'Stop ' + x.id" [kjLoading]="busy()" (click)="stop(m, x.id)"><orr-icon name="stop" size="sm" />Stop {{ x.id }}</kj-button>
              }
            } @empty {
              <span class="muted">No sessions yet.</span>
            }
            @if (m.presence !== 'offline') {
              <kj-button kjVariant="outline" class="kj-full" (click)="ui.openNewSession({ machine: m.id, repo: m.repos[0] })"><orr-icon name="plus" size="sm" />New session here</kj-button>
            }
          </div>
          <div class="d-section">
            <span class="eyebrow small">Machine</span>
            <kj-button kjVariant="ghost" class="start kj-full" [routerLink]="['/extensions']" [queryParams]="{ machine: m.id }"><orr-icon name="layers" size="sm" />Extensions, agents &amp; providers</kj-button>
            @if (m.presence !== 'offline') {
              <kj-button kjVariant="ghost" class="start kj-full" [kjLoading]="busy()" (click)="restart(m, false)"><orr-icon name="relay" size="sm" />{{ m.restarting ? 'Restart asked · waiting for the node' : 'Restart orrery node' }}</kj-button>
            }
            @if (m.isInstance) {
              @if (m.presence === 'offline' && m.instanceState === 'ready') {
                <kj-button kjVariant="ghost" class="start kj-full" [kjLoading]="busy()" (click)="restart(m, true)"><orr-icon name="commit" size="sm" />Reboot the server</kj-button>
              }
              <div class="d-ssh" aria-label="SSH access">
                <span class="small muted">SSH · port 22 {{ sshOpen(m) ? 'open to the keys below' : 'shut' }}</span>
                @for (k of store.sshKeys(); track k.id) {
                  <label><kj-checkbox size="sm" [checked]="sshOn(m, k.id)" (checkedChange)="toggleSsh(m, k.id, $event)" /><span class="trunc">{{ k.name }}</span><span class="mono faint small trunc">{{ k.fingerprint }}</span></label>
                } @empty {
                  <kj-button kjVariant="ghost" class="start kj-full" routerLink="/settings" fragment="ssh"><orr-icon name="key" size="sm" />SSH access · add your key</kj-button>
                }
              </div>
              @if (m.instanceState === 'off') {
                <kj-button kjVariant="ghost" class="start kj-full" [kjLoading]="busy()" (click)="powerOn(m.instanceId!, m.name, siblings(m))"><orr-icon name="play" size="sm" />Power on · starts {{ siblings(m) }}</kj-button>
              } @else {
                <kj-button kjVariant="ghost" class="start kj-full" [kjLoading]="busy()" (click)="powerOff(m.instanceId!, m.name, siblings(m))"><orr-icon name="stop" size="sm" />Power off · stops {{ siblings(m) }} · disk kept</kj-button>
              }
              <div class="d-cap" aria-label="Limit">
                <span class="small muted">Limit · optional, shared with the instance's other machines when unset</span>
                <div class="row-gap">
                  <input kjInput class="o-input" type="number" min="1" aria-label="CPU cores" placeholder="cpu" [value]="capCpu()" (input)="capCpu.set($any($event.target).value)" />
                  <input kjInput class="o-input" type="number" min="64" aria-label="Memory in MB" placeholder="memory MB" [value]="capMem()" (input)="capMem.set($any($event.target).value)" />
                  <kj-button kjVariant="outline" kjSize="sm" [kjLoading]="busy()" [kjDisabled]="!capCpu() && !capMem()" (click)="saveCap(m)">Set limit</kj-button>
                </div>
              </div>
              @if (canRemove(m)) {
                <kj-confirm-popup [kjDestructive]="true" (kjConfirmed)="remove(m)">
                  <kj-confirm-popup-trigger #rmTrig="kjConfirmPopupTrigger">
                    <kj-button kjVariant="danger-soft" class="start kj-full"><orr-icon name="x" size="sm" />Remove {{ m.name }}</kj-button>
                  </kj-confirm-popup-trigger>
                  <kj-confirm-popup-content [kjFor]="rmTrig">
                    <kj-confirm-popup-message>Remove {{ m.name }}? {{ removeNote(m) }}</kj-confirm-popup-message>
                    <kj-confirm-popup-actions>
                      <kj-confirm-popup-cancel>Keep it</kj-confirm-popup-cancel>
                      <kj-confirm-popup-action>Remove</kj-confirm-popup-action>
                    </kj-confirm-popup-actions>
                  </kj-confirm-popup-content>
                </kj-confirm-popup>
              }
              <kj-confirm-popup [kjDestructive]="true" (kjConfirmed)="destroy(m)">
                <kj-confirm-popup-trigger #delTrig="kjConfirmPopupTrigger">
                  <kj-button kjVariant="danger-soft" class="start kj-full"><orr-icon name="x" size="sm" />Destroy instance · stops billing</kj-button>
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
      <div class="o-banner o-banner--error load-error" role="alert"><orr-icon name="alert" size="sm" /><div class="o-banner__body"><b>Could not load your machines.</b> {{ store.error() }}</div><kj-button kjVariant="outline" (click)="store.refresh()">Try again</kj-button></div>
    </ng-template>
  `,
})
export class MachinesPage {
  protected readonly dot = orrDot;
  protected readonly pulses = dotPulses;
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
  /** Delivered keys this machine's own file keeps over Orrery Cloud's (decision 0007 §4). */
  protected readonly selOverrides = computed(() => {
    const id = this.selected();
    return id ? overridesOf(this.store.machinesRaw(), id, () => true, this.store.changes()) : [];
  });

  /** Host groups (`GET /hosts`); a server without the route, or a machine it doesn't list, gets a group of its own. */
  protected readonly groups = computed<HostGroup[]>(() => {
    const views = new Map(this.store.machines().map((m) => [m.id, m]));
    const seen = new Set<string>();
    const out: HostGroup[] = [];
    for (const h of this.store.hosts()) {
      const ms = h.machines.map((x) => views.get(x.id)).filter((x): x is MachineView => !!x);
      ms.forEach((m) => seen.add(m.id));
      if (ms.length) out.push({ id: h.id, kind: h.kind, name: h.name, instanceId: h.instance_id ?? ms[0]!.instanceId, power: h.power, machines: ms });
    }
    for (const m of views.values()) {
      if (seen.has(m.id)) continue;
      const group = m.instanceId ? out.find((g) => g.instanceId === m.instanceId) : undefined;
      if (group) group.machines.push(m);
      else out.push({ id: "m:" + m.id, kind: m.isInstance ? "instance" : "computer", name: m.name, instanceId: m.instanceId, power: m.isInstance ? (m.instanceState === "off" ? "off" : "on") : undefined, machines: [m] });
    }
    return out;
  });
  protected readonly adding = signal<string | null>(null);
  protected readonly newName = signal("");
  protected readonly capCpu = signal("");
  protected readonly capMem = signal("");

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

  protected names(ms: readonly MachineView[]): string {
    return ms.map((x) => x.name).join(", ");
  }

  /** Every machine on this one's instance, by name: what its power controls stop. */
  protected siblings(m: MachineView): string {
    return this.names(this.store.machines().filter((x) => m.instanceId && x.instanceId === m.instanceId));
  }

  /** Not the instance's first machine (its `default`): the server refuses to remove that one. */
  protected canRemove(m: MachineView): boolean {
    const on = this.store.machines().filter((x) => m.instanceId && x.instanceId === m.instanceId);
    if (on.length < 2) return false;
    const first = [...on].sort((a, b) => this.created(a) - this.created(b))[0];
    return first?.id !== m.id;
  }

  private created(m: MachineView): number {
    return this.store.machinesRaw().find((x) => x.id === m.id)?.created_at ?? 0;
  }

  protected removeNote(m: MachineView): string {
    const ss = this.store.sessions().filter((s) => s.machine === m.id).map((s) => s.id);
    return ss.length ? `Its sessions (${ss.join(", ")}) are removed with it.` : "It has no sessions.";
  }

  protected startAdd(host: string): void {
    this.newName.set("");
    this.adding.set(host);
  }

  protected async addMachine(instance: string, host: string): Promise<void> {
    const name = this.newName().trim();
    if (!name) return;
    await this.act(async () => {
      await this.api.addInstanceMachine(instance, name);
      this.adding.set(null);
      this.toasts.ok(`Adding ${name} to ${host} · its node starts in a moment`);
    });
  }

  protected async remove(m: MachineView): Promise<void> {
    await this.act(async () => {
      await this.api.removeMachine(m.id);
      this.toasts.ok(`${m.name} is being removed`);
      await this.router.navigate(["/machines"]);
    });
  }

  protected async saveCap(m: MachineView): Promise<void> {
    const cpu = Number(this.capCpu());
    const mem = Number(this.capMem());
    await this.act(async () => {
      await this.api.putMachineLimits(m.id, { ...(cpu > 0 ? { cpu } : {}), ...(mem > 0 ? { memory_mb: mem } : {}) });
      this.toasts.ok(`${m.name}: limit set`);
    });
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

  protected async powerOff(instance: string, host: string, machines: string): Promise<void> {
    await this.act(async () => {
      const r = await this.api.powerOff(instance);
      this.toasts.ok(`${host} powering off · ${r.machines?.join(", ") ?? machines} stop; the disk and sessions are kept, billing continues until destroyed`);
    });
  }

  protected async powerOn(instance: string, host: string, machines: string): Promise<void> {
    await this.act(async () => {
      const r = await this.api.powerOn(instance);
      this.toasts.ok(`${host} powering on · ${r.machines?.join(", ") ?? machines} start`);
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
