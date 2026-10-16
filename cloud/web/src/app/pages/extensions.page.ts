import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { Router, RouterLink } from "@angular/router";
import {
  KjButtonComponent,
  KjOptionComponent,
  KjPasswordInputComponent,
  KjSelectComponent,
  KjTabComponent,
  KjTabListComponent,
  KjTabsComponent,
  KjToggleComponent,
} from "@kouji-ui/components";
import { KjInput, KjTooltipContent, KjTooltipTrigger } from "@kouji-ui/core";
import { OrrBadgeComponent, OrrDiffComponent, OrrIconComponent, OrrSegComponent, OrrSettingGroupComponent, OrrSettingRowComponent, OrrSkeletonComponent, OrrToolBadgeComponent, type SegOption } from "@orrery/ui";

import { CloudApi, errorText } from "../api/cloud-api";
import type { ConfigKey, ConfigLayer, NodeCommand } from "../api/types";
import { EXTENSION_NOTES, PERMISSIONS, PROVIDERS, REASONING_LEVELS, type PermissionValue, type ProviderDef } from "../lib/catalog";
import { type AgentDef, agents, extensionStates, keyMap, merged, mergedInventory, overridesOf, pendingLocal, permission, providerStatus } from "../lib/config";
import { defaultsDiff, defaultsRemovals, defaultsWrites, extensionKeyLine, type KeyChange, pendingChanges, pendingDiff, pendingLabel, pendingWrites } from "../lib/pending";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";

/** The selector's value for the user layer (every machine). */
export const USER_LAYER = "__user__";

type Tab = "extensions" | "agents" | "providers" | "permissions";
const TABS: { id: Tab; label: string }[] = [
  { id: "extensions", label: "Extensions" },
  { id: "agents", label: "Agents" },
  { id: "providers", label: "Providers" },
  { id: "permissions", label: "Permissions" },
];

/**
 * Extensions & agents (design/CloudApp-07…10). What runs on a machine, and
 * every control names the `config.toml` key it writes (harness decision
 * 0003; design/Cloud-01 "Every control names its key"). Providers set here go
 * into the user layer and are synced to every machine (decision 0007), or into
 * one machine's layer.
 */
@Component({
  selector: "cw-extensions-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrBadgeComponent, OrrDiffComponent, OrrSegComponent, OrrSettingGroupComponent, OrrSettingRowComponent, OrrSkeletonComponent, OrrIconComponent, OrrToolBadgeComponent, 
    KjButtonComponent,
    RouterLink,
    KjInput,
    KjTooltipContent,
    KjTooltipTrigger,
    KjPasswordInputComponent,
    KjSelectComponent,
    KjOptionComponent,
    KjTabsComponent,
    KjTabListComponent,
    KjTabComponent,
    KjToggleComponent,
  ],
  host: { class: "page" },
  template: `
    <div class="page-head">
      <div class="head-text">
        <h1>Extensions &amp; agents</h1>
        <p>What runs on a machine. Every change writes that machine's <code>~/.orrery/config.toml</code>; editing it by hand does the same.</p>
      </div>
      <div class="head-actions">
        <div class="machine-select">
          <kj-select aria-label="Machine" [value]="target()" (valueChange)="pickTarget($any($event))">
            @for (m of store.machines(); track m.id) {
              <kj-option [value]="m.id" [kjLabel]="m.name">{{ m.name }}</kj-option>
            }
            <kj-option [value]="USER" kjLabel="User layer · every machine">User layer · every machine</kj-option>
          </kj-select>
        </div>
      </div>
    </div>

    <kj-tabs class="page-tabs" [value]="tab()" (valueChange)="pickTab($any($event))">
      <kj-tab-list aria-label="Sections">
        @for (t of tabs; track t.id) {
          <kj-tab [value]="t.id">{{ t.label }}</kj-tab>
        }
      </kj-tab-list>
    </kj-tabs>

    <div class="cw-scroll ext-body">
      <div class="ext-main">
        @if (!layerReady()) {
          <div class="cw-card list-card skel-list" aria-busy="true" aria-label="Loading the machine's configuration">
            @for (i of [1, 2, 3, 4]; track i) { <div class="ext-row"><orr-skeleton [lines]="3" /></div> }
          </div>
        } @else {
          @switch (tab()) {
            @case ("extensions") {
              <section class="cw-card list-card" aria-label="Extensions">
                <div class="lc-toolbar">
                  <input kjInput class="o-input search-field" aria-label="Search" placeholder="Search installed and available" [value]="extQuery()" (input)="extQuery.set($any($event.target).value)" />
                  @if (installOpen() && !installBlocked()) {
                    <kj-button kjVariant="default" (click)="openInstall()"><orr-icon name="plus" size="sm" />Install from a source</kj-button>
                  } @else {
                    <span class="install-tip" kjTooltipTrigger #installTip="kjTooltipTrigger">
                      <kj-button kjVariant="default" [kjDisabled]="!!installBlocked()" (click)="openInstall()"><orr-icon name="plus" size="sm" />Install from a source</kj-button>
                    </span>
                    <kj-tooltip-content [kjFor]="installTip" kjSide="bottom" kjAlign="end">Runs <code>orrery install &lt;source&gt;</code> on {{ targetName() }}; its output shows here.</kj-tooltip-content>
                  }
                </div>
                @if (installBlocked(); as why) {
                  <div class="install-why" role="note">{{ why }}</div>
                }
                @if (installOpen() && !installBlocked()) {
                  <div class="install-panel" role="group" aria-label="Install from a source">
                    <label class="o-label field-label" for="install-source">Source on {{ targetName() }} · a path, a git URL or a registry name</label>
                    <div class="row-gap wrap">
                      <input kjInput id="install-source" class="o-input o-input--mono install-source" placeholder="./my-ext · https://github.com/acme/ext.git · buildgraph" [value]="installSource()" [disabled]="installing()" (input)="installSource.set($any($event.target).value)" (keydown.enter)="install()" />
                      <kj-button kjVariant="default" [kjDisabled]="!installSource().trim()" [kjLoading]="installing()" (click)="install()">Install on {{ targetName() }}</kj-button>
                      <kj-button kjVariant="ghost" (click)="closeInstall()">{{ installing() ? 'Hide' : 'Cancel' }}</kj-button>
                    </div>
                    <span class="o-hint">Runs <code>orrery install &lt;source&gt;</code> on the machine. What it asks to do is denied until granted there.</span>
                    @if (installStatus(); as st) {
                      <div class="install-status" role="status" [attr.data-state]="st.state">{{ st.text }}</div>
                    }
                    @if (installLines().length) {
                      <div class="act-log mono install-log" role="log" aria-label="Install output">
                        @for (l of installLines(); track $index) { <p>{{ l }}</p> }
                      </div>
                    }
                    @if (installError(); as err) {
                      <div class="err-line install-error" role="alert">{{ err }}</div>
                    }
                  </div>
                }
                @for (e of extRows(); track e.id) {
                  <div class="ext-row" [class.changed]="e.changed">
                    <div class="ext-text">
                      <div class="ext-title"><b>{{ e.id }}</b><span class="mono faint">{{ e.ver }}</span>
                        @if (e.changed) { <orr-badge tone="accent">changed</orr-badge> }
                      </div>
                      <span class="muted">{{ e.desc }}</span>
                      <span class="mono faint">{{ e.keyLine }}</span>
                    </div>
                    <span class="onoff" [class.on]="e.on">{{ e.on ? 'on' : 'off' }}</span>
                    <kj-toggle appearance="switch" size="sm" [ariaLabel]="'Toggle ' + e.id" [pressed]="e.on" (pressedChange)="toggle(e.id, $event)" />
                  </div>
                } @empty {
                  @if (extQuery()) {
                    <div class="tc-empty">Nothing matches “{{ extQuery() }}”.</div>
                  } @else {
                    <div class="tc-empty">{{ target() === USER ? 'No machine has reported its extensions yet.' : targetName() + ' has not reported its extensions yet: its node sends them when it registers and with every heartbeat.' }} Install one with “Install from a source”, or on the machine with <code>orrery install &lt;source&gt;</code>.</div>
                  }
                }
              </section>
            }
            @case ("agents") {
              @for (p of localPending(); track p.machineId) {
                <p class="o-banner o-banner--attn lc-banner" role="note" [attr.data-machine]="p.machineId"><orr-icon name="alert" size="sm" /><span class="o-banner__body">{{ localLine(p) }}</span><kj-button kjVariant="outline" kjSize="sm" [routerLink]="['/machines', p.machineId]">Review</kj-button></p>
              }
              <orr-set-group class="agent-defaults" heading="Agent defaults">
                <orr-row label="Default provider" config="providers.default" hint="Used when a session starts without naming one. Each machine's own file can still override it.">
                  <kj-select aria-label="Default provider" placeholder="not set" [value]="defProvider() || null" (valueChange)="pickDefProvider($any($event))">
                    @for (p of providerChoices(); track p) {
                      <kj-option [value]="p" [kjLabel]="p">{{ p }}</kj-option>
                    }
                  </kj-select>
                </orr-row>
                @if (!defProvider()) {
                  <p class="o-hint def-unset">No default provider: sessions here have none until one is picked above or set on a machine. Saving a provider in Providers makes it the default.</p>
                } @else {
                <orr-row wide [label]="'Model · ' + defProvider()" [config]="'providers.' + defProvider() + '.model'" hint="Aliases track the provider's latest; full names pin a version. Free text.">
                  <input kjInput class="o-input o-input--mono def-model" aria-label="Default model" placeholder="model-id…" [value]="defModel()" (input)="defModelDraft.set($any($event.target).value)" />
                </orr-row>
                @if (hasReasoning()) {
                  <orr-row label="Reasoning effort" [config]="'providers.' + defProvider() + '.reasoning'" hint="How hard the model thinks before it answers. Default leaves it to the provider.">
                    <kj-select aria-label="Reasoning effort" [value]="defReasoning() || 'default'" (valueChange)="pickReasoning($any($event))">
                      @for (r of reasoningChoices; track r) {
                        <kj-option [value]="r" [kjLabel]="r">{{ r }}</kj-option>
                      }
                    </kj-select>
                  </orr-row>
                } @else {
                  <orr-row label="Reasoning effort" [config]="'providers.' + defProvider() + '.reasoning'" hint="This provider has no reasoning parameter: the key is accepted and ignored.">
                    <span class="mono faint">not for {{ defProvider() }}</span>
                  </orr-row>
                }
                }
                @for (o of defaultsOverrides(); track o.machineId + o.key) {
                  <p class="o-banner o-banner--attn override-note" role="note"><orr-icon name="alert" size="sm" /><span class="o-banner__body"><b>{{ o.machine }}</b> overrides <code>{{ o.key }}</code> locally — remove it there, or <code>orrery config unset {{ o.key }}</code></span></p>
                }
              </orr-set-group>
              <section class="agent-grid" aria-label="Agents">
                @for (a of agentList(); track a.name) {
                  <article class="cw-card agent-card">
                    <div class="ag-head"><orr-tool-badge tool="claude" [size]="14" /><b>{{ a.name }}</b><span class="mono muted push">{{ a.model ?? 'default model' }}</span></div>
                    <span class="ag-desc">{{ a.prompt ?? 'No prompt set.' }}</span>
                    <div class="ag-kv">
                      <span class="k">Tools</span><span class="mono v">{{ a.tools.length ? a.tools.join(' · ') : 'all tools' }}</span>
                      <span class="k">Key</span><span class="mono faint">[agents.{{ a.name }}]</span>
                    </div>
                    @if (editingAgent() === a.name) {
                      <div class="ag-edit">
                        <label class="o-label field-label" [attr.for]="'ag-model-' + a.name">Model · agents.{{ a.name }}.model</label>
                        <input kjInput class="o-input o-input--mono" [id]="'ag-model-' + a.name" [value]="agentModel()" (input)="agentModel.set($any($event.target).value)" placeholder="provider/model" />
                        <div class="row-gap">
                          <kj-button kjVariant="default" (click)="saveAgent(a)">Save to {{ targetName() }}</kj-button>
                          <kj-button kjVariant="ghost" (click)="editingAgent.set(null)">Cancel</kj-button>
                        </div>
                      </div>
                    } @else {
                      <div class="row-gap">
                        <kj-button kjVariant="outline" (click)="editAgent(a)">Edit</kj-button>
                        <kj-button kjVariant="ghost" (click)="duplicate(a)">Duplicate</kj-button>
                      </div>
                    }
                  </article>
                } @empty {
                  <div class="tc-empty">No agents on {{ targetName() }}. Add one by hand as <code>[agents.&lt;name&gt;]</code> in its <code>config.toml</code>.</div>
                }
              </section>
            }
            @case ("providers") {
              @for (p of localPending(); track p.machineId) {
                <p class="o-banner o-banner--attn lc-banner" role="note" [attr.data-machine]="p.machineId"><orr-icon name="alert" size="sm" /><span class="o-banner__body">{{ localLine(p) }}</span><kj-button kjVariant="outline" kjSize="sm" [routerLink]="['/machines', p.machineId]">Review</kj-button></p>
              }
              <section class="cw-card list-card" aria-label="Providers">
                <div class="prov-intro"><orr-icon name="key" size="sm" /><span>Set a provider once here and it is synced into <code>config.toml</code> on every machine you own ({{ syncedList() || 'none online' }}). Keys are stored encrypted and only ever sent to your machines, never through the relay.</span></div>
                @for (p of providerRows(); track p.def.id) {
                  <div class="prov" [attr.data-provider]="p.def.id">
                    <div class="prov-row">
                      <span class="pdot" [class.set]="!!p.where"></span>
                      <div class="ext-text">
                        <div class="ext-title"><b>{{ p.def.name }}</b><span class="mono faint">{{ p.def.models }}</span></div>
                        <span class="muted prov-status">{{ p.status }}</span>
                        <span class="mono faint prov-key">{{ p.keyLine }}</span>
                        @for (o of provOverrides(p.def.id); track o.machineId + o.key) {
                          <p class="o-banner o-banner--attn override-note" role="note"><orr-icon name="alert" size="sm" /><span class="o-banner__body"><b>{{ o.machine }}</b> overrides <code>{{ o.key }}</code> locally — remove it there, or <code>orrery config unset {{ o.key }}</code></span></p>
                        }
                      </div>
                      @if (p.where) {
                        <kj-button kjVariant="ghost" (click)="removeProvider(p.def, p.where)">Remove</kj-button>
                      }
                      <kj-button kjVariant="outline" (click)="editProvider(p.def)">Configure</kj-button>
                    </div>
                    @if (provEdit() === p.def.id) {
                      <div class="prov-edit">
                        <div class="two-col">
                          <div>
                            <label class="o-label field-label" [attr.for]="'pk-' + p.def.id">{{ p.def.auth }}</label>
                            @if (p.def.field === 'apiKey') {
                              <kj-password-input class="key-field" [id]="'pk-' + p.def.id" [kjPlaceholder]="p.def.placeholder" [(kjValue)]="provKey" [kjShowToggle]="false" kjAutocomplete="off" />
                            } @else {
                              <input kjInput class="o-input o-input--mono" [id]="'pk-' + p.def.id" [placeholder]="p.def.placeholder" [value]="provKey()" (input)="provKey.set($any($event.target).value)" />
                            }
                          </div>
                          <div>
                            <label class="o-label field-label" [attr.for]="'pm-' + p.def.id">Default model</label>
                            <input kjInput class="o-input o-input--mono" [id]="'pm-' + p.def.id" [value]="provModel()" (input)="provModel.set($any($event.target).value)" />
                          </div>
                        </div>
                        <div class="row-gap wrap">
                          <kj-button kjVariant="default" [kjDisabled]="!provKey().trim()" [kjLoading]="saving()" (click)="saveProvider(p.def, 'cloud')"><orr-icon name="cloud" size="sm" />Save in Orrery Cloud · sync to every machine</kj-button>
                          @if (target() !== USER) {
                            <kj-button kjVariant="outline" [kjDisabled]="!provKey().trim()" (click)="saveProvider(p.def, 'machine')">Save on {{ targetName() }} only</kj-button>
                          }
                          <kj-button kjVariant="ghost" (click)="provEdit.set('')">Cancel</kj-button>
                        </div>
                      </div>
                    }
                  </div>
                }
              </section>
            }
            @case ("permissions") {
              <section class="cw-card list-card" aria-label="Permissions">
                @for (p of permRows(); track p.id) {
                  <div class="perm-row">
                    <div class="ext-text">
                      <b>{{ p.label }}</b>
                      <span class="mono faint">{{ p.key }} = "{{ p.value }}"</span>
                    </div>
                    <orr-seg [label]="p.label" [options]="permOptions" [value]="p.value" (valueChange)="setPermission(p.key, $any($event))" />
                  </div>
                }
                <div class="perm-note">Changes leave a session by git, exactly as on your own computer: commit and push follow these keys. Ask sends a consent prompt to every screen with the session open; the first answer wins.</div>
              </section>
            }
          }
        }
      </div>

      @if (tab() === 'extensions' || tab() === 'agents') {
        <aside class="cw-card pending" aria-label="Pending change">
          @if (changes().length > 0) {
            <span class="eyebrow small">{{ pendingText() }}</span>
            <p class="muted lh">{{ pendingNote() }}</p>
            <orr-diff class="pending-diff" [lines]="diff()" lang="toml" nonum [fileHead]="false" [keys]="false" [context]="99" />
            <div class="row-gap">
              <kj-button kjVariant="default" [kjLoading]="saving()" (click)="save()">Save to {{ targetName() }}</kj-button>
              <kj-button kjVariant="ghost" (click)="discard()">Discard</kj-button>
            </div>
          } @else {
            <span class="eyebrow small">No unsaved changes</span>
            <p class="muted lh">Toggle an extension or change a default to see the exact <code>config.toml</code> change before it is saved. A default reaches the next new session; an extension needs its node restarted.</p>
          }
        </aside>
      }
    </div>
  `,
})
export class ExtensionsPage {
  /** `?machine=` and `?tab=` (router input binding). */
  readonly machineParam = input<string | undefined>(undefined, { alias: "machine" });
  readonly tabParam = input<string | undefined>(undefined, { alias: "tab" });

  protected readonly USER = USER_LAYER;
  protected readonly tabs = TABS;

  /** Keys a machine's own file keeps over these (decision 0007 §4), said where they are set. */
  private overrides(match: (key: string) => boolean) {
    const t = this.target();
    return overridesOf(this.store.machinesRaw(), t === USER_LAYER ? null : t, match, this.store.changes());
  }
  protected readonly defaultsOverrides = computed(() => {
    const p = this.defProvider();
    const keys = new Set(["providers.default", `providers.${p}.model`, `providers.${p}.reasoning`]);
    return this.overrides((k) => keys.has(k));
  });
  /** Machines with local changes awaiting an answer (platform decision 0012 §4), on this tab's keys. */
  protected readonly localPending = computed(() => {
    const t = this.target();
    const tab = this.tab();
    const match = tab === "providers" ? (k: string) => k.startsWith("providers.") && k !== "providers.default" : (k: string) => k === "providers.default" || /^providers\.[^.]+\.(model|reasoning)$/.test(k) || k.startsWith("agents.");
    return pendingLocal(this.store.machinesRaw(), this.store.changes(), t === USER_LAYER ? null : t, match);
  });
  protected localLine(p: { machine: string; keys: string[]; join: boolean }): string {
    const shown = p.keys.slice(0, 3).join(", ") + (p.keys.length > 3 ? ` and ${p.keys.length - 3} more` : "");
    return p.join
      ? `${p.machine} joined with its own setup (${shown}): pick what Orrery Cloud keeps.`
      : `${p.machine} changed ${shown} locally — it keeps its own until you answer Sync to Cloud or Use Cloud's.`;
  }
  /** What saving does, as the node does it (harness decision 0052): defaults per new session, extensions on a restart. */
  protected readonly pendingNote = computed(() => {
    const ext = this.extChanges().length > 0;
    const def = this.defChanges().length > 0;
    const where = this.targetName();
    const parts: string[] = [];
    if (def) parts.push("a default reaches the next new session (running ones keep theirs)");
    if (ext) parts.push(`an extension turned on or off takes effect when ${this.target() === USER_LAYER ? "each machine's node restarts" : `${where}'s node restarts`} (Machines → Restart orrery node)`);
    return `Saving writes these keys on ${where}: ${parts.join("; ")}.`;
  });
  protected provOverrides(id: string) {
    return this.overrides((k) => k.startsWith(`providers.${id}.`));
  }
  protected readonly store = inject(CloudStore);
  private readonly ui = inject(UiStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  protected readonly permOptions: SegOption[] = (["ask", "allow", "deny"] as PermissionValue[]).map((v) => ({ value: v, label: v }));

  private readonly router = inject(Router);
  private readonly destroyRef = inject(DestroyRef);

  // ── install from a source (plan 03): the node runs `orrery install` ──
  protected readonly installOpen = signal(false);
  protected readonly installSource = signal("");
  /** The command being followed, as the server last returned it. */
  protected readonly installCmd = signal<NodeCommand | null>(null);
  /** Refused before the node saw it (offline, a bad source), or failed there. */
  protected readonly installError = signal<string | null>(null);
  protected readonly installing = computed(() => {
    const c = this.installCmd();
    return !!c && (c.state === "pending" || c.state === "running");
  });
  protected readonly installLines = computed(() => this.installCmd()?.progress ?? []);
  /** Why the button is off, written next to it (a disabled button shows no tooltip). */
  protected readonly installBlocked = computed<string | null>(() => {
    const t = this.target();
    if (t === USER_LAYER) return "An install runs on one machine: pick it above.";
    const m = this.store.machines().find((x) => x.id === t);
    if (m && m.presence === "offline")
      return `${m.name} is offline: start \`orrery node\` on it${m.kind === "instance" ? " (or power the instance on)" : ""} to install from here.`;
    return null;
  });
  private readonly installOn = signal("");
  protected readonly installStatus = computed(() => {
    const c = this.installCmd();
    if (!c) return null;
    const on = this.installOn();
    const text = {
      pending: `Waiting for ${on} to pick it up…`,
      running: `Installing on ${on}…`,
      done: `Installed on ${on}. It is in the list below; turn it on there if it is off.`,
      failed: `The install failed on ${on}.`,
    }[c.state];
    return { state: c.state, text };
  });
  private installTimer: ReturnType<typeof setTimeout> | null = null;

  protected openInstall(): void {
    this.installOpen.set(true);
    if (!this.installing()) {
      this.installCmd.set(null);
      this.installError.set(null);
    }
    setTimeout(() => (document.getElementById("install-source") as HTMLInputElement | null)?.focus());
  }

  protected closeInstall(): void {
    this.installOpen.set(false);
  }

  async install(): Promise<void> {
    const source = this.installSource().trim();
    const machine = this.target();
    if (!source || this.installing() || this.installBlocked()) return;
    this.installError.set(null);
    this.installCmd.set(null);
    this.installOn.set(this.targetName());
    try {
      const started = await this.api.installExtension(machine, source);
      const now = Math.floor(Date.now() / 1000);
      this.installCmd.set({ id: started.id, machine_id: machine, kind: "install_extension", args: { source }, state: started.state, failure: null, progress: [], created_at: now, started_at: null, done_at: null });
      this.followInstall(machine, started.id);
    } catch (e) {
      this.installError.set(errorText(e));
    }
  }

  /** Poll the command until the node acknowledges it; then the machine list carries what landed. */
  private followInstall(machine: string, id: string): void {
    const tick = async (): Promise<void> => {
      this.installTimer = null;
      try {
        const c = await this.api.command(machine, id);
        if (this.target() !== machine) return;
        this.installCmd.set(c);
        if (c.state === "done") {
          this.installSource.set("");
          await this.store.refresh();
          this.toasts.ok(`Installed on ${this.installOn()}: ${String(c.args["source"] ?? "")}`);
          return;
        }
        if (c.state === "failed") {
          this.installError.set(c.failure ?? "the node could not install it");
          this.toasts.error(`The install failed on ${this.installOn()}`);
          return;
        }
      } catch (e) {
        this.installError.set(errorText(e));
      }
      this.installTimer = setTimeout(() => void tick(), 1000);
    };
    this.installTimer = setTimeout(() => void tick(), 600);
  }

  protected readonly target = computed(() => {
    const p = this.machineParam();
    if (p) return p;
    return this.store.machines()[0]?.id ?? USER_LAYER;
  });
  protected readonly tab = computed<Tab>(() => (TABS.some((t) => t.id === this.tabParam()) ? (this.tabParam() as Tab) : "extensions"));
  protected readonly targetName = computed(() => {
    const t = this.target();
    if (t === USER_LAYER) return "every machine";
    return this.store.machines().find((m) => m.id === t)?.name ?? t;
  });

  private readonly userLayer = computed(() => this.store.userConfig());
  private readonly machineLayer = computed<ConfigLayer | null>(() => {
    const t = this.target();
    return t === USER_LAYER ? null : this.store.machineConfigs()[t] ?? null;
  });
  protected readonly layerReady = computed(() => !!this.userLayer() && (this.target() === USER_LAYER || !!this.machineLayer()));
  private readonly effective = computed(() => (this.target() === USER_LAYER ? keyMap(this.userLayer()) : merged(this.userLayer(), this.machineLayer())));

  // ── extensions ───────────────────────────────────────────────────────
  /** What the node reported (id, version, enabled); every machine's for the user layer. */
  private readonly inventory = computed(() => {
    const t = this.target();
    const raw = this.store.machinesRaw();
    if (t === USER_LAYER) return mergedInventory(raw.map((m) => m.extensions ?? []));
    return raw.find((m) => m.id === t)?.extensions ?? [];
  });
  private readonly saved = computed(() => extensionStates(this.effective(), this.inventory()));
  private readonly draft = signal<Record<string, boolean>>({});
  protected readonly extQuery = signal("");
  private readonly extChanges = computed(() => pendingChanges(this.saved(), { ...this.saved(), ...this.draft() }));
  /** Extension toggles and Agent defaults edits share one pending change. */
  protected readonly changes = computed(() => [...this.extChanges(), ...this.defChanges()]);
  protected readonly diff = computed(() => [...pendingDiff(this.extChanges()), ...defaultsDiff(this.defChanges())]);
  protected readonly pendingText = computed(() => pendingLabel(this.changes().length));
  protected readonly extRows = computed(() => {
    const saved = this.saved();
    const draft = { ...saved, ...this.draft() };
    const q = this.extQuery().trim().toLowerCase();
    const inv = this.inventory();
    return Object.keys(saved)
      .map((id) => {
        const rep = inv.find((e) => e.id === id);
        const on = !!draft[id];
        const ver = rep ? (rep.version ?? "") : "not reported";
        const desc = EXTENSION_NOTES[id] ?? (rep ? "Installed on this machine." : "Set by a key; the node has not reported it.");
        return { id, ver, desc, on, changed: on !== !!saved[id], keyLine: extensionKeyLine(id, on) };
      })
      .filter((e) => !q || `${e.id} ${e.desc}`.toLowerCase().includes(q));
  });
  protected readonly saving = signal(false);

  // ── agents ───────────────────────────────────────────────────────────
  protected readonly agentList = computed(() => agents(this.effective()));
  protected readonly editingAgent = signal<string | null>(null);
  protected readonly agentModel = signal("");

  // ── agent defaults (providers.default, providers.<id>.model) ─────────
  protected readonly defProviderDraft = signal<string | null>(null);
  protected readonly defModelDraft = signal<string | null>(null);
  private readonly savedProvider = computed(() => {
    const v = this.effective().get("providers.default")?.value;
    return typeof v === "string" ? v : "";
  });
  /** "" when `providers.default` is unset: shown as "not set", never a placeholder provider (decision 0012 §6). */
  protected readonly defProvider = computed(() => this.defProviderDraft() ?? this.savedProvider());
  protected readonly providerChoices = computed(() => {
    const ids = new Set<string>(PROVIDERS.map((p) => p.id));
    if (this.savedProvider()) ids.add(this.savedProvider());
    return [...ids];
  });
  private readonly savedModel = computed(() => {
    const v = this.effective().get(`providers.${this.defProvider()}.model`)?.value;
    return typeof v === "string" ? v : "";
  });
  protected readonly defModel = computed(() => this.defModelDraft() ?? this.savedModel());
  /** `providers.<id>.reasoning` (harness decision 0049); "" is unset. */
  protected readonly defReasoningDraft = signal<string | null>(null);
  protected readonly reasoningChoices = ["default", ...REASONING_LEVELS];
  protected readonly hasReasoning = computed(() => PROVIDERS.find((p) => p.id === this.defProvider())?.reasoning ?? false);
  private readonly savedReasoning = computed(() => {
    const v = this.effective().get(`providers.${this.defProvider()}.reasoning`)?.value;
    return typeof v === "string" ? v : "";
  });
  protected readonly defReasoning = computed(() => this.defReasoningDraft() ?? this.savedReasoning());
  protected readonly defChanges = computed<KeyChange[]>(() => {
    const out: KeyChange[] = [];
    const p = this.defProviderDraft();
    if (p !== null && p !== this.savedProvider()) out.push({ key: "providers.default", from: this.savedProvider(), to: p });
    const m = this.defModelDraft()?.trim();
    if (m && this.defProvider() && m !== this.savedModel()) out.push({ key: `providers.${this.defProvider()}.model`, from: this.savedModel(), to: m });
    const r = this.defReasoningDraft();
    if (r !== null && this.defProvider() && r !== this.savedReasoning()) out.push({ key: `providers.${this.defProvider()}.reasoning`, from: this.savedReasoning(), to: r });
    return out;
  });

  protected pickDefProvider(id: string): void {
    this.defProviderDraft.set(id);
    this.defModelDraft.set(null);
    this.defReasoningDraft.set(null);
  }

  protected pickReasoning(level: string): void {
    this.defReasoningDraft.set(level === "default" ? "" : level);
  }

  // ── providers ────────────────────────────────────────────────────────
  protected readonly provEdit = signal("");
  protected readonly provKey = signal("");
  protected readonly provModel = signal("");
  protected readonly synced = computed(() => this.store.machines().filter((m) => m.presence !== "offline").map((m) => m.name));
  protected readonly syncedList = computed(() => this.synced().join(" · "));
  protected readonly providerRows = computed(() => {
    const user = keyMap(this.userLayer());
    const machine = keyMap(this.machineLayer());
    return PROVIDERS.map((def) => {
      const s = providerStatus(user, machine, def.id);
      const status =
        s.where === "cloud"
          ? `set in Orrery Cloud · synced to ${this.synced().length} ${this.synced().length === 1 ? "machine" : "machines"}`
          : s.where === "machine"
            ? `set on ${this.targetName()} only`
            : "not configured";
      return { def, where: s.where, status, keyLine: providerKeyLine(def, s.credential) };
    });
  });

  // ── permissions ──────────────────────────────────────────────────────
  protected readonly permRows = computed(() => PERMISSIONS.map((p) => ({ ...p, value: permission(this.effective(), p.key) })));

  constructor() {
    this.destroyRef.onDestroy(() => {
      if (this.installTimer !== null) clearTimeout(this.installTimer);
    });
    // Another machine: the install row starts over (a running one keeps going on its node).
    effect(() => {
      this.target();
      untracked(() => {
        if (this.installTimer !== null) clearTimeout(this.installTimer);
        this.installTimer = null;
        this.installCmd.set(null);
        this.installError.set(null);
        this.installOpen.set(false);
      });
    });
    // A different machine (or its saved layer moving) drops the draft.
    effect(() => {
      this.target();
      this.saved();
      untracked(() => this.draft.set({}));
    });
    effect(() => this.ui.crumbs.set(["Extensions & agents", this.targetName()]));
    // Load the selected machine's layer if the shell has not yet.
    effect(() => {
      const t = this.target();
      if (t !== USER_LAYER && !this.store.machineConfigs()[t]) {
        untracked(() => void this.store.refreshMachineConfig(t).catch((e) => this.toasts.error(errorText(e))));
      }
    });
  }

  protected pickTarget(id: string): void {
    void this.router.navigate([], { queryParams: { machine: id }, queryParamsHandling: "merge" });
  }

  protected pickTab(id: Tab): void {
    void this.router.navigate([], { queryParams: { tab: id }, queryParamsHandling: "merge" });
  }

  protected toggle(id: string, on: boolean): void {
    this.draft.update((d) => ({ ...d, [id]: on }));
  }

  protected discard(): void {
    this.draft.set({});
    this.defProviderDraft.set(null);
    this.defModelDraft.set(null);
    this.defReasoningDraft.set(null);
  }

  async save(): Promise<void> {
    const writes: { key: string; value: unknown }[] = [...pendingWrites(this.extChanges()), ...defaultsWrites(this.defChanges())];
    const removals = defaultsRemovals(this.defChanges());
    if (writes.length === 0 && removals.length === 0) return;
    this.saving.set(true);
    try {
      // One batch: every key is written, or none (a refusal names the key).
      const t = this.target();
      if (t === USER_LAYER) this.store.setUserConfig(await this.api.putUserKeys(writes, removals));
      else this.store.setMachineConfig(t, await this.api.putMachineKeys(t, writes, removals));
      this.draft.set({});
      this.defProviderDraft.set(null);
      this.defModelDraft.set(null);
      this.defReasoningDraft.set(null);
      this.toasts.ok(this.target() === USER_LAYER ? "Saved · the user layer is synced to every machine" : `Saved · ~/.orrery/config.toml updated on ${this.targetName()}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.saving.set(false);
    }
  }

  protected editAgent(a: AgentDef): void {
    this.editingAgent.set(a.name);
    this.agentModel.set(a.model ?? "");
  }

  protected async saveAgent(a: AgentDef): Promise<void> {
    const v = this.agentModel().trim();
    try {
      if (v) await this.put(`agents.${a.name}.model`, v);
      this.editingAgent.set(null);
      this.toasts.ok(`agents.${a.name}.model saved to ${this.targetName()}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  protected async duplicate(a: AgentDef): Promise<void> {
    const taken = new Set(this.agentList().map((x) => x.name));
    let name = `${a.name}-copy`;
    for (let i = 2; taken.has(name); i += 1) name = `${a.name}-copy-${i}`;
    try {
      const keys: { key: string; value: unknown }[] = [{ key: `agents.${name}.prompt`, value: a.prompt ?? "" }];
      if (a.model) keys.push({ key: `agents.${name}.model`, value: a.model });
      if (a.tools.length) keys.push({ key: `agents.${name}.tools`, value: a.tools });
      const t = this.target();
      if (t === USER_LAYER) this.store.setUserConfig(await this.api.putUserKeys(keys));
      else this.store.setMachineConfig(t, await this.api.putMachineKeys(t, keys));
      this.toasts.ok(`[agents.${name}] saved to ${this.targetName()}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  protected editProvider(def: ProviderDef): void {
    const open = this.provEdit() === def.id;
    this.provEdit.set(open ? "" : def.id);
    this.provKey.set(def.field === "auth" ? "oauth" : "");
    this.provModel.set(def.models.split(" · ")[0] ?? "");
  }

  async saveProvider(def: ProviderDef, where: "cloud" | "machine"): Promise<void> {
    const value = this.provKey().trim();
    if (!value) return;
    const machine = this.target();
    this.saving.set(true);
    try {
      const key = `providers.${def.id}.${def.field}`;
      const secret = def.field === "apiKey" ? true : undefined;
      const keys = [secret === undefined ? { key, value } : { key, value, secret }];
      if (this.provModel().trim()) keys.push({ key: `providers.${def.id}.model`, value: this.provModel().trim() });
      // The first provider saved is the one sessions use (platform decision 0012 §6).
      const first = !this.effective().get("providers.default");
      if (first) keys.push({ key: "providers.default", value: def.id });
      if (where === "cloud") {
        this.store.setUserConfig(await this.api.putUserKeys(keys));
        this.toasts.ok(`Saved${first ? ` · ${def.id} is the default` : ""} · synced to ${this.syncedList() || "your machines as they come online"}`);
      } else {
        this.store.setMachineConfig(machine, await this.api.putMachineKeys(machine, keys));
        this.toasts.ok(`Saved on ${this.targetName()} only`);
      }
      this.provEdit.set("");
      this.provKey.set("");
    } catch (e) {
      this.toasts.error(errorText(e));
    } finally {
      this.saving.set(false);
    }
  }

  async removeProvider(def: ProviderDef, where: "cloud" | "machine" | ""): Promise<void> {
    const machine = this.target();
    const layer = where === "machine" ? this.machineLayer() : this.userLayer();
    const keys = (layer?.keys ?? []).filter((k) => k.key.startsWith(`providers.${def.id}.`)).map((k) => k.key);
    // A default naming the provider removed would name nothing.
    if ((layer?.keys ?? []).some((k) => k.key === "providers.default" && k.value === def.id)) keys.push("providers.default");
    try {
      if (where === "machine") this.store.setMachineConfig(machine, await this.api.putMachineKeys(machine, [], keys));
      else this.store.setUserConfig(await this.api.putUserKeys([], keys));
      this.provEdit.set("");
      this.toasts.ok(where === "machine" ? `${def.name} removed from ${this.targetName()}` : `${def.name} removed from every machine`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  async setPermission(key: string, value: PermissionValue): Promise<void> {
    try {
      await this.put(key, value);
      this.toasts.ok(`${key} = "${value}" saved to ${this.targetName()}`);
    } catch (e) {
      this.toasts.error(errorText(e));
    }
  }

  /** One key into the selected layer; the store gets the layer back. */
  private async put(key: string, value: unknown): Promise<void> {
    const t = this.target();
    if (t === USER_LAYER) this.store.setUserConfig(await this.api.putUserKey(key, value));
    else this.store.setMachineConfig(t, await this.api.putMachineKey(t, key, value));
  }
}

/** `[providers.anthropic] apiKey = ••••wxyz`, or the `$VAR` form a hand edit would use. */
export function providerKeyLine(def: ProviderDef, credential: ConfigKey | null): string {
  if (!credential) {
    return def.field === "apiKey" ? `[providers.${def.id}] apiKey = "$${def.id.toUpperCase()}_API_KEY"` : `[providers.${def.id}] ${def.field}`;
  }
  const field = credential.key.slice(`providers.${def.id}.`.length);
  const shown = credential.secret ? (credential.masked ?? "••••") : JSON.stringify(credential.value);
  return `[providers.${def.id}] ${field} = ${shown}`;
}
