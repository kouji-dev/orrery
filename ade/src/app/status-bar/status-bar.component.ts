import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
} from "@angular/core";
import { CloudService } from "../cloud/cloud.service";
import { linkHint, linkLabel } from "../cloud/cloud-link";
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
import { DeckService } from "../deck/deck.service";
import { NeedsYouService } from "../needs-you/needs-you.service";
import { counted } from "../utils";
import { OrchestratorHealthStore } from "./orchestrator-health.store";

/** T00 footer figures: whole MB below a GB ("206 MB"), two decimals past it ("1.96 GB"). */
const fmtFoot = (bytes: number): string => {
  const mb = bytes / 1048576;
  return mb < 1024 ? `${Math.round(mb)} MB` : `${(mb / 1024).toFixed(2)} GB`;
};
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
      <span class="mono tnum">{{ stat() }}</span>
      <span style="display:flex;gap:var(--sp-2)"
        ><orr-icon size="md" name="folder" />{{
          worktreeRoot()
        }}</span
      >

      <!-- right cluster, T00 order: selected agent tok·$ · orchestrator · LSP cluster
           (language servers + symbol index with its 3px bar) · Logs · memory · Dev · version -->
      <span class="sb-right">
        @if (ui.toast()) {
          <span class="grad-ink" style="font-weight:var(--fw-medium)">{{ ui.toast() }}</span>
          <span class="sb-sep">·</span>
        }

        <!-- A0.7 visible indicator: the raw emit trace is recording (opt-in,
             auto-off after 30min/200MB) — click opens the Emits tab -->
        @if (telemetry.traceActive()) {
          <button type="button" class="sb-link sb-rec" (click)="devPanel.openEmits()" title="Raw emit trace is recording (auto-off after 30min or 200MB) — click to open the Emits panel">
            <span class="sb-recdot"></span>TRACE
          </button>
          <span class="sb-sep">·</span>
        }

        <!-- the selected agent's "12.3k tok · $0.42" (rail card data). The total
             Claude cost (ccusage) moves into its tooltip; without a session count it shows on its own. -->
        @if (agentCost(); as ac) {
          <span class="cost-readout tnum" data-testid="sb-agent-cost" kjTooltipTrigger #costTip="kjTooltipTrigger" style="cursor:default">{{ ac }}</span>
          <kj-tooltip-content [kjFor]="costTip" kjSide="top" kjAlign="end">
            <span style="display:block;text-align:right">
              <span class="up" style="display:block;color:var(--ink-3)">Tokens and cost · selected agent</span>
              <span class="tnum" style="display:block;font-size:var(--fs-xl);font-weight:var(--fw-medium);color:var(--ink);line-height:1.35">{{ ac }}</span>
              @if (cost.cost()?.available) {
                <span class="tnum" data-testid="sb-total-cost" style="display:block;font-size:var(--fs-meta);color:var(--ink-3)">Total Claude cost \${{ cost.cost()!.totalCost.toFixed(2) }} · all usage via ccusage</span>
              }
            </span>
          </kj-tooltip-content>
          <span class="sb-sep">·</span>
        } @else if (cost.cost()?.available) {
          <!-- no harness session selected: the total Claude cost keeps its place, as before -->
          <span class="cost-readout tnum" data-testid="sb-total-cost" title="Total Claude cost · all usage via ccusage" style="cursor:default">\${{ cost.cost()!.totalCost.toFixed(2) }}</span>
          <span class="sb-sep">·</span>
        }

        <!-- T00 "orchestrator: healthy": the agent runtime answering + the process-tree
             job alive. Informational only; the reason for degraded / down rides in the tooltip. -->
        @if (orchestrator.health(); as h) {
          <span class="sb-orch" [class.sb-orch--degraded]="h.status === 'degraded'" [class.sb-orch--down]="h.status === 'down'" [attr.data-status]="h.status" [title]="h.reason ?? 'The agent runtime is responding · ' + h.agents + ' agent' + (h.agents === 1 ? '' : 's') + ' live'">
            <orr-icon [size]="13" name="link" />orchestrator: {{ h.status }}
          </span>
          <span class="sb-sep">·</span>
        }

        <!-- the language-server marker is PERMANENT (user, 2026-09-12); the index chip
             (symbols indexing n/m + meter) renders only while an index runs -->
        <span class="lsp-wrap">
          <app-lsp-chip />
          <app-index-chip />
        </span>
        <span class="sb-sep">·</span>

        <!-- Plan 14 step 6: the one Cloud connection; click → Settings → Orrery Cloud -->
        <button type="button" class="sb-link sb-cloud" data-testid="sb-cloud" [attr.data-state]="cloud.link().state" (click)="settings.openModal('cloud')" [title]="cloudHint()">
          <orr-icon [size]="13" name="cloud" /><span class="sb-cloud-dot" aria-hidden="true"></span>{{ cloudLabel() }}
        </button>
        <span class="sb-sep">·</span>

        <!-- open the rolling diagnostics log file -->
        <button type="button" class="sb-link" (click)="diag.openLog()" title="Open log file">
          <orr-icon [size]="13" name="file" />Logs
        </button>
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
      <!-- send feedback (mailto: dialog), next to the version on the far right -->
      <button type="button" class="sb-link sb-feedback" (click)="ui.feedbackOpen.set(true)" title="Send feedback">
        <orr-icon [size]="13" name="chat" />Feedback
      </button>

      <button type="button" class="sb-link" (click)="settings.openWhatsNew()" title="Release changelog · what's new">
        <app-version-badge variant="chip" class="tnum" />
      </button>
      </span>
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
      .sb-right { margin-left: auto; display: flex; align-items: center; gap: var(--sp-6); }
      .sb-sep { color: var(--ink-4); }
      .sb-attn { color: var(--sem-del); }
      .sb-orch { display: flex; align-items: center; gap: var(--sp-2); }
      .sb-cloud-dot { width: var(--sp-3); height: var(--sp-3); border-radius: 50%; background: var(--ink-4); flex: none; }
      .sb-cloud[data-state="connected"] .sb-cloud-dot { background: var(--st-done); }
      .sb-cloud[data-state="connecting"] .sb-cloud-dot { background: var(--st-waiting); }
      .sb-cloud[data-state="unreachable"], .sb-cloud[data-state="sign_in_again"] { color: var(--st-blocked); }
      .sb-cloud[data-state="unreachable"] .sb-cloud-dot, .sb-cloud[data-state="sign_in_again"] .sb-cloud-dot { background: var(--st-blocked); }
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
  private readonly deck = inject(DeckService);
  /** The selected harness session's "12.3k tok · $0.42" (chat head); "" until it has a count. */
  /** Projects, and the sessions of the mode on screen (decision 0011 §2). */
  readonly stat = computed(() => {
    const sessions = this.deck.face() === "deck" ? this.deck.cards().length : this.runtime.agents().length;
    return `${counted(this.projects.all().length, "project")} · ${counted(sessions, "session")}`;
  });
  readonly agentCost = computed(() => this.deck.chatHead()?.head.cost ?? "");

  readonly cloud = inject(CloudService);
  /** Ticks each second while a retry is counted down, so "retry in 4s" moves. */
  private readonly now = signal(Date.now());
  readonly cloudLabel = computed(() => linkLabel(this.cloud.link(), this.now()));
  readonly cloudHint = computed(() => linkHint(this.cloud.link()));

  constructor() {
    let tick: ReturnType<typeof setInterval> | null = null;
    effect(() => {
      const counting = this.cloud.link().state === "unreachable";
      if (counting && !tick) tick = setInterval(() => this.now.set(Date.now()), 1000);
      if (!counting && tick) {
        clearInterval(tick);
        tick = null;
      }
      this.now.set(Date.now());
    });
    inject(DestroyRef).onDestroy(() => tick && clearInterval(tick));
  }

  private readonly needs = inject(NeedsYouService);
  /** Running: Agent mode's sessions in Agent mode, the CLI agents in IDE mode (decision 0011 §2). */
  readonly running = computed(() =>
    this.deck.face() === "deck"
      ? this.deck.cards().filter((c) => c.status === "running").length
      : this.runtime.agents().filter((a) => a.status === "running").length,
  );
  /** Needs attention: what the Needs-you panel lists, harness prompts included. */
  readonly blocked = computed(() => this.needs.count());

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
  readonly agentsMem = computed(() => fmtFoot(this.agentsMemBytes()));
  private readonly appProc = computed(() => (this.metrics.metrics()?.procs ?? []).find((p) => p.id === "app") ?? null);
  readonly appMem = computed(() => fmtFoot(this.appProc()?.memBytes ?? 0));
  /** Orrery + its agents, machine-relative, whole percent (T00 "17%"). */
  readonly totalCpu = computed(() => Math.round((this.appProc()?.cpu ?? 0) + this.agentsCpu()));
}
