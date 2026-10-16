import { OrrIconComponent, OrrToolBadgeComponent } from "@orrery/ui";
import { Component, provideZonelessChangeDetection, signal } from "@angular/core";
import { ComponentFixture, TestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { CommandRegistryService } from "../commands/command-registry.service";
import { WorkspaceStore } from "../stores/workspace.store";
import { Bridge, BRIDGE } from "../data-source/bridge";
import { Settings, ToolDetection } from "../models";
import { RuntimeRowComponent } from "./runtime-row.component";
import { SettingsStore } from "../settings/settings.store";
import { VersionService } from "../shared/version.service";
import { UiStore } from "../ui/ui.store";
import { SetRowComponent, SettingsModalComponent } from "./settings-modal.component";
import { stubOrrUi } from "./orr-ui.testing";

beforeAll(() => {
  try {
    TestBed.initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by another spec in this worker
  }
});

afterEach(() => TestBed.resetTestingModule());

// The shared icon/badge components use signal inputs, which raw vitest JIT
// cannot wire (NG0950) — same-selector stubs keep the modal's own templates
// (rows, segs, toggles, combo) fully exercised.
@Component({ selector: "orr-icon", template: "", inputs: ["name", "size", "px", "color"] })
class IconStub {}
@Component({ selector: "orr-tool-badge", template: "", inputs: ["tool", "size"] })
class ToolBadgeStub {}

interface Setup {
  fixture: ComponentFixture<SettingsModalComponent>;
  el: HTMLElement;
  store: SettingsStore;
  pickDirectory: ReturnType<typeof vi.fn>;
  /** The demand-driven sweep the modal (and each runtime row) asks for on open. */
  ensureDetections: ReturnType<typeof vi.fn>;
}

// claude/codex/cursor/pi detected; gemini missing — mirrors the design fixture.
const DETECTIONS: Record<string, ToolDetection> = {
  claude: { id: "claude", status: "ok", available: true, path: "/usr/local/bin/claude", version: "1.4.2", source: "path", reason: null, shim: false },
  codex: { id: "codex", status: "ok", available: true, path: "/usr/local/bin/codex", version: "0.31.0", source: "path", reason: null, shim: false },
  cursor: { id: "cursor", status: "ok", available: true, path: "/usr/local/bin/cursor-agent", version: null, source: "path", reason: null, shim: false },
  gemini: { id: "gemini", status: "missing", available: false, path: null, version: null, source: null, reason: null, shim: false },
  pi: { id: "pi", status: "ok", available: true, path: "/usr/local/bin/pi", version: "0.9.3", source: "path", reason: null, shim: false },
};

async function setup(
  stored: Partial<Settings> = {},
  // `pending` mirrors the real service before the first backend sweep answers;
  // `detections` lets a case swap in a tool that ran and failed.
  opts: { pending?: (id: string) => boolean; detections?: Record<string, ToolDetection> } = {},
): Promise<Setup> {
  const detections = opts.detections ?? DETECTIONS;
  const pickDirectory = vi.fn(async () => "C:/picked/worktrees");
  const ensureDetections = vi.fn();
  const bridge: Bridge = {
    invoke: vi.fn(async (cmd: string) => (cmd === "settings_get" ? stored : null)) as Bridge["invoke"],
    on: async () => () => {},
    pickDirectory,
    pickFile: async () => null,
  };
  TestBed.configureTestingModule({
    providers: [
      provideZonelessChangeDetection(),
      { provide: BRIDGE, useValue: bridge },
      { provide: UiStore, useValue: { flash: vi.fn() } },
      { provide: WorkspaceStore, useValue: { setUpdateResume: vi.fn(), flush: () => Promise.resolve(), ready: () => Promise.resolve() } },
      {
        provide: AgentRuntimeService,
        useValue: {
          toolAvailable: (id: string) => detections[id]?.available ?? false,
          detection: (id: string) => detections[id] ?? null,
          detectionPending: (id: string) => opts.pending?.(id) ?? false,
          ensureDetections,
          refreshDetections: async () => {},
          verifyToolPath: vi.fn(),
          setDetection: vi.fn(),
        },
      },
      { provide: VersionService, useValue: { version: () => "0.9.2" } },
      // the real registry drags in the whole app dependency tree (recent
      // files → paneRoots, …) — the modal only reads commands() + captureMode
      { provide: CommandRegistryService, useValue: { commands: () => [], captureMode: signal(false) } },
    ],
  });
  TestBed.overrideComponent(SettingsModalComponent, {
    remove: { imports: [OrrIconComponent, OrrToolBadgeComponent] },
    add: { imports: [IconStub, ToolBadgeStub] },
  });
  stubOrrUi(SettingsModalComponent, SetRowComponent);
  TestBed.overrideComponent(RuntimeRowComponent, {
    remove: { imports: [OrrIconComponent, OrrToolBadgeComponent] },
    add: { imports: [IconStub, ToolBadgeStub] },
  });
  TestBed.overrideComponent(SetRowComponent, {
    remove: { imports: [OrrIconComponent] },
    add: { imports: [IconStub] },
  });
  const store = TestBed.inject(SettingsStore);
  await store.ready(); // settle the settings_get load before interacting
  store.openModal();
  const fixture = TestBed.createComponent(SettingsModalComponent);
  fixture.detectChanges();
  return { fixture, el: fixture.nativeElement as HTMLElement, store, pickDirectory, ensureDetections };
}

const click = (fixture: ComponentFixture<unknown>, target: Element | null) => {
  (target as HTMLElement).click();
  fixture.detectChanges();
};
const navTo = (s: Setup, label: string) =>
  click(s.fixture, Array.from(s.el.querySelectorAll(".set-nav-item")).find((b) => b.textContent?.includes(label)) ?? null);
const byText = (root: HTMLElement, selector: string, text: string) =>
  Array.from(root.querySelectorAll(selector)).find((b) => b.textContent?.includes(text)) ?? null;

describe("SettingsModal sections render", () => {
  it("opening Settings DEMANDS the detection sweep — it no longer runs at boot", async () => {
    const s = await setup();
    expect(s.ensureDetections).toHaveBeenCalled();
  });

  it("opens on Updates: nav, header, channel/policy segs, version chip", async () => {
    const s = await setup();
    expect(s.el.querySelectorAll(".set-nav-item")).toHaveLength(6); // + Keymap (B6.2), Orrery Cloud (plan 05)
    expect(s.el.querySelector(".set-head-t .o-dialog__title")?.textContent).toContain("Updates");
    expect(s.el.textContent).toContain("Install policy");
    expect(s.el.querySelector(".set-vchip")?.textContent).toContain("v0.9.2");
    expect(s.el.querySelector(".set-vchip")?.textContent).toContain("STABLE");
    // no update known → no nav dot, no update card
    expect(s.el.querySelector(".set-nav-dot")).toBeNull();
    expect(s.el.querySelector(".set-upd")).toBeNull();
  });

  it("Agent defaults: tool grid shows version, undetected tool dimmed 'not found'", async () => {
    const s = await setup();
    navTo(s, "Agent defaults");
    expect(s.el.querySelector(".set-head-t .o-dialog__title")?.textContent).toContain("Agent defaults");
    const tools = Array.from(s.el.querySelectorAll<HTMLButtonElement>(".set-tool"));
    expect(tools).toHaveLength(5); // claude/codex/cursor/gemini/pi
    const gemini = tools[3];
    expect(gemini.classList.contains("off")).toBe(true);
    // tiles are now selectable even when not runnable (you pick one to fix its path)
    expect(gemini.textContent).toContain("not found");
    expect(tools[0].textContent).toContain("detected");
    expect(tools[0].textContent).toContain("v1.4.2"); // version surfaced
    // the Executable runtime row renders for the selected tool with its path chip
    const chip = s.el.querySelector(".set-rt-pathchip .pt");
    expect(chip?.textContent).toContain("/usr/local/bin/claude");
    // branch template live preview
    expect(s.el.querySelector(".set-preview b")?.textContent).toContain("agent/fix-login");
  });

  it("Agent defaults: an unprobed tool renders as CHECKING, never as a verdict", async () => {
    // Before the backend sweep answers, detection(id) is null for every tool —
    // which used to paint the whole grid "not found" and read as fact.
    const s = await setup({}, { pending: () => true, detections: {} });
    navTo(s, "Agent defaults");
    const tools = Array.from(s.el.querySelectorAll<HTMLButtonElement>(".set-tool"));
    expect(tools).toHaveLength(5);
    expect(tools.every((t) => t.querySelector("orr-spinner") !== null)).toBe(true);
    expect(s.el.textContent).toContain("checking");
    expect(s.el.textContent).not.toContain("not found");
    expect(s.el.textContent).not.toContain("not installed");
    // no dimming / no amber warn while the answer is still out
    expect(tools.some((t) => t.classList.contains("off") || t.classList.contains("warn"))).toBe(false);
  });

  it("Agent defaults: a broken tool shows the backend's reason ON the tile", async () => {
    const detections: Record<string, ToolDetection> = {
      ...DETECTIONS,
      gemini: {
        id: "gemini",
        status: "error",
        available: false,
        path: "/usr/local/bin/gemini",
        version: null,
        source: "path",
        reason: "timed out — the binary didn’t respond within 20s",
        shim: false,
      },
    };
    const s = await setup({}, { detections });
    navTo(s, "Agent defaults");
    const gemini = Array.from(s.el.querySelectorAll<HTMLButtonElement>(".set-tool"))[3];
    const reason = gemini.querySelector(".rz");
    expect(reason?.textContent).toContain("timed out");
    expect(reason?.textContent).toContain("didn’t respond within 20s"); // visible, not only hovered
    expect(reason?.getAttribute("title")).toContain("timed out"); // full text still on hover
    expect(gemini.textContent).not.toContain("needs path"); // the old generic lie
    expect(gemini.querySelector(".nf")?.textContent).toContain("can’t run");
  });

  it("Permissions: one policy row per DETECTED tool + remote approval", async () => {
    const s = await setup();
    navTo(s, "Permissions");
    expect(s.el.querySelector(".set-head-t .o-dialog__title")?.textContent).toContain("Permissions & safety");
    const segs = s.el.querySelectorAll(".set-seg");
    expect(segs).toHaveLength(4); // claude/codex/cursor/pi — gemini is undetected
    expect(s.el.textContent).toContain("Approve from notifications");
  });

  it("Notifications: master toggle gates (disables, not hides) the event + sound rows", async () => {
    const s = await setup();
    navTo(s, "Notifications");
    expect(s.el.textContent).toContain("Native OS notifications");
    expect(s.el.querySelectorAll(".o-set-row--dis")).toHaveLength(0);

    click(s.fixture, s.el.querySelector(".kj-toggle")); // master off (kouji's switch button)
    expect(s.store.settings().osNotifications).toBe(false);
    // 4 event rows + Play sound + Cue & volume stay rendered but disabled
    expect(s.el.querySelectorAll(".o-set-row--dis")).toHaveLength(6);
  });
});

describe("SettingsModal dirty rows + footer", () => {
  it("a changed row grows a reset pill that restores the default", async () => {
    const s = await setup();
    expect(s.el.querySelector(".set-reset")).toBeNull();
    expect(s.el.textContent).toContain("Changes apply instantly");

    click(s.fixture, byText(s.el, ".set-seg button", "beta"));
    expect(s.store.settings().channel).toBe("beta");
    expect(s.el.querySelector(".set-reset")).not.toBeNull();
    expect(s.el.querySelector(".set-warn")).not.toBeNull(); // beta warn chip
    expect(byText(s.el, ".reset-all button", "Reset all to defaults")).not.toBeNull();

    click(s.fixture, s.el.querySelector(".set-reset"));
    expect(s.store.settings().channel).toBe("stable");
    expect(s.el.querySelector(".set-reset")).toBeNull();
    expect(s.el.querySelector(".set-warn")).toBeNull();
    expect(s.el.textContent).toContain("Changes apply instantly");
  });

  it("Reset all restores every default", async () => {
    const s = await setup({ channel: "beta", autoResume: true, volume: 10 });
    expect(s.store.anyDirty()).toBe(true);
    click(s.fixture, byText(s.el, ".reset-all button", "Reset all"));
    expect(s.store.anyDirty()).toBe(false);
    expect(s.store.settings().channel).toBe("stable");
    expect(s.store.settings().volume).toBe(70);
  });
});

describe("SettingsModal danger confirm (Everything)", () => {
  it("selecting Everything applies it and opens the confirm; Cancel reverts", async () => {
    const s = await setup();
    navTo(s, "Permissions");
    const firstSeg = s.el.querySelector(".set-seg")!; // claude's row
    click(s.fixture, byText(firstSeg as HTMLElement, "button", "Everything"));

    expect(s.store.settings().autoApprove["claude"]).toBe("everything"); // instant-apply
    expect(s.el.querySelector(".set-danger")).not.toBeNull();

    click(s.fixture, byText(s.el.querySelector(".set-danger") as HTMLElement, "button", "Cancel"));
    expect(s.store.settings().autoApprove["claude"]).toBeUndefined(); // back to implicit "off"
    expect(s.el.querySelector(".set-danger")).toBeNull();
  });

  it("Enable “Everything” confirms and keeps the policy", async () => {
    const s = await setup();
    navTo(s, "Permissions");
    click(s.fixture, byText(s.el.querySelector(".set-seg") as HTMLElement, "button", "Everything"));
    click(s.fixture, byText(s.el.querySelector(".set-danger-act") as HTMLElement, "button", "Everything"));
    expect(s.el.querySelector(".set-danger")).toBeNull();
    expect(s.store.settings().autoApprove["claude"]).toBe("everything");
  });
});

describe("SettingsModal updates card + nav dot", () => {
  it("shows the card and the amber dot only once an update is known", async () => {
    const s = await setup();
    expect(s.el.querySelector(".set-nav-dot")).toBeNull();
    expect(s.el.querySelector(".set-upd")).toBeNull();

    s.store.noteUpdate({ version: "9.9.9", date: "Jun 9, 2026" });
    s.fixture.detectChanges();

    expect(s.el.querySelector(".set-nav-dot")).not.toBeNull();
    const card = s.el.querySelector(".set-upd")!;
    expect(card.textContent).toContain("v9.9.9");
    expect(card.textContent).toContain("released Jun 9, 2026");
    expect(card.textContent).toContain("Install & relaunch");
    expect(card.textContent).not.toContain("MB"); // no size — by design
  });

  // The regression: "Later" on the toast used to null the one signal both
  // surfaces read, so the dot advertised an update that had vanished from the
  // very section it links to. The card must outlive the dismissal.
  it("keeps the card and the dot after the toast's 'Later'", async () => {
    const s = await setup();
    s.store.noteUpdate({ version: "9.9.9" });
    s.store.dismissUpdateToast();
    s.fixture.detectChanges();

    expect(s.el.querySelector(".set-upd")!.textContent).toContain("v9.9.9");
    expect(s.el.querySelector(".set-nav-dot")).not.toBeNull();
    // and the card offers no defer of its own — it cannot hide itself
    expect(byText(s.el.querySelector(".set-upd") as HTMLElement, "button", "Later")).toBeNull();
  });
});

describe("SettingsModal browse + teardown", () => {
  // The model combobox is now kouji's kj-combobox (its open/Esc/free-text
  // behavior is library-owned and specced upstream); only the modal's own
  // teardown contract remains ours to assert.
  it("overlay dismissal (component destroy) clears the store flag", async () => {
    const s = await setup();
    expect(s.store.open()).toBe(true);
    s.fixture.destroy();
    expect(s.store.open()).toBe(false);
  });

  it("Browse picks a directory into worktreeRoot", async () => {
    const s = await setup();
    navTo(s, "Agent defaults");
    click(s.fixture, byText(s.el, "button", "Browse"));
    await s.fixture.whenStable();
    expect(s.pickDirectory).toHaveBeenCalled();
    expect(s.store.settings().worktreeRoot).toBe("C:/picked/worktrees");
  });
});
