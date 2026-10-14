import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
} from "@angular/core";
import { OrrIconComponent } from "@orrery/ui";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { CommandRegistryService } from "../commands/command-registry.service";
import { ProjectActionsService } from "../projects/project-actions.service";
import { UiStore } from "../ui/ui.store";
import { MetricsStore } from "../metrics/metrics.store";
import { CostStore } from "../metrics/cost.store";
import { TelemetryStore } from "../metrics/telemetry.store";
import { DevPanelStore } from "../dev-tools/dev-panel.store";
import { VersionBadgeComponent } from "../shared/version-badge.component";
import { SettingsStore, worktreeRootLabel } from "../settings/settings.store";
import { DiagnosticsService } from "../shared/diagnostics.service";
import { ToolWindowStore } from "../tool-window/tool-window.store";
import { IndexChipComponent } from "../symbols/index-chip.component";
import { IndexStatusStore } from "../symbols/index-status.store";
import { LibSrcStore } from "../extensions/libsrc.store";
import { LspChipComponent } from "../lsp/lsp-chip.component";
import { LspStatusStore } from "../lsp/lsp-status.store";
import { OrchestratorHealthStore } from "./orchestrator-health.store";
import { fmtMem } from "../utils";
import { KjTooltipContent, KjTooltipTrigger } from "@kouji-ui/core";

@Component({
  selector: "app-status-bar",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, VersionBadgeComponent, IndexChipComponent, LspChipComponent, KjTooltipContent, KjTooltipTrigger],
  template: `
    <footer
      style="display:flex;align-items:center;gap:var(--sp-6);padding:0 round(calc(14px * var(--density)), 1px);background:var(--panel);border-top:1px solid var(--hair);color:var(--ink-3);font-size:var(--fs-badge)"
    >
      <span style="display:flex;gap:var(--sp-3);align-items:center">
        <span class="o-dot o-dot--running o-dot--pulse" style="background:var(--st-running)"></span
        >{{ running() }} running
      </span>
      <button type="button" class="sb-link sb-attn" (click)="openQueue()" title="Work the unblock queue">
        <span class="o-dot o-dot--blocked"></span>{{ blocked() }} need attention
      </button>
      <span class="mono tnum"
        >{{ projects.all().length }} projects ·
        {{ runtime.agents().length }} agents</span
      >
      <span style="display:flex;gap:var(--sp-2)"
        ><orr-icon size="md" name="folder" />{{
          worktreeRoot()
        }}</span
      >

      <!-- right cluster: the first member that actually renders carries
           margin-left:auto — no always-rendered spacer span needed -->
      @if (ui.toast()) {
        <span class="tnum" style="margin-left:auto;display:flex;gap:var(--sp-2);align-items:center">
          <span class="grad-ink" style="font-weight:var(--fw-medium)">{{ ui.toast() }}</span>
          <span style="color:var(--ink-4)">·</span>
        </span>
      }

      <!-- A0.7 visible indicator: the raw emit trace is recording (opt-in,
           auto-off after 30min/200MB) — click opens the Emits tab -->
      @if (telemetry.traceActive()) {
        <button type="button" class="sb-link sb-rec" [style.margin-left]="ui.toast() ? null : 'auto'" (click)="devPanel.openEmits()" title="Raw emit trace is recording (auto-off after 30min or 200MB) — click to open the Emits panel">
          <span class="sb-recdot"></span>TRACE
        </button>
      }

      <!-- open the rolling diagnostics log file -->
      <button type="button" class="sb-link" [style.margin-left]="ui.toast() || telemetry.traceActive() ? null : 'auto'" (click)="diag.openLog()" title="Open log file">
        <orr-icon [size]="13" name="file" />Logs
      </button>
      <span class="sb-sep">·</span>

      <!-- total Claude cost (ccusage); hover → rich kouji tooltip. hidden when unavailable -->
      @if (cost.cost()?.available) {
        <span
          class="cost-readout tnum"
          kjTooltipTrigger
          #costTip="kjTooltipTrigger"
          style="display:flex;gap:var(--sp-2);align-items:center;cursor:default"
        >
          <orr-icon size="md"
            name="sparkles"
            [color]="'var(--ui-ink)'"
          />\${{ cost.cost()!.totalCost.toFixed(2) }}
        </span>
        <kj-tooltip-content [kjFor]="costTip" kjSide="top" kjAlign="end">
          <span style="display:block;text-align:right">
            <span
              class="up"
              style="display:block;color:var(--ink-3)"
              >Total Claude cost</span
            >
            <span
              class="tnum"
              style="display:block;font-size:var(--fs-xl);font-weight:var(--fw-medium);color:var(--ink);line-height:1.35"
              >\${{ cost.cost()!.totalCost.toFixed(2) }}</span
            >
            <span style="display:block;font-size:var(--fs-meta);color:var(--ink-3)"
              >all usage · via ccusage</span
            >
          </span>
        </kj-tooltip-content>
      }

      <!-- T00 "orchestrator: healthy": the agent runtime answering + the process-tree
           job alive. Informational only (the template makes it a plain span); the
           reason for degraded / down rides in the tooltip. -->
      @if (orchestrator.health(); as h) {
        @if (cost.cost()?.available) { <span class="sb-sep">·</span> }
        <span class="sb-orch" [class.sb-orch--degraded]="h.status === 'degraded'" [class.sb-orch--down]="h.status === 'down'" [attr.data-status]="h.status" [title]="h.reason ?? 'The agent runtime is responding · ' + h.agents + ' agent' + (h.agents === 1 ? '' : 's') + ' live'">
          <orr-icon [size]="13" name="link" />orchestrator: {{ h.status }}
        </span>
        <span class="sb-sep">·</span>
      }

      <!-- M2/M3 chips (design LspCluster): the aggregate language-server chip
           + the transient symbol-index chip. The language-server marker is
           PERMANENT (user, 2026-09-12) and so is this cluster: a marker that
           disappears hides exactly the states worth seeing — a crash, a server
           that never came up. The index chip still renders only while an index
           runs. Sits between "logs" and the resources gauge (user, 2026-09-15:
           right next to resources, fit-content only) — the logs button is the
           right cluster's first member and carries the margin-left:auto. -->
      <span class="lsp-wrap">
        <app-lsp-chip />
        <app-index-chip />
      </span>

      <span class="sb-sep">·</span>
      <!-- T00: Orrery's memory · the agents' memory · CPU; the process tree lives in the dev console's Resources tab -->
      <button type="button" class="sb-link sb-mem mono tnum" (click)="devPanel.openResources()" [title]="'Orrery ' + appMem() + ' · agents ' + agentsMem() + ' · CPU ' + totalCpu() + '% — open the process tree'">
        <orr-icon [size]="13" name="cpu" />
        <span>{{ appMem() }}<span class="sb-sep"> · </span>{{ agentsMem() }}<span class="sb-sep"> · </span><span style="color:var(--ink-2)">{{ totalCpu() }}%</span></span>
      </button>
      <span class="sb-sep">·</span>

      <!-- the Dev console launches from here (Tweaks is a command: Show All Commands → Tweaks).
           data-dismiss-ignore keeps its mousedown from light-dismissing the panel it toggles. -->
      <button
        type="button"
        class="o-btn o-btn--outline o-btn--sm sb-dev"
        data-dismiss-ignore
        [attr.aria-pressed]="devPanel.open()"
        (click)="devPanel.toggle()"
        [title]="devPanel.alertCount() ? 'Dev console · ' + devPanel.alertCount() + ' perf alert' + (devPanel.alertCount() > 1 ? 's' : '') : 'Dev console'"
      >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="width:round(calc(11px * var(--density)), 1px);height:round(calc(11px * var(--density)), 1px)"><path d="M3 12h3l2.5-6 4 13 3-9 1.5 2H21" /></svg>
        Dev
        @if (devPanel.alertCount()) {
          <span class="sb-alertct tnum">{{ devPanel.alertCount() }}</span>
        }
      </button>

      <!-- app version + channel tag (DEV / BETA) → opens the release changelog -->
      <span class="sb-sep">·</span>
      <button type="button" class="sb-link" (click)="settings.openWhatsNew()" title="Release changelog · what's new">
        <app-version-badge variant="chip" class="tnum" />
      </button>
    </footer>
  `,
  styles: [
    `
      .gauge {
        font-size: inherit;
      }
      .gauge:hover {
        color: var(--ink-2) !important;
      }
      /* dvc-chipct (design orrery-v2): the Dev chip's red perf-alert pill */
      .sb-alertct {
        display: inline-grid;
        place-items: center;
        min-width: round(calc(15px * var(--density)), 1px);
        height: round(calc(14px * var(--density)), 1px);
        padding: 0 var(--sp-2);
        border-radius: 999px;
        background: var(--sem-del);
        color: var(--on-solid);
        font-size: var(--fs-micro);
        font-weight: var(--fw-strong);
        line-height: 1;
      }
      .sb-sep { color: var(--ink-4); }
      .sb-attn { color: var(--sem-del); }
      .sb-orch { display: flex; align-items: center; gap: var(--sp-2); }
      .sb-orch--degraded { color: var(--st-blocked); }
      .sb-orch--down { color: var(--sem-del); }
      .sb-dev { --btn-r: var(--r-pill); background: var(--panel-2); gap: round(calc(5px * var(--density)), 1px); }
      .sb-link {
        display: flex;
        align-items: center;
        gap: var(--sp-2);
        border: none;
        background: transparent;
        cursor: pointer;
        font-family: inherit;
        font-size: inherit;
        padding: 0;
        color: var(--ink-3);
      }
      .sb-link:hover {
        color: var(--ink-2);
      }
      .sb-rec {
        color: var(--st-blocked);
        font-weight: var(--fw-medium);
        letter-spacing: 0.06em;
      }
      .sb-recdot {
        width: var(--sp-3);
        height: var(--sp-3);
        border-radius: 50%;
        background: var(--st-blocked);
        animation: sbrec 1.5s ease-in-out infinite;
      }
      @keyframes sbrec {
        0%,
        100% {
          opacity: 1;
        }
        50% {
          opacity: 0.35;
        }
      }
    `,
  ],
})
export class StatusBarComponent {
  readonly runtime = inject(AgentRuntimeService);
  readonly orchestrator = inject(OrchestratorHealthStore);
  readonly projects = inject(ProjectActionsService);
  readonly ui = inject(UiStore);
  readonly metrics = inject(MetricsStore);
  readonly cost = inject(CostStore);
  readonly devPanel = inject(DevPanelStore);
  readonly settings = inject(SettingsStore);
  private readonly registry = inject(CommandRegistryService);
  /** Effective worktree root (settings override, else the app-data default). */
  readonly worktreeRoot = computed(() => worktreeRootLabel(this.settings.settings()));

  /** "N need attention" → the v2 peek queue, never a tab switch. */
  openQueue(): void {
    this.registry.open("peek");
  }
  readonly diag = inject(DiagnosticsService);
  readonly telemetry = inject(TelemetryStore);
  readonly toolWindow = inject(ToolWindowStore);
  readonly index = inject(IndexStatusStore);
  readonly lsp = inject(LspStatusStore);
  readonly libsrc = inject(LibSrcStore);

  readonly running = computed(
    () => this.runtime.agents().filter((a) => a.status === "running").length,
  );
  readonly blocked = computed(
    () => this.runtime.agents().filter((a) => a.status === "blocked").length,
  );

  // ---- gauge readout: AGENTS only (fed from the same subtree rollups the
  // Resources tree drills into — every non-"app", non-"lsp:" row is an agent
  // subtree; language servers ride along as `lsp:` rows and have their own
  // footer chip) ----
  private readonly agentProcs = computed(() =>
    (this.metrics.metrics()?.procs ?? []).filter((p) => p.id !== "app" && !p.id.startsWith("lsp:")),
  );
  readonly hasAgentProcs = computed(() => this.agentProcs().length > 0);
  // machine-relative %, to one decimal
  readonly agentsCpu = computed(
    () => Math.round(this.agentProcs().reduce((a, p) => a + p.cpu, 0) * 10) / 10,
  );
  readonly agentsMemBytes = computed(() =>
    this.agentProcs().reduce((a, p) => a + p.memBytes, 0),
  );
  readonly agentsMem = computed(() => fmtMem(this.agentsMemBytes()));
  private readonly appProc = computed(() => (this.metrics.metrics()?.procs ?? []).find((p) => p.id === "app") ?? null);
  readonly appMem = computed(() => fmtMem(this.appProc()?.memBytes ?? 0));
  /** Orrery + its agents, machine-relative, one decimal. */
  readonly totalCpu = computed(() => Math.round(((this.appProc()?.cpu ?? 0) + this.agentsCpu()) * 10) / 10);
}
