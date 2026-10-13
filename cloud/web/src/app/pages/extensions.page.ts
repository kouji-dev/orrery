import { ChangeDetectionStrategy, Component, computed, effect, inject, input, signal, untracked } from "@angular/core";
import { Router } from "@angular/router";
import {
  KjButtonComponent,
  KjButtonGroupComponent,
  KjOptionComponent,
  KjPasswordInputComponent,
  KjSelectComponent,
  KjSkeletonComponent,
  KjTabComponent,
  KjTabListComponent,
  KjTabsComponent,
  KjToggleComponent,
} from "@kouji-ui/components";
import { KjIconDirective, KjInput, KjTooltipContent, KjTooltipTrigger } from "@kouji-ui/core";

import { CloudApi, errorText } from "../api/cloud-api";
import type { ConfigKey, ConfigLayer } from "../api/types";
import { EXTENSION_NOTES, PERMISSIONS, PROVIDERS, type PermissionValue, type ProviderDef } from "../lib/catalog";
import { type AgentDef, agents, extensionStates, keyMap, merged, mergedInventory, permission, providerStatus } from "../lib/config";
import { extensionKeyLine, pendingChanges, pendingDiff, pendingLabel, pendingWrites } from "../lib/pending";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";
import { ClaudeMarkComponent } from "../ui/dot.component";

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
  imports: [
    KjButtonComponent,
    KjButtonGroupComponent,
    KjSkeletonComponent,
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
    KjIconDirective,
    ClaudeMarkComponent,
  ],
  host: { class: "page" },
  template: `
    <div class="page-head">
      <div class="head-text">
        <h1>Extensions &amp; agents</h1>
        <p>What runs on a machine. Every change writes that machine's <code class="cw-code">~/.orrery/config.toml</code>; editing it by hand does the same.</p>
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
            @for (i of [1, 2, 3, 4]; track i) { <div class="ext-row"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="3" /></div> }
          </div>
        } @else {
          @switch (tab()) {
            @case ("extensions") {
              <section class="cw-card list-card" aria-label="Extensions">
                <div class="lc-toolbar">
                  <input kjInput class="cw-field search-field" aria-label="Search" placeholder="Search installed and available" [value]="extQuery()" (input)="extQuery.set($any($event.target).value)" />
                  <span class="install-tip" kjTooltipTrigger #installTip="kjTooltipTrigger">
                    <kj-button kjVariant="outline" (click)="copyInstall()"><i kjIcon="plus" class="ico-13"></i>Install from a source</kj-button>
                  </span>
                  <kj-tooltip-content [kjFor]="installTip" kjSide="bottom" kjAlign="end">Installing runs on the machine: <code class="cw-code">orrery install &lt;source&gt;</code>. Click to copy it.</kj-tooltip-content>
                </div>
                @for (e of extRows(); track e.id) {
                  <div class="ext-row" [class.changed]="e.changed">
                    <div class="ext-text">
                      <div class="ext-title"><b>{{ e.id }}</b><span class="mono faint">{{ e.ver }}</span>
                        @if (e.changed) { <span class="tag-accent">changed</span> }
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
                    <div class="tc-empty">{{ target() === USER ? 'No machine has reported its extensions yet.' : targetName() + ' has not reported its extensions yet: its node sends them when it registers and with every heartbeat.' }} Install one on the machine with <code class="cw-code">orrery install &lt;source&gt;</code>.</div>
                  }
                }
              </section>
            }
            @case ("agents") {
              <section class="agent-grid" aria-label="Agents">
                @for (a of agentList(); track a.name) {
                  <article class="cw-card agent-card">
                    <div class="ag-head"><cw-claude /><b>{{ a.name }}</b><span class="mono muted push">{{ a.model ?? 'default model' }}</span></div>
                    <span class="ag-desc">{{ a.prompt ?? 'No prompt set.' }}</span>
                    <div class="ag-kv">
                      <span class="k">Tools</span><span class="mono v">{{ a.tools.length ? a.tools.join(' · ') : 'all tools' }}</span>
                      <span class="k">Key</span><span class="mono faint">[agents.{{ a.name }}]</span>
                    </div>
                    @if (editingAgent() === a.name) {
                      <div class="ag-edit">
                        <label class="field-label" [attr.for]="'ag-model-' + a.name">Model · agents.{{ a.name }}.model</label>
                        <input kjInput class="cw-field mono" [id]="'ag-model-' + a.name" [value]="agentModel()" (input)="agentModel.set($any($event.target).value)" placeholder="provider/model" />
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
                  <div class="tc-empty">No agents on {{ targetName() }}. Add one by hand as <code class="cw-code">[agents.&lt;name&gt;]</code> in its <code class="cw-code">config.toml</code>.</div>
                }
              </section>
            }
            @case ("providers") {
              <section class="cw-card list-card" aria-label="Providers">
                <div class="prov-intro"><i kjIcon="key" class="ico-13"></i><span>Set a provider once here and it is synced into <code class="cw-code">config.toml</code> on every machine you own ({{ syncedList() || 'none online' }}). Keys are stored encrypted and only ever sent to your machines, never through the relay.</span></div>
                @for (p of providerRows(); track p.def.id) {
                  <div class="prov" [attr.data-provider]="p.def.id">
                    <div class="prov-row">
                      <span class="pdot" [class.set]="!!p.where"></span>
                      <div class="ext-text">
                        <div class="ext-title"><b>{{ p.def.name }}</b><span class="mono faint">{{ p.def.models }}</span></div>
                        <span class="muted prov-status">{{ p.status }}</span>
                        <span class="mono faint prov-key">{{ p.keyLine }}</span>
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
                            <label class="field-label" [attr.for]="'pk-' + p.def.id">{{ p.def.auth }}</label>
                            @if (p.def.field === 'apiKey') {
                              <kj-password-input class="key-field" [id]="'pk-' + p.def.id" [kjPlaceholder]="p.def.placeholder" [(kjValue)]="provKey" [kjShowToggle]="false" kjAutocomplete="off" />
                            } @else {
                              <input kjInput class="cw-field mono" [id]="'pk-' + p.def.id" [placeholder]="p.def.placeholder" [value]="provKey()" (input)="provKey.set($any($event.target).value)" />
                            }
                          </div>
                          <div>
                            <label class="field-label" [attr.for]="'pm-' + p.def.id">Default model</label>
                            <input kjInput class="cw-field mono" [id]="'pm-' + p.def.id" [value]="provModel()" (input)="provModel.set($any($event.target).value)" />
                          </div>
                        </div>
                        <div class="row-gap wrap">
                          <kj-button kjVariant="default" [kjDisabled]="!provKey().trim()" [kjLoading]="saving()" (click)="saveProvider(p.def, 'cloud')"><i kjIcon="cloud" class="ico-13"></i>Save in Orrery Cloud · sync to every machine</kj-button>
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
                    <kj-button-group class="seg" [kjAriaLabel]="p.label">
                      @for (v of permValues; track v) {
                        <kj-button kjVariant="segmented" [kjPressed]="p.value === v" (click)="setPermission(p.key, v)">{{ v }}</kj-button>
                      }
                    </kj-button-group>
                  </div>
                }
                <div class="perm-note">Changes leave a session by git, exactly as on your own computer: commit and push follow these keys. Ask sends a consent prompt to every screen with the session open; the first answer wins.</div>
              </section>
            }
          }
        }
      </div>

      @if (tab() === 'extensions') {
        <aside class="cw-card pending" aria-label="Pending change">
          @if (changes().length > 0) {
            <span class="eyebrow small">{{ pendingText() }}</span>
            <p class="muted lh">Saving writes these keys on {{ targetName() }}. Running sessions pick them up on their next turn.</p>
            <pre class="diff-well">@for (d of diff(); track $index) {<div class="diff-line" [attr.data-kind]="d.kind">{{ d.text }}</div>}</pre>
            <div class="row-gap">
              <kj-button kjVariant="default" [kjLoading]="saving()" (click)="save()">Save to {{ targetName() }}</kj-button>
              <kj-button kjVariant="ghost" (click)="discard()">Discard</kj-button>
            </div>
          } @else {
            <span class="eyebrow small">No unsaved changes</span>
            <p class="muted lh">Toggle an extension to see the exact <code class="cw-code">config.toml</code> change before it is saved.</p>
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
  protected readonly store = inject(CloudStore);
  private readonly ui = inject(UiStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  protected readonly permValues: PermissionValue[] = ["ask", "allow", "deny"];

  /** Installing runs on the machine (`orrery install <source>`): copy the command. */
  protected copyInstall(): void {
    const cmd = "orrery install <source>";
    void navigator.clipboard?.writeText(cmd).then(
      () => this.toasts.ok(`Copied: ${cmd}. Run it on the machine.`),
      () => this.toasts.ok(`Run on the machine: ${cmd}`),
    );
  }
  private readonly router = inject(Router);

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
  protected readonly changes = computed(() => pendingChanges(this.saved(), { ...this.saved(), ...this.draft() }));
  protected readonly diff = computed(() => pendingDiff(this.changes()));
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
  }

  async save(): Promise<void> {
    const writes = pendingWrites(this.changes());
    if (writes.length === 0) return;
    this.saving.set(true);
    try {
      // One batch: every key is written, or none (a refusal names the key).
      const t = this.target();
      if (t === USER_LAYER) this.store.setUserConfig(await this.api.putUserKeys(writes));
      else this.store.setMachineConfig(t, await this.api.putMachineKeys(t, writes));
      this.draft.set({});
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
      if (where === "cloud") {
        this.store.setUserConfig(await this.api.putUserKeys(keys));
        this.toasts.ok(`Saved · synced to ${this.syncedList() || "your machines as they come online"}`);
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
