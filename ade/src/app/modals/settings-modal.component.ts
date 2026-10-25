import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  EventEmitter,
  inject,
  Input,
  Output,
  signal,
  ViewEncapsulation,
} from "@angular/core";
import {
  OrrBadgeComponent,
  OrrDotComponent,
  OrrIconComponent,
  OrrMeterComponent,
  OrrSegComponent,
  OrrSelectComponent,
  OrrSettingGroupComponent,
  OrrSettingRowComponent,
  OrrToolBadgeComponent,
  SegOption,
  OrrSpinnerComponent,
} from "@orrery/ui";
import { AGENT_TOOLS, effortLevelsFor, modelOption } from "../data";
import { BRIDGE } from "../data-source/bridge";
import { AutoApprovePolicy, CostRate, SettingsEvents, ToolDetection } from "../models";
import { COST_FEATURES_ENABLED } from "../cost/cost-flags";
import { DEFAULT_RATES } from "../cost/estimate.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { modelDiscoveryHint, ModelCatalogService } from "../agents/model-catalog.service";
import { AppCommand, CommandRegistryService, terminalDefaultOf } from "../commands/command-registry.service";
import { bindingFromEvent, kbdLabel } from "../commands/fuzzy";
import { DiagnosticsService } from "../shared/diagnostics.service";
import {
  effectiveEffort,
  effectiveModel,
  settingsDefaults,
  SettingsSection,
  SettingsStore,
  SOUND_OPTIONS,
} from "../settings/settings.store";
import { RuntimeRowComponent } from "./runtime-row.component";
import { NotificationAlertService } from "../notifications/notification-alert.service";
import { VersionService } from "../shared/version.service";
import { RELEASES_URL } from "../shared/links";
import { CloudSignInComponent } from "../cloud/cloud-sign-in.component";
import { CloudMachinesComponent } from "../cloud/cloud-machines.component";
import { CloudService } from "../cloud/cloud.service";
import { CloudJoinPromptComponent } from "../cloud/cloud-join-prompt.component";
import { CloudJoinService } from "../cloud/cloud-join.service";
import { linkHint } from "../cloud/cloud-link";
import { PRESET_LABEL } from "../commands/keymap-presets";
import {
  KjButtonComponent,
  KjComboboxComponent,
  KjComboboxEmptyComponent,
  KjComboboxOptionComponent,
  KjNumberInputComponent,
  KjSliderComponent,
  KjSpinnerComponent,
  KjToggleComponent,
} from "@kouji-ui/components";

// ─────────────────────────────────────────────────────────────────────────────
// ORCHESTRA settings surface — faithful Angular port of the KJ design bundle v2
// settings.jsx FINAL state (no allowlist editor / stepper / nav footer; footer =
// reset-all + "changes apply instantly" + Cancel + Done). Instant-apply via
// SettingsStore; per-row reset pills compare against the backend defaults.
//
// Controls are kouji primitives (kj-toggle / kj-button / kj-combobox /
// kj-number-input / kj-slider / orr-select); only SetRowComponent remains a
// local primitive. It uses classic @Input/@Output (not signal inputs) ON
// PURPOSE: the vitest JIT compiler can't wire signal inputs (NG0950), and it's
// a component the modal's DOM specs render for real.
// ─────────────────────────────────────────────────────────────────────────────

/** One settings row on `orr-row` (`.o-set-row`): label · config key · hint on
 *  the left, the projected control on the right (under it with `wide`). The
 *  hint is a string or rich `[row-help]` content; a dirty row leads its
 *  control with a ghost "Reset to default" (T00). `config` is the config.toml
 *  key when the setting has one — ADE settings live in its own store today, so
 *  no row passes one yet. Classic @Input/@Output ON PURPOSE: the vitest JIT
 *  compiler can't wire signal inputs (NG0950) and the modal specs render it. */
@Component({
  selector: "app-set-row",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrSettingRowComponent, KjButtonComponent],
  host: { style: "display:block" },
  template: `
    <orr-row [label]="label" [hint]="hint" [config]="config" [wide]="wide" [disabled]="disabled">
      <span orrRowHint class="o-set-row__hint set-hint"><ng-content select="[row-help]" /></span>
      @if (dirty && !disabled) {
        <kj-button class="set-reset" kjVariant="ghost" kjSize="xs" title="Reset to default" kjAriaLabel="Reset to default" (click)="reset.emit()">
          <orr-icon name="refresh" size="sm" />
        </kj-button>
      }
      <ng-content />
    </orr-row>
  `,
})
export class SetRowComponent {
  @Input() label = "";
  @Input() hint = "";
  @Input() config = "";
  @Input() wide = false;
  @Input() disabled = false;
  @Input() dirty = false;
  @Output() readonly reset = new EventEmitter<void>();
}

/** Well-known meanings of chords INSIDE a terminal (shell readline, common
 *  TUIs like Claude Code) — advisory hints for the keymap's tty toggle.
 *  Curated: a PTY program's real bindings cannot be detected from outside. */
const TUI_BINDINGS: Record<string, string> = {
  "ctrl+k": "the shell (readline: kill to end of line)",
  "ctrl+e": "the shell (readline: end of line)",
  "ctrl+a": "the shell (readline: start of line)",
  "ctrl+l": "the shell (clear screen)",
  "ctrl+r": "the shell (history search) and Claude Code (transcript)",
  "ctrl+w": "the shell (readline: kill word)",
  "ctrl+u": "the shell (readline: kill line)",
  "ctrl+b": "Claude Code (background the running task)",
  "ctrl+o": "Claude Code (verbose output)",
  "ctrl+s": "the terminal (XOFF flow control)",
  "ctrl+c": "the shell (SIGINT)",
  "ctrl+d": "the shell (EOF)",
  "ctrl+z": "the shell (SIGTSTP)",
};

const SECTIONS: ReadonlyArray<{ id: SettingsSection; label: string; icon: string }> = [
  { id: "updates", label: "Updates", icon: "refresh" },
  { id: "agent", label: "Agent defaults", icon: "agent" },
  { id: "keymap", label: "Keymap", icon: "bolt" },
  { id: "cloud", label: "Orrery Cloud", icon: "globe" },
  { id: "perms", label: "Permissions & safety", icon: "lock" },
  { id: "notif", label: "Notifications", icon: "bell" },
];

const SUBS: Record<SettingsSection, string> = {
  updates: "Channel, version & install behavior",
  agent: "Defaults for newly spawned agents",
  keymap: "Keyboard shortcuts per command",
  cloud: "Sign-in, machines & the relay",
  perms: "Auto-approval & remote control",
  notif: "OS alerts, events & sound",
};

const EVENTS: ReadonlyArray<{ k: keyof SettingsEvents; label: string; help: string }> = [
  { k: "finished", label: "Finished", help: "An agent completed its task." },
  { k: "question", label: "Question", help: "An agent asked a decision question." },
  { k: "permission", label: "Permission", help: "An agent needs approval to run a command." },
  { k: "error", label: "Error", help: "An agent hit an error or crashed." },
];

@Component({
  selector: "app-settings-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  // The design ships one flat `.set-`-prefixed stylesheet that also styles svg
  // glyphs INSIDE the icon/badge child components — encapsulation off keeps the
  // pixel-level CSS working verbatim (everything is namespaced under .set-).
  encapsulation: ViewEncapsulation.None,
  imports: [
    OrrIconComponent,
    OrrToolBadgeComponent,
    OrrSelectComponent,
    OrrSegComponent,
    OrrBadgeComponent,
    OrrDotComponent,
    OrrMeterComponent,
    OrrSettingGroupComponent,
    SetRowComponent,
    RuntimeRowComponent,
    KjButtonComponent,
    KjComboboxComponent,
    KjComboboxEmptyComponent,
    KjComboboxOptionComponent,
    KjNumberInputComponent,
    KjSliderComponent,
    CloudSignInComponent,
    CloudMachinesComponent,
    CloudJoinPromptComponent,
    KjSpinnerComponent,
    OrrSpinnerComponent,
    KjToggleComponent,
  ],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Settings" },
  template: `
    @let s = store.settings();
    <div class="o-dialog set-modal">
      <!-- nav (T00 / T06): brand tile · title · sub, then the six sections -->
      <nav class="set-nav">
        <div class="set-brand">
          <span class="o-dialog__ico"><orr-icon name="settings" size="sm" /></span>
          <div style="min-width:0">
            <div class="o-dialog__title">Settings</div>
            <div class="o-dialog__sub">Orrery preferences</div>
          </div>
        </div>
        <div class="o-list set-nav-list" role="tablist" aria-orientation="vertical" aria-label="Settings sections" (keydown)="navKey($event)">
          @for (sec of sections; track sec.id) {
            <button type="button" class="o-item set-nav-item" role="tab" [attr.aria-selected]="section() === sec.id"
              [tabindex]="section() === sec.id ? 0 : -1" (click)="selectSection(sec.id)">
              <orr-icon [name]="sec.icon" size="sm" />
              <span class="lb trunc">{{ sec.label }}</span>
              @if (sec.id === 'updates' && store.updateKnown()) { <span class="set-nav-dot" title="Update available"></span> }
            </button>
          }
        </div>
      </nav>

      <!-- main -->
      <div class="set-main">
        <div class="o-dialog__head">
          <div class="set-head-t">
            <div class="o-dialog__title">{{ current().label }}</div>
            <div class="o-dialog__sub">{{ subs[section()] }}</div>
          </div>
          <kj-button class="o-dialog__close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close settings" (click)="close()"><orr-icon name="x" size="sm" /></kj-button>
        </div>

        <div class="o-dialog__body set-body">
          @switch (section()) {
            <!-- ── Updates ─────────────────────────────────────────────── -->
            @case ("updates") {
              <orr-set-group heading="Release channel">
                <app-set-row label="Channel" [dirty]="s.channel !== D.channel" (reset)="store.set({ channel: D.channel })">
                  <ng-container row-help>Beta receives pre-release builds first.</ng-container>
                  <orr-seg class="set-seg" label="Release channel" [options]="channelOptions" [value]="s.channel" (valueChange)="store.set({ channel: $any($event) })" />
                </app-set-row>
                @if (s.channel === 'beta') {
                  <div class="o-banner o-banner--attn set-warn">
                    <orr-icon name="flag" size="sm" />
                    <span class="o-banner__body">Pre-release builds — may be unstable or break worktrees. Roll back from this panel anytime.</span>
                  </div>
                }
                <app-set-row label="Install policy" [dirty]="s.updatePolicy !== D.updatePolicy" (reset)="store.set({ updatePolicy: D.updatePolicy })">
                  <ng-container row-help>What Orrery does when a new build is available.</ng-container>
                  <orr-seg class="set-seg" label="Install policy" [options]="policyOptions" [value]="s.updatePolicy" (valueChange)="store.set({ updatePolicy: $any($event) })" />
                </app-set-row>
              </orr-set-group>

              <orr-set-group heading="Version">
                <app-set-row label="Current build">
                  <ng-container row-help>
                    Orrery <code>v{{ version.version() || '—' }}</code> · {{ s.channel }} channel · checked
                    {{ store.checking() ? 'now…' : lastChecked() }}
                  </ng-container>
                  <div class="set-ctl">
                    <orr-badge class="set-vchip" mono>v{{ version.version() || '—' }} · {{ s.channel === 'beta' ? 'BETA' : 'STABLE' }}</orr-badge>
                    <kj-button kjVariant="outline" [kjDisabled]="store.checking()" (click)="store.checkNow()">
                      @if (store.checking()) {
                        <kj-spinner kjAriaLabel="Checking for updates" />
                      } @else {
                        <orr-icon name="refresh" size="sm" />
                      }
                      {{ store.checking() ? 'Checking…' : 'Check now' }}
                    </kj-button>
                  </div>
                </app-set-row>

                <!-- No "Later" here: this card is the nav dot's destination, so it
                     renders for as long as an update is known — updateForCard
                     ignores the toast dismissal. A defer button that cannot hide
                     what it sits on would do nothing the modal's × doesn't. -->
                @if (store.updateForCard(); as upd) {
                  <app-set-row label="Update available" [wide]="true">
                    <ng-container row-help>A newer build is ready to install.</ng-container>
                    <div class="o-banner o-banner--accent set-upd">
                      <div class="set-upd-top">
                        <span class="set-upd-ic"><orr-icon name="stage" /></span>
                        <div class="set-upd-tt">
                          <div class="u1">Orrery <b class="set-upd-ver">v{{ upd.version }}</b></div>
                          <div class="u2">@if (upd.date) { released {{ upd.date }} · } upgrades from v{{ version.version() || '—' }}</div>
                        </div>
                      </div>
                      @if (store.installing()) {
                        <div class="set-upd-prog">
                          <orr-meter [value]="installBarValue() ?? 0" label="Update download progress" />
                          <span class="set-upd-stage">
                            {{ store.installPhase() === 'installing'
                              ? 'Handing off to the installer — Orrery restarts when it finishes'
                              : 'Downloading v' + upd.version + ' · ' + installPct() + '%' }}
                          </span>
                        </div>
                      } @else {
                        <kj-button class="set-upd-notes" kjVariant="link" kjSize="xs" (click)="openWhatsNew($event)">
                          <orr-icon name="file" size="sm" />Read release notes<orr-icon name="ext" size="sm" />
                        </kj-button>
                      }
                      <div class="set-upd-act">
                        <kj-button kjVariant="default" [kjDisabled]="store.installing()" (click)="store.install()">
                          <orr-icon name="stage" size="sm" />
                          {{ !store.installing() ? 'Install & relaunch' : store.installPhase() === 'installing' ? 'Installing…' : 'Downloading ' + installPct() + '%' }}
                        </kj-button>
                      </div>
                    </div>
                  </app-set-row>
                }
              </orr-set-group>

              <orr-set-group heading="Diagnostics">
                <app-set-row label="Log file">
                  <ng-container row-help>
                    Orrery appends a rolling diagnostics log — orchestrator, updater, git and IPC events. Open it when something needs a closer look.
                  </ng-container>
                  <kj-button kjVariant="outline" (click)="openLog()">
                    <orr-icon name="ext" size="sm" />Open log file
                  </kj-button>
                </app-set-row>
              </orr-set-group>
            }

            <!-- ── Agent defaults ──────────────────────────────────────── -->
            @case ("agent") {
              <orr-set-group heading="Orrery Harness">
                <app-set-row label="harness.bin" [wide]="true" [dirty]="s.harnessBin !== D.harnessBin" (reset)="store.set({ harnessBin: D.harnessBin })">
                  <ng-container row-help>Path of the <code>orrery</code> that Agent mode runs. Empty = find it (<code>~/.orrery/bin</code>, then PATH). Installing from Agent mode never sets this.</ng-container>
                  <label class="o-input set-text">
                    <orr-icon name="cpu" size="sm" />
                    <input class="mono" aria-label="Harness binary path" placeholder="auto-detect" [value]="s.harnessBin ?? ''" spellcheck="false" (input)="store.set({ harnessBin: $any($event.target).value.trim() || null })" />
                  </label>
                </app-set-row>
              </orr-set-group>

              <orr-set-group heading="Worktrees">
                <app-set-row label="Branch template" [wide]="true" [dirty]="s.branchTemplate !== D.branchTemplate" (reset)="store.set({ branchTemplate: D.branchTemplate })">
                  <ng-container row-help>Tokens: <code>{{ '{name}' }}</code> <code>{{ '{tool}' }}</code> <code>{{ '{date}' }}</code></ng-container>
                  <div class="set-col">
                    <label class="o-input set-text">
                      <orr-icon name="branch" size="sm" />
                      <input class="mono" aria-label="Branch template" [value]="s.branchTemplate" spellcheck="false" (input)="store.set({ branchTemplate: $any($event.target).value })" />
                    </label>
                    <div class="o-set-row__hint set-preview">preview<orr-icon size="sm" name="chevron" /><b class="mono">{{ branchPreview() }}</b></div>
                  </div>
                </app-set-row>

                <app-set-row label="Worktree root" [dirty]="s.worktreeRoot !== D.worktreeRoot" (reset)="store.set({ worktreeRoot: D.worktreeRoot })">
                  <ng-container row-help>Where new agent worktrees are created on disk.</ng-container>
                  <div class="set-ctl set-pathrow">
                    <div class="o-input set-path"><orr-icon name="folder" size="sm" /><span class="trunc">{{ s.worktreeRoot || 'app data · worktrees' }}</span></div>
                    <kj-button kjVariant="outline" (click)="browse()"><orr-icon name="folderOpen" size="sm" />Browse</kj-button>
                  </div>
                </app-set-row>

                <app-set-row label="Auto-resume on restart" [dirty]="s.autoResume !== D.autoResume" (reset)="store.set({ autoResume: D.autoResume })">
                  <ng-container row-help>Re-attach to running agent sessions when Orrery relaunches.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Auto-resume on restart" [pressed]="s.autoResume" (pressedChange)="store.set({ autoResume: $event })" />
                </app-set-row>

                <app-set-row label="Autosave edits" [dirty]="s.autosave !== D.autosave" (reset)="store.set({ autosave: D.autosave })">
                  <ng-container row-help>Write unsaved editor buffers 2s after you stop typing. Ctrl+S still saves on demand.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Autosave edits" [pressed]="s.autosave" (pressedChange)="store.set({ autosave: $event })" />
                </app-set-row>
              </orr-set-group>

              <orr-set-group heading="Projects">
                <app-set-row label="Projects folder" [dirty]="s.projectsRoot !== D.projectsRoot" (reset)="store.set({ projectsRoot: D.projectsRoot })">
                  <ng-container row-help>Where the folder picker opens when adding a project.</ng-container>
                  <div class="set-ctl set-pathrow">
                    <div class="o-input set-path"><orr-icon name="folder" size="sm" /><span class="trunc">{{ s.projectsRoot || 'OS default' }}</span></div>
                    <kj-button kjVariant="outline" (click)="browseProjects()"><orr-icon name="folderOpen" size="sm" />Browse</kj-button>
                  </div>
                </app-set-row>
              </orr-set-group>

              <!-- ── AI cost & budget (A4.3 / A4.4) — hidden while the cost
                   kill switch is off ─────────────────────────────────────── -->
              @if (costEnabled) {
              <orr-set-group heading="AI cost &amp; budget">
                <app-set-row label="Budget cap" [dirty]="s.budgetCapUsd !== D.budgetCapUsd" (reset)="store.set({ budgetCapUsd: D.budgetCapUsd })">
                  <ng-container row-help>USD ceiling for AI git actions. At the cap, AI variants disable — native actions stay fully usable. 0 = no cap.</ng-container>
                  <div class="set-ctl tight">
                    <span class="set-unit">$</span>
                    <kj-number-input class="set-num-cap" [kjMin]="0" [kjStep]="1" [kjAllowDecimals]="true"
                      [kjValue]="s.budgetCapUsd" (kjValueChange)="setBudget('budgetCapUsd', $event)" kjAriaLabel="Budget cap in USD" />
                  </div>
                </app-set-row>
                <app-set-row label="Confirm above" [dirty]="s.confirmAboveUsd !== D.confirmAboveUsd" (reset)="store.set({ confirmAboveUsd: D.confirmAboveUsd })">
                  <ng-container row-help>AI actions estimated above this amount need a confirming second click. 0 = never confirm.</ng-container>
                  <div class="set-ctl tight">
                    <span class="set-unit">$</span>
                    <kj-number-input class="set-num-cap" [kjMin]="0" [kjStep]="0.1" [kjAllowDecimals]="true"
                      [kjValue]="s.confirmAboveUsd" (kjValueChange)="setBudget('confirmAboveUsd', $event)" kjAriaLabel="Confirm above USD" />
                  </div>
                </app-set-row>
              </orr-set-group>
              }

              <orr-set-group heading="Default agent">
                <app-set-row label="Default tool" [wide]="true" [dirty]="s.defaultTool !== D.defaultTool" (reset)="store.set({ defaultTool: D.defaultTool })">
                  <ng-container row-help>Used when you spawn without picking one. Pick an agent to configure its model, effort and executable path below.</ng-container>
                  <div class="tool-tiles">
                    @for (tl of tools; track tl.id) {
                      @let e = runtime.detection(tl.id);
                      @let checking = runtime.detectionPending(tl.id);
                      @let runnable = e?.status === 'ok';
                      @let broken = e?.status === 'error';
                      @let on = s.defaultTool === tl.id;
                      <!-- "checking" is NOT a verdict: until the backend probe
                           answers, this tile must not dim, badge or warn — a
                           guess drawn in the "not found" style is read as fact. -->
                      <button type="button" class="tool-tile set-tool" [attr.aria-pressed]="on"
                        [class.on]="on" [class.warn]="on && !runnable && !checking" [class.off]="!runnable && !on && !checking"
                        [title]="checking ? 'Checking your PATH for this binary…' : (runnable ? e?.path : (broken ? reasonOf(e) : 'Not installed — locate it below'))"
                        (click)="store.set({ defaultTool: tl.id })">
                        <orr-tool-badge [tool]="tl.id" [size]="22" />
                        <div class="tn">{{ tl.name }}</div>
                        <div class="ts">
                          @if (checking) {
                            <orr-spinner size="sm" [label]="'Checking whether ' + tl.name + ' is installed'" />checking…
                          } @else if (runnable) {
                            <orr-dot state="done" size="sm" />detected{{ e?.version ? ' · v' + e?.version : '' }}
                          } @else if (broken) {
                            <span style="color:var(--set-amber)">can’t run</span>
                          } @else { not installed }
                        </div>
                        <!-- The backend already knows WHY (timed out / couldn't
                             launch / exited N + stderr). Burying that in the
                             [title] made a failing tool look like a mystery, so
                             the reason is on the tile; the tooltip keeps the
                             untruncated text for the tail a 3-line clamp eats. -->
                        @if (broken) { <div class="ts rz" [title]="reasonOf(e)">{{ reasonOf(e) }}</div> }
                        @if (on) { <span class="pick"><orr-icon size="sm" name="check" /></span> }
                        @if (checking) {
                          <span class="nf o-badge o-badge--neutral">checking</span>
                        } @else if (!runnable && !on) {
                          <span class="nf o-badge" [class.o-badge--neutral]="!broken" [class.o-badge--attn]="broken">{{ broken ? 'can’t run' : 'not found' }}</span>
                        }
                      </button>
                    }
                  </div>
                </app-set-row>

                <app-set-row [label]="'Executable · ' + modelTool().name" [wide]="true" [dirty]="s.toolPath[modelTool().id] !== undefined" (reset)="resetToolPath(modelTool().id)">
                  <ng-container row-help>Where Orrery launches <b style="color:var(--ink-3);font-weight:var(--fw-medium)">{{ modelTool().name }}</b> from — detected on your <code>PATH</code> at startup. Override it if the binary lives elsewhere or couldn’t run.</ng-container>
                  <app-runtime-row [toolId]="modelTool().id" [toolName]="modelTool().name" />
                </app-set-row>

                <app-set-row [label]="'Model · ' + modelTool().name" [dirty]="s.toolModel[modelTool().id] !== undefined" (reset)="store.setMap('toolModel', modelTool().id, null)">
                  <ng-container row-help>Aliases track the tool’s latest; full names pin a version. Free-text override — Enter to apply a custom id.</ng-container>
                  <div class="set-ctl">
                    @if (isCustomModel()) { <orr-badge>custom</orr-badge> }
                    <kj-combobox class="set-model-combo" [freeText]="true" placeholder="model-id…"
                      [value]="effModel()" (valueChange)="onModelChange($event)">
                      @for (m of modelChoices(); track m.id) {
                        <kj-combobox-option [value]="m.id">{{ m.label }}<span class="set-model-id">{{ m.id }}</span></kj-combobox-option>
                      }
                      <!-- A tool that CAN enumerate (pi, cursor) gets the probe's
                           own story — absent CLI vs. failed probe vs. signed out
                           all used to render as this one "doesn't expose a list"
                           line, which is only true for the curated tools. -->
                      <kj-combobox-empty>{{ modelTool().dynamicModels ? discoveryHint() : 'Custom — this CLI doesn’t expose a list. Enter applies the typed id.' }}</kj-combobox-empty>
                    </kj-combobox>
                  </div>
                </app-set-row>

                <app-set-row label="Reasoning effort" [dirty]="s.toolEffort[modelTool().id] !== undefined" (reset)="store.setMap('toolEffort', modelTool().id, null)">
                  <ng-container row-help>
                    @if (effortOptions(); as eo) { How hard the model thinks before acting — the levels <code>{{ effModel() }}</code> accepts. }
                    @else if (modelTool().effort) { <code>{{ effModel() }}</code> takes no effort setting. }
                    @else { {{ modelTool().name }} doesn’t expose an effort setting. }
                  </ng-container>
                  @if (effortOptions(); as eo) {
                    <orr-seg class="set-seg" label="Reasoning effort" [options]="segOf(eo)" [value]="effEffort()" (valueChange)="store.setMap('toolEffort', modelTool().id, $any($event))" />
                  } @else {
                    <span class="set-muted"><orr-icon name="dots" size="sm" />not supported</span>
                  }
                </app-set-row>

                <!-- per-model AI rates, scoped to the SELECTED agent's model
                     list (common budget caps stay in the group above) —
                     hidden while the cost kill switch is off -->
                @for (m of costEnabled ? toolRateModels() : []; track m) {
                  <app-set-row [label]="'rate · ' + m" [dirty]="rateDirty(m)" (reset)="resetRate(m)">
                    <ng-container row-help>$ per million tokens — in / out. Feeds the AI-action estimates for {{ modelTool().name }}.</ng-container>
                    <div class="set-ctl tight">
                      <kj-number-input class="set-num-rate" [kjMin]="0" [kjStep]="0.1" [kjAllowDecimals]="true"
                        [kjValue]="rateOf(m).in" (kjValueChange)="setRate(m, 'in', $event)" kjAriaLabel="input $/Mtok" />
                      <span class="set-unit">/</span>
                      <kj-number-input class="set-num-rate" [kjMin]="0" [kjStep]="0.1" [kjAllowDecimals]="true"
                        [kjValue]="rateOf(m).out" (kjValueChange)="setRate(m, 'out', $event)" kjAriaLabel="output $/Mtok" />
                    </div>
                  </app-set-row>
                }
              </orr-set-group>
            }

            <!-- ── Keymap (B6.2) ───────────────────────────────────────── -->
            @case ("keymap") {
              <orr-set-group>
                <app-set-row label="Preset" [dirty]="s.keymapPreset !== D.keymapPreset" (reset)="store.set({ keymapPreset: D.keymapPreset })">
                  <ng-container row-help>{{ registry.commands().length }} commands, read live from the registry. Your own bindings stay on top of either preset.</ng-container>
                  <orr-seg class="set-seg" data-testid="keymap-preset" label="Keymap preset" [options]="presetOptions" [value]="s.keymapPreset" (valueChange)="store.set({ keymapPreset: $any($event) })" />
                </app-set-row>
              </orr-set-group>
              @for (grp of keymapGroups(); track grp.name) {
                <orr-set-group [heading]="grp.name">
                  @for (cmd of grp.commands; track cmd.id) {
                    <app-set-row [label]="cmd.label" [dirty]="!!s.keymap[cmd.id] || s.keymapTerminal[cmd.id] !== undefined" (reset)="resetKeymapRow(cmd.id)">
                      <ng-container row-help>
                        @if (capturing() === cmd.id) {
                          press the new chord — Esc cancels, Backspace unbinds
                        } @else if (conflictOf(cmd)) {
                          also bound to "{{ conflictOf(cmd) }}"
                        } @else if (cmd.terminal && ttyConflict(cmd)) {
                          in terminals this steals {{ kbdChip(cmd.kbd!) }} from {{ ttyConflict(cmd) }}
                        }
                      </ng-container>
                      @if (cmd.kbd) {
                        <kj-button kjVariant="outline" kjSize="xs" class="set-tty"
                          [kjPressed]="!!cmd.terminal"
                          (click)="toggleTerminal(cmd)"
                          [title]="cmd.terminal
                            ? 'Fires inside a focused terminal (stolen from the shell/TUI) — click to hand it back'
                            : 'Flows to the shell/TUI inside a terminal — click to make it fire in the app instead'"
                        ><orr-icon name="terminal" size="sm" />tty</kj-button>
                      }
                      <kj-button [kjVariant]="conflictOf(cmd) ? 'danger-soft' : 'outline'" kjSize="xs" class="set-kbd"
                        [kjPressed]="capturing() === cmd.id"
                        (click)="startCapture(cmd.id)"
                        [title]="'Click, then press the new shortcut'"
                      >@if (capturing() === cmd.id) { recording… } @else if (cmd.kbd) { <span class="set-chord">{{ kbdChip(cmd.kbd) }}</span> } @else { <span class="set-unbound">unassigned</span> }</kj-button>
                    </app-set-row>
                  }
                </orr-set-group>
              }
            }

            <!-- ── Orrery Cloud (platform plan 05) ─────────────────────── -->
            @case ("cloud") {
              <orr-set-group heading="Sign-in">
                <app-cloud-sign-in />
              </orr-set-group>
              @if (cloud.signedIn()) {
                <orr-set-group heading="Connection">
                  @let ln = cloud.link();
                  <app-set-row label="Orrery Cloud">
                    <ng-container row-help>
                      <span data-testid="set-cloud-link" [attr.data-state]="ln.state">{{ linkHint(ln) }}</span>
                    </ng-container>
                    @if (ln.state === 'unreachable') {
                      <kj-button kjVariant="outline" kjSize="sm" data-testid="set-cloud-retry" (click)="cloud.retryLink()"><orr-icon name="refresh" size="sm" />Retry now</kj-button>
                    } @else if (ln.state === 'sign_in_again') {
                      <kj-button kjVariant="outline" kjSize="sm" (click)="cloud.signOut()">Sign in again</kj-button>
                    }
                  </app-set-row>
                  <app-cloud-join-prompt />
                  <app-set-row label="Use this computer as a machine in Cloud" [dirty]="s.cloudUseThisComputer !== D.cloudUseThisComputer" (reset)="store.set({ cloudUseThisComputer: D.cloudUseThisComputer })">
                    <ng-container row-help>
                      @if (cloud.status()?.joined) {
                        This computer is a machine in Cloud: its sessions show on your other screens. Turning this off stops nothing; remove the machine in Cloud to leave.
                      } @else {
                        Joins this computer's node to Cloud once (<code>orrery node join</code>), then restarts it so it dials the relay.
                      }
                    </ng-container>
                    <kj-toggle appearance="switch" ariaLabel="Use this computer as a machine in Cloud" data-testid="set-cloud-join" [pressed]="s.cloudUseThisComputer === true || !!cloud.status()?.joined" (pressedChange)="cloudJoin.choose($event)" />
                  </app-set-row>
                </orr-set-group>
                <orr-set-group heading="Machines">
                  <app-cloud-machines [attachable]="false" />
                </orr-set-group>
              }
            }

            <!-- ── Permissions & safety ────────────────────────────────── -->
            @case ("perms") {
              <orr-set-group heading="Auto-approve policy">
                @for (tl of detectedTools(); track tl.id) {
                  @let val = approveOf(tl.id);
                  <app-set-row [label]="tl.name" [dirty]="val !== 'off'" (reset)="resetApprove(tl.id)">
                    <ng-container row-help>{{ approveHelp(val) }}</ng-container>
                    <orr-seg class="set-seg set-approve" label="Auto-approve policy" [options]="approveSeg" [value]="val" (valueChange)="pickPolicy(tl.id, $any($event))" />
                  </app-set-row>
                  @if (confirm()?.tool === tl.id) {
                    <div class="set-danger">
                      <div class="set-danger-h"><orr-icon name="flag" />Allow {{ tl.name }} to run <b style="color:inherit">everything</b>?</div>
                      <div class="set-danger-b">
                        Auto-approving <b>every</b> command lets {{ tl.name }} run destructive operations —
                        <code>rm&nbsp;-rf</code>, force-push, network calls — with no prompt.
                        Recommended only for fully sandboxed worktrees.
                      </div>
                      <div class="set-danger-act">
                        <kj-button kjVariant="outline" (click)="cancelEverything(tl.id)">Cancel</kj-button>
                        <kj-button kjVariant="danger" (click)="confirm.set(null)"><orr-icon name="flag" size="sm" />Enable “Everything”</kj-button>
                      </div>
                    </div>
                  }
                }
              </orr-set-group>

              <orr-set-group heading="Remote approval">
                <app-set-row label="Approve from notifications" [dirty]="s.remoteApproval !== D.remoteApproval" (reset)="store.set({ remoteApproval: D.remoteApproval })">
                  <ng-container row-help>Answer permission prompts straight from OS notifications.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Approve from notifications" [pressed]="s.remoteApproval" (pressedChange)="store.set({ remoteApproval: $event })" />
                </app-set-row>
              </orr-set-group>

              <!-- ── Diagnostics (A0.7 raw emit trace) ──────────────────── -->
              <orr-set-group heading="Diagnostics">
                <app-set-row label="Raw emit trace" [dirty]="s.telemetryRawTrace !== D.telemetryRawTrace" (reset)="store.set({ telemetryRawTrace: D.telemetryRawTrace })">
                  <ng-container row-help>Records one line per backend event (timestamp, name, byte count — never contents) to app-data/telemetry. Auto-stops after 30 min or 200 MB; a status-bar chip shows while it records.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Raw emit trace" [pressed]="s.telemetryRawTrace" (pressedChange)="setRawTrace($event)" />
                </app-set-row>
              </orr-set-group>
            }

            <!-- ── Notifications ───────────────────────────────────────── -->
            @case ("notif") {
              @let off = !s.osNotifications;
              <orr-set-group heading="Delivery">
                <app-set-row label="Native OS notifications" [dirty]="s.osNotifications !== D.osNotifications" (reset)="store.set({ osNotifications: D.osNotifications })">
                  <ng-container row-help>Off keeps all alerts inside the app only.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Native OS notifications" [pressed]="s.osNotifications" (pressedChange)="store.set({ osNotifications: $event })" />
                </app-set-row>
              </orr-set-group>

              <orr-set-group heading="Events">
                @for (ev of events; track ev.k) {
                  <app-set-row [label]="ev.label" [disabled]="off" [dirty]="s.events[ev.k] !== D.events[ev.k]" (reset)="store.setEvent(ev.k, D.events[ev.k])">
                    <ng-container row-help>{{ ev.help }}</ng-container>
                    <kj-toggle appearance="switch" [ariaLabel]="ev.label" [pressed]="s.events[ev.k]" [disabled]="off" (pressedChange)="store.setEvent(ev.k, $event)" />
                  </app-set-row>
                }
              </orr-set-group>

              <orr-set-group heading="Sound">
                <app-set-row label="Play sound" [disabled]="off" [dirty]="s.sound !== D.sound" (reset)="store.set({ sound: D.sound })">
                  <ng-container row-help>A short cue when a notification fires.</ng-container>
                  <kj-toggle appearance="switch" ariaLabel="Play sound" [pressed]="s.sound" [disabled]="off" (pressedChange)="store.set({ sound: $event })" />
                </app-set-row>
                <app-set-row label="Cue &amp; volume"
                  [disabled]="off || !s.sound"
                  [dirty]="s.soundName !== D.soundName || s.volume !== D.volume"
                  (reset)="store.set({ soundName: D.soundName, volume: D.volume })"
                >
                  <ng-container row-help>Notification tone and loudness.</ng-container>
                  <div class="set-ctl">
                    <orr-select [value]="s.soundName" [options]="soundOptions" (valueChange)="store.set({ soundName: $event })" />
                    <kj-button kjVariant="outline" kjSize="icon" class="set-play" title="Send a test notification" kjAriaLabel="Send a test notification" (click)="previewCue()">
                      <orr-icon name="play" size="sm" />
                    </kj-button>
                    <orr-icon name="volume" size="sm" color="var(--ink-4)" />
                    <kj-slider class="set-slider" [kjMin]="0" [kjMax]="100" [kjValue]="s.volume" (kjValueChange)="store.set({ volume: $event })" kjAriaLabel="Notification volume" />
                    <span class="tnum set-vol">{{ s.volume }}%</span>
                  </div>
                </app-set-row>
              </orr-set-group>
            }
          }
        </div>

        <div class="o-dialog__foot">
          @if (store.anyDirty()) {
            <span class="reset-all"><kj-button kjVariant="ghost" kjSize="xs" (click)="resetAll()"><orr-icon name="refresh" size="sm" />Reset all to defaults</kj-button></span>
          } @else {
            <span class="meta set-instant"><orr-dot state="online" />Changes apply instantly</span>
          }
          <span class="set-sp"></span>
          <kj-button kjVariant="outline" (click)="close()">Cancel</kj-button>
          <kj-button kjVariant="default" (click)="close()"><orr-icon name="check" size="sm" />Done</kj-button>
        </div>
      </div>
    </div>
  `,
  styles: [
    `
/* Settings-only bits inside the shared .set-modal frame (styles.css). */
.set-ctl{display:flex;align-items:center;gap:var(--sp-4);}
.set-ctl.tight{gap:var(--sp-3);}
.set-col{display:flex;flex-direction:column;gap:var(--sp-3);width:100%;}
.set-unit{color:var(--ink-4);}
.set-vol{font-size:var(--fs-meta);color:var(--ink-3);min-width:calc(var(--sp-10) + var(--sp-1));text-align:right;}
.set-unbound{color:var(--ink-4);}
/* the chord on its capture button: a quiet inline hint (mono, no box) */
.set-chord{font-family:var(--font-mono);font-size:var(--fs-tag);color:var(--ink-2);}
.set-warn{margin-top:var(--sp-1);}

/* model combobox / numeric fields / volume slider: widths on the hosts */
.set-model-combo{min-width: round(calc(186px * var(--density)), 1px);}
.set-model-id{margin-left:auto;padding-left:var(--sp-5);font-size:var(--fs-meta);color:var(--ink-4);font-family:var(--font-mono);}
.set-num-cap{display:inline-block;width: round(calc(120px * var(--density)), 1px);}
.set-num-rate{display:inline-block;width: round(calc(96px * var(--density)), 1px);}
.set-slider{display:inline-block;width: round(calc(128px * var(--density)), 1px);}

/* branch template + path fields: .o-input boxes holding a glyph */
.set-text{display:flex;align-items:center;gap:var(--sp-3);max-width: round(calc(320px * var(--density)), 1px);cursor:text;}
.set-text input{flex:1;min-width:0;border:0;outline:none;background:transparent;color:inherit;font:inherit;padding:0;}
.set-text orr-icon,.set-path orr-icon{color:var(--ink-4);flex:none;}
.set-preview{display:flex;align-items:center;gap:var(--sp-3);}
.set-preview b{color:var(--ink-2);font-weight:var(--fw-medium);}
.set-pathrow{width: round(calc(300px * var(--density)), 1px);}
.set-path{flex:1;min-width:0;display:flex;align-items:center;gap:var(--sp-3);color:var(--ink-2);}

/* tool tiles: the shared .tool-tile card (styles.css, T00); only this call
   site's states and corner marks live here */
.set-tool.off{opacity:.55;}
.set-tool.warn{border-color:color-mix(in oklch,var(--set-amber),transparent 50%);
  background:color-mix(in oklch,var(--set-amber),transparent 90%);}
.set-tool.warn .pick{color:var(--set-amber);}
.set-tool .ts{display:flex;align-items:center;gap:var(--sp-2);}
.set-tool .pick{position:absolute;top:var(--sp-3);right:var(--sp-3);display:grid;place-items:center;color:var(--ui-ink);}
.set-tool .nf{position:absolute;top:var(--sp-3);right:var(--sp-3);font-size:var(--fs-micro);
  max-width:calc(100% - var(--sp-9));overflow:hidden;text-overflow:ellipsis;}
.set-tool .ts.rz{white-space:normal;overflow:hidden;text-overflow:clip;font-size:var(--fs-micro);line-height:1.35;
  color:var(--set-amber);display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;}
.set-muted{font-size:var(--fs-meta);color:var(--ink-4);display:inline-flex;align-items:center;gap:var(--sp-3);}

/* update available (T00: .o-banner--accent, padding 15, column, gap 13) */
.set-upd{width:100%;flex-direction:column;align-items:stretch;gap:calc(var(--sp-6) + 1px);padding:calc(var(--sp-6) + var(--sp-1) + 1px);}
.set-upd-top{display:flex;align-items:center;gap:calc(var(--sp-5) + 1px);}
.set-upd-ic{width:var(--sp-11);height:var(--sp-11);flex:none;display:grid;place-items:center;border-radius:var(--r-md);background:var(--ui-sel);color:var(--ui-ink);}
.set-upd-tt{flex:1;min-width:0;}
.set-upd-tt .u1{color:var(--ink);display:flex;align-items:center;gap:var(--sp-4);}
.set-upd-tt .u2{color:var(--ink-3);font-size:var(--fs-badge);font-variant-numeric:tabular-nums;}
.set-upd-ver{font-size:var(--fs-md);color:var(--ui-ink);font-weight:var(--fw-strong);}
.set-upd-notes{align-self:flex-start;}
.set-upd-act{display:flex;gap:var(--sp-4);}
.set-upd-prog{display:flex;flex-direction:column;gap:var(--sp-3);}
.set-upd-stage{font-family:var(--font-mono);font-size:var(--fs-badge);color:var(--ink-3);font-variant-numeric:tabular-nums;}

/* danger confirm ("Everything") */
.set-danger{margin-top:var(--sp-6);width:100%;padding:var(--sp-6);border-radius:var(--r-lg);display:flex;flex-direction:column;gap:var(--sp-5);
  border:1px solid var(--set-danger);background:color-mix(in oklch,var(--set-danger),transparent 90%);
  box-shadow:0 0 0 3px color-mix(in oklch,var(--set-danger),transparent 88%);}
.set-danger-h{display:flex;align-items:center;gap:var(--sp-4);color:var(--set-danger);font-weight:var(--fw-medium);}
.set-danger-b{color:var(--ink-2);line-height:1.55;}
.set-danger-b b{color:var(--ink);font-weight:var(--fw-medium);}
.set-danger-act{display:flex;gap:var(--sp-4);justify-content:flex-end;}
    `,
  ],
})
export class SettingsModalComponent {
  /** Cost kill switch — hides the budget group + per-model rate rows. */
  readonly costEnabled = COST_FEATURES_ENABLED;
  readonly store = inject(SettingsStore);
  readonly runtime = inject(AgentRuntimeService);
  private readonly catalog = inject(ModelCatalogService);
  readonly version = inject(VersionService);
  private readonly bridge = inject(BRIDGE);
  private readonly alerts = inject(NotificationAlertService);
  private readonly diag = inject(DiagnosticsService);
  readonly registry = inject(CommandRegistryService);

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      // Esc / outside-click dismiss the overlay, not the store — run the same
      // teardown (revert a pending danger confirm, stop a keymap recorder,
      // clear the store flag) whichever side closed it.
      this.close();
    });
    // Agent defaults renders a runtime row per tool and gates the default-tool
    // list on `toolAvailable` — neither has an answer until a sweep runs, and
    // boot no longer starts one. Idempotent, so reopening costs nothing.
    this.runtime.ensureDetections();
    // Tools that enumerate their own models (pi `--list-models`) feed the model
    // combobox from that probe — kick it once per session on open.
    for (const t of AGENT_TOOLS) if (t.dynamicModels) this.catalog.load(t.id);
  }

  // ---- Keymap (B6.2) ----
  /** Command id currently recording a new chord (null = not recording). */
  readonly capturing = signal<string | null>(null);
  readonly kbdChip = kbdLabel;
  readonly presetOptions = (Object.keys(PRESET_LABEL) as (keyof typeof PRESET_LABEL)[]).map((value) => ({ value, label: PRESET_LABEL[value] }));
  readonly cloud = inject(CloudService);
  readonly cloudJoin = inject(CloudJoinService);
  readonly linkHint = linkHint;

  /** Registry commands by group, in registry order — the effective kbd on each
   *  row already includes any override (the registry applies the keymap). */
  readonly keymapGroups = computed(() => {
    const groups = new Map<string, { name: string; commands: AppCommand[] }>();
    for (const c of this.registry.commands()) {
      if (!groups.has(c.group)) groups.set(c.group, { name: c.group, commands: [] });
      groups.get(c.group)!.commands.push(c);
    }
    return [...groups.values()];
  });

  /** Toggle "fires inside a terminal"; landing back on the default clears the
   *  override so the row's dirty dot means what it says. */
  toggleTerminal(cmd: AppCommand): void {
    const next = !cmd.terminal;
    this.store.setKeymapTerminal(cmd.id, next === terminalDefaultOf(cmd) ? null : next);
  }

  resetKeymapRow(id: string): void {
    this.store.setKeymapEntry(id, null);
    this.store.setKeymapTerminal(id, null);
  }

  /** Advisory: what a stolen chord means to the program INSIDE the terminal.
   *  Curated, not detected — we cannot know what a PTY program really binds;
   *  this table names the well-known collisions so the toggle is informed. */
  ttyConflict(cmd: AppCommand): string | null {
    return TUI_BINDINGS[cmd.kbd?.toLowerCase() ?? ""] ?? null;
  }

  /** Another command sharing this one's effective binding, for the warn hint. */
  conflictOf(cmd: AppCommand): string | null {
    if (!cmd.kbd) return null;
    const k = cmd.kbd.toLowerCase();
    const other = this.registry
      .commands()
      .find((c) => c.id !== cmd.id && c.scope === cmd.scope && (c.kbd?.toLowerCase() === k || c.kbdAlt?.toLowerCase() === k));
    return other?.label ?? null;
  }

  /** Record the next chord for `id`. The registry's dispatcher is gated off
   *  via `captureMode` for the duration, so the chord being recorded cannot
   *  simultaneously RUN the command it currently belongs to. */
  startCapture(id: string): void {
    if (this.capturing()) this.stopCapture();
    this.capturing.set(id);
    this.registry.captureMode.set(true);
    const h = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        this.stopCapture();
        return;
      }
      if (e.key === "Backspace" || e.key === "Delete") {
        this.store.setKeymapEntry(id, null);
        this.stopCapture();
        return;
      }
      const b = bindingFromEvent(e);
      if (!b) return; // modifier-only / unmodified key — keep recording
      this.store.setKeymapEntry(id, b);
      this.stopCapture();
    };
    this.captureHandler = h;
    window.addEventListener("keydown", h, true);
  }
  private captureHandler: ((e: KeyboardEvent) => void) | null = null;
  private stopCapture(): void {
    if (this.captureHandler) window.removeEventListener("keydown", this.captureHandler, true);
    this.captureHandler = null;
    this.capturing.set(null);
    this.registry.captureMode.set(false);
  }

  /** "Play" on the Cue & volume row: a full test notification (toast + cue)
   *  exactly as the current settings would deliver a real one. */
  previewCue(): void {
    this.alerts.preview();
  }

  readonly tools = AGENT_TOOLS;
  readonly sections = SECTIONS;
  readonly subs = SUBS;
  readonly events = EVENTS;
  readonly soundOptions: string[] = [...SOUND_OPTIONS];
  readonly releasesUrl = RELEASES_URL;
  readonly D = settingsDefaults();
  readonly channelOptions: SegOption[] = [
    { value: "stable", label: "stable" },
    { value: "beta", label: "beta" },
  ];
  readonly policyOptions: SegOption[] = [
    { value: "auto", label: "Auto-install" },
    { value: "notify", label: "Notify only" },
    { value: "manual", label: "Manual" },
  ];
  readonly approveOptions: SegOption[] = [
    { value: "off", label: "Off" },
    { value: "allowlist", label: "Allowlist only" },
    { value: "everything", label: "Everything" },
  ];
  /** The approve seg: "Everything" carries the flag glyph (danger). */
  readonly approveSeg: SegOption[] = this.approveOptions.map((o) => (o.value === "everything" ? { ...o, icon: "flag" } : o));
  /** Plain string levels → seg options. */
  segOf(levels: readonly string[]): SegOption[] {
    return levels.map((v) => ({ value: v, label: v }));
  }

  /** ↑ / ↓ walk the nav sections (the tablist pattern). */
  navKey(e: KeyboardEvent): void {
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const ids = SECTIONS.map((x) => x.id);
    const next = ids[(ids.indexOf(this.section()) + step + ids.length) % ids.length];
    this.selectSection(next);
    const list = e.currentTarget as HTMLElement;
    requestAnimationFrame(() => list.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  }

  readonly section = signal<SettingsSection>(this.store.openSection());
  readonly confirm = signal<{ tool: string; prev: AutoApprovePolicy } | null>(null);

  readonly current = computed(() => SECTIONS.find((x) => x.id === this.section()) ?? SECTIONS[0]);
  /** The tool whose model/effort the Agent section edits — the picked default
   *  tool, falling back to the first curated one (design parity). */
  readonly modelTool = computed(
    () => AGENT_TOOLS.find((t) => t.id === this.store.settings().defaultTool) ?? AGENT_TOOLS[0],
  );
  readonly effModel = computed(() => effectiveModel(this.store.settings(), this.modelTool().id));
  readonly effEffort = computed(() => effectiveEffort(this.store.settings(), this.modelTool().id));
  /** Effort levels the EFFECTIVE model accepts (per model, not per tool:
   *  Haiku offers none, Opus 4.6 no `xhigh`); null hides the tray. */
  readonly effortOptions = computed<string[] | null>(() => {
    const e = effortLevelsFor(this.modelTool(), this.effModel());
    return e ? e : null;
  });
  /** The effective model isn't in the curated list — a free-text override. */
  readonly isCustomModel = computed(() => !modelOption(this.modelTool(), this.effModel()));
  /** Options for the model combobox: for a tool that enumerates its own models
   *  (pi `--list-models`, `cursor-agent models`) whatever its CLI reported, and
   *  the curated catalog whenever that probe is empty or failed. Free-text entry
   *  stays available either way. */
  readonly modelChoices = computed<{ id: string; label: string }[]>(() => {
    const tool = this.modelTool();
    if (tool.dynamicModels) {
      const probed = this.catalog.models(tool.id);
      if (probed.length) return probed.map((id) => ({ id, label: id }));
    }
    return tool.models;
  });
  /** Why the SELECTED tool's dynamic picker is empty — probing / CLI absent /
   *  probe failed / ran fine but signed out. See `modelDiscoveryHint`. */
  readonly discoveryHint = computed(() => {
    const tool = this.modelTool();
    return modelDiscoveryHint(tool, {
      probed: this.catalog.isProbed(tool.id),
      error: this.catalog.error(tool.id),
      empty: !this.catalog.models(tool.id).length,
      detection: this.runtime.detection(tool.id),
    });
  });
  /** The backend's actionable explanation for an `error` tool, verbatim. The
   *  fallback only covers a backend that forgot to send one — never invent a
   *  cause, since "needs path" was wrong exactly when it mattered. */
  reasonOf(e: ToolDetection | null | undefined): string {
    return e?.reason?.trim() || "found, but it wouldn’t run — set its path below";
  }
  readonly detectedTools = computed(() => AGENT_TOOLS.filter((t) => this.runtime.toolAvailable(t.id)));
  readonly branchPreview = computed(() => {
    const s = this.store.settings();
    const d = new Date();
    const mmdd = String(d.getMonth() + 1).padStart(2, "0") + String(d.getDate()).padStart(2, "0");
    const out = s.branchTemplate
      .replace(/\{name\}/g, "fix-login")
      .replace(/\{tool\}/g, s.defaultTool || "claude")
      .replace(/\{date\}/g, mmdd);
    return out || "—";
  });

  // ── shell ──
  selectSection(id: SettingsSection): void {
    this.section.set(id);
  }
  close(): void {
    this.stopCapture(); // a dangling recorder would keep eating keystrokes
    // A pending danger confirm means "Everything" was applied optimistically
    // but never confirmed — closing (Esc / backdrop / Cancel / Done) must not
    // leave the bypass enabled silently. Same revert as the confirm's Cancel.
    const c = this.confirm();
    if (c) {
      this.store.setMap("autoApprove", c.tool, c.prev);
      this.confirm.set(null);
    }
    this.store.closeModal();
  }

  // ── updates ──
  lastChecked(): string {
    const ts = this.store.lastCheckedAt();
    if (ts === null) return "—";
    const m = Math.round((Date.now() - ts) / 60_000);
    if (m < 1) return "just now";
    if (m < 60) return `${m}m ago`;
    return `${Math.round(m / 60)}h ago`;
  }
  /** Download fraction as a whole percent for the update card. */
  installPct(): number {
    return Math.round(this.store.installProgress() * 100);
  }
  /** Progress-bar value: null (indeterminate stripe) once the installer runs. */
  installBarValue(): number | null {
    return this.store.installPhase() === "installing" ? null : this.installPct();
  }
  /** "Read release notes": open the in-app What's New digest (it carries a
   *  "View full changelog" link to the releases page). */
  openWhatsNew(e: Event): void {
    e.preventDefault();
    this.store.openWhatsNew();
  }

  /** "Open log file": reveal the rolling diagnostics log in the OS handler. */
  openLog(): void {
    this.diag.openLog();
  }

  // ── agent defaults ──
  async browse(): Promise<void> {
    try {
      const dir = await this.bridge.pickDirectory(this.store.settings().worktreeRoot || undefined);
      if (dir) this.store.set({ worktreeRoot: dir });
    } catch {
      /* picker unavailable (plain browser) — ignore */
    }
  }

  /** Pick the default folder the add-project picker opens in. */
  async browseProjects(): Promise<void> {
    try {
      const dir = await this.bridge.pickDirectory(this.store.settings().projectsRoot || undefined);
      if (dir) this.store.set({ projectsRoot: dir });
    } catch {
      /* picker unavailable (plain browser) — ignore */
    }
  }

  /** Clear a tool's manual path override and re-detect it on PATH. */
  resetToolPath(id: string): void {
    this.store.setMap("toolPath", id, null);
    void this.runtime.refreshDetections();
  }

  /** Combobox commit (curated pick or free-text Enter) → per-tool override. */
  onModelChange(v: unknown): void {
    const m = String(v ?? "").trim();
    if (m) this.store.setMap("toolModel", this.modelTool().id, m);
  }

  // ── AI cost & budget (A4.3 / A4.4) ──
  /** The SELECTED tool's curated models (+ a custom effective model, so its
   *  rate stays editable) — the per-agent slice of the rate table. */
  readonly toolRateModels = computed(() => {
    const models = this.modelTool().models.map((m) => m.id);
    const eff = this.effModel();
    return models.includes(eff) ? models : [...models, eff];
  });
  rateOf(model: string): CostRate {
    return this.store.settings().costRates[model] ?? DEFAULT_RATES[model] ?? DEFAULT_RATES["default"];
  }
  rateDirty(model: string): boolean {
    return this.store.settings().costRates[model] !== undefined;
  }
  setRate(model: string, field: "in" | "out", v: number): void {
    if (!isFinite(v) || v < 0) return;
    const next: CostRate = { ...this.rateOf(model), [field]: v };
    const def = DEFAULT_RATES[model];
    const rates = { ...this.store.settings().costRates };
    // back at the built-in default → drop the override (absent = default)
    if (def && def.in === next.in && def.out === next.out) delete rates[model];
    else rates[model] = next;
    this.store.set({ costRates: rates });
  }
  resetRate(model: string): void {
    const rates = { ...this.store.settings().costRates };
    delete rates[model];
    this.store.set({ costRates: rates });
  }
  setBudget(key: "budgetCapUsd" | "confirmAboveUsd", v: number): void {
    if (!isFinite(v) || v < 0) return;
    this.store.set({ [key]: v });
  }

  /** Raw emit trace toggle (A0.7): flush immediately — the backend arms the
   *  trace inside `settings_set`, so the 300ms debounce would delay recording. */
  setRawTrace(on: boolean): void {
    this.store.set({ telemetryRawTrace: on });
    this.store.flush();
  }

  // ── permissions ──
  approveOf(tool: string): AutoApprovePolicy {
    return this.store.settings().autoApprove[tool] ?? "off";
  }
  approveHelp(val: AutoApprovePolicy): string {
    if (val === "off") return "Ask before every command.";
    if (val === "allowlist") return "Auto-run allowlisted commands; ask for the rest.";
    return "Run any command without asking.";
  }
  /** "Everything" applies immediately (instant-apply) but opens the danger
   *  confirm; Cancel reverts to the previous policy. */
  pickPolicy(tool: string, v: AutoApprovePolicy): void {
    if (v === "everything" && this.approveOf(tool) !== "everything") {
      this.confirm.set({ tool, prev: this.approveOf(tool) });
      this.store.setMap("autoApprove", tool, "everything");
      return;
    }
    if (this.confirm()?.tool === tool) this.confirm.set(null);
    this.store.setMap("autoApprove", tool, v);
  }
  cancelEverything(tool: string): void {
    const c = this.confirm();
    if (c?.tool === tool) this.store.setMap("autoApprove", tool, c.prev);
    this.confirm.set(null);
  }
  resetApprove(tool: string): void {
    if (this.confirm()?.tool === tool) this.confirm.set(null);
    this.store.setMap("autoApprove", tool, null);
  }

  // ── footer ──
  resetAll(): void {
    this.store.resetAll();
    this.confirm.set(null);
  }
}
