import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { CommandRegistryService } from "../commands/command-registry.service";
import { DeckService } from "../deck/deck.service";
import { DevPanelStore } from "../dev-tools/dev-panel.store";
import { LibSrcStore } from "../extensions/libsrc.store";
import { LspStatusStore } from "../lsp/lsp-status.store";
import { CostStore } from "../metrics/cost.store";
import { MetricsStore } from "../metrics/metrics.store";
import { TelemetryStore } from "../metrics/telemetry.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { SettingsStore } from "../settings/settings.store";
import { DiagnosticsService } from "../shared/diagnostics.service";
import { VersionBadgeComponent } from "../shared/version-badge.component";
import { IndexChipComponent } from "../symbols/index-chip.component";
import { IndexStatusStore } from "../symbols/index-status.store";
import { LspChipComponent } from "../lsp/lsp-chip.component";
import { ToolWindowStore } from "../tool-window/tool-window.store";
import { UiStore } from "../ui/ui.store";
import { NeedsYouService } from "../needs-you/needs-you.service";
import { OrchestratorHealthStore } from "./orchestrator-health.store";
import { StatusBarComponent } from "./status-bar.component";
import { OrrIconComponent } from "@orrery/ui";

beforeAll(() => {
  try {
    TestBed.initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by another spec in this worker
  }
});
afterEach(() => TestBed.resetTestingModule());

@Component({ selector: "orr-icon", template: "", inputs: ["name", "size", "px", "color", "cls"] })
class IconStub {}
@Component({ selector: "app-lsp-chip", template: "<i data-k='lsp'></i>" })
class LspStub {}
@Component({ selector: "app-index-chip", template: "<i data-k='idx'></i>" })
class IdxStub {}
@Component({ selector: "app-version-badge", template: "<i data-k='ver'></i>", inputs: ["variant"] })
class VerStub {}

function mount(head: string | null, total: number | null) {
  const v = (x: unknown) => ({ useValue: x });
  TestBed.overrideComponent(StatusBarComponent, {
    remove: { imports: [OrrIconComponent, VersionBadgeComponent, IndexChipComponent, LspChipComponent] },
    add: { imports: [IconStub, LspStub, IdxStub, VerStub] },
  });
  TestBed.configureTestingModule({
    providers: [
      { provide: AgentRuntimeService, ...v({ agents: signal([]) }) },
      { provide: CommandRegistryService, ...v({}) },
      { provide: ProjectActionsService, ...v({ all: signal([]) }) },
      { provide: UiStore, ...v({ toast: signal(""), }) },
      { provide: MetricsStore, ...v({ metrics: signal({ procs: [{ id: "app", cpu: 4, memBytes: 206 * 1048576 }] }) }) },
      { provide: CostStore, ...v({ cost: signal(total === null ? null : { available: true, totalCost: total }) }) },
      { provide: TelemetryStore, ...v({ traceActive: signal(false) }) },
      { provide: DevPanelStore, ...v({ open: signal(false), alertCount: signal(2) }) },
      { provide: SettingsStore, ...v({ settings: signal({}) }) },
      { provide: DiagnosticsService, ...v({}) },
      { provide: ToolWindowStore, ...v({}) },
      { provide: IndexStatusStore, ...v({}) },
      { provide: LspStatusStore, ...v({}) },
      { provide: LibSrcStore, ...v({}) },
      { provide: NeedsYouService, ...v({ count: signal(1) }) },
      { provide: OrchestratorHealthStore, ...v({ health: signal({ status: "healthy", agents: 1, reason: null }) }) },
      { provide: DeckService, ...v({ face: signal("deck"), cards: signal([{ id: "h:1" }]), chatHead: signal(head === null ? null : { address: "a", head: { cost: head } }) }) },
    ],
  });
  const f = TestBed.createComponent(StatusBarComponent);
  f.detectChanges();
  return f.nativeElement as HTMLElement;
}

describe("StatusBarComponent right side (T00)", () => {
  it("orders tok·$ · orchestrator · LSP cluster · Logs · memory · Dev · version", () => {
    const el = mount("12.3k tok · $0.42", 9.5);
    const right = el.querySelector(".sb-right")!;
    const keys = [
      "[data-testid=sb-agent-cost]",
      ".sb-orch",
      "[data-k=lsp]",
      "[data-k=idx]",
      ".sb-link:not(.sb-mem)",
      ".sb-mem",
      ".sb-dev",
      "[data-k=ver]",
    ];
    const pos = keys.map((k) => {
      const n = right.querySelector(k);
      expect(n, k).not.toBeNull();
      return [...right.querySelectorAll("*")].indexOf(n!);
    });
    expect(pos).toEqual([...pos].sort((a, b) => a - b));
    expect(right.querySelector("[data-testid=sb-agent-cost]")!.textContent!.trim()).toBe("12.3k tok · $0.42");
    expect(right.textContent).toContain("Logs");
    expect(right.textContent).not.toContain("logs ");
    expect(right.textContent).toContain("206 MB");
  });

  it("shows nothing for the agent cost without a count", () => {
    const el = mount("", 9.5);
    expect(el.querySelector("[data-testid=sb-agent-cost]")).toBeNull();
    expect(el.querySelector(".sb-orch")).not.toBeNull();
  });

  it("no harness session means no agent cost", () => {
    expect(mount(null, null).querySelector("[data-testid=sb-agent-cost]")).toBeNull();
  });

  it("counts projects and the sessions of the mode on screen, singular for one", () => {
    const el = mount(null, null);
    expect(el.textContent).toContain("0 projects · 1 session");
    // what Needs you lists (a harness prompt included), not only blocked CLI agents
    expect(el.textContent).toContain("1 need attention");
  });

  it("without a session count the total Claude cost keeps its place", () => {
    const el = mount(null, 9.5);
    expect(el.querySelector("[data-testid=sb-agent-cost]")).toBeNull();
    expect(el.querySelector("[data-testid=sb-total-cost]")!.textContent!.trim()).toBe("$9.50");
  });
});
