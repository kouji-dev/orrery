/**
 * The keys (design ADE-10): the registry carries the spec's table, the two
 * presets resolve without clashes, a user binding wins, and the dispatcher
 * routes a key to whoever owns it right now — the deck's j / k / ⌥N only in
 * the deck, a terminal keeping its plain chords, a form keeping Ctrl+Enter.
 */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { AgentWorkStore } from "../agents/agent-work.store";
import { DeckService } from "../deck/deck.service";
import { DeckDialogsService } from "../deck/deck-dialogs.service";
import { GitDialogsService } from "../workspace/git/git-dialogs";
import { DevPanelStore } from "../dev-tools/dev-panel.store";
import { ExtensionsStore } from "../extensions/extensions.store";
import { ProjectActionsService } from "../projects/project-actions.service";
import { SettingsStore } from "../settings/settings.store";
import { EditsStore } from "../stores/edits.store";
import { ToolWindowStore } from "../tool-window/tool-window.store";
import { UiStore } from "../ui/ui.store";
import { FileSaveService } from "../workspace/file-save.service";
import { TabCloseGuardService } from "../workspace/tab-close-guard.service";
import { CommandRegistryService } from "./command-registry.service";
import { NeedsYouService } from "../needs-you/needs-you.service";
import { EditorNavService } from "./editor-nav.service";
import { NavHistoryService } from "./nav-history.service";
import { clashes, INTELLIJ, resolveBinding } from "./keymap-presets";

/** ADE-10's table, as drawn (the VS Code preset). */
const SPEC: Record<string, string> = {
  "search.everywhere": "Ctrl+k",
  "palette.open": "Ctrl+Shift+p",
  "queue.open": "n",
  "view.face": "Alt+d",
  "nav.back": "Ctrl+[",
  "nav.forward": "Ctrl+]",
  "files.recent": "Ctrl+e",
  "goto.line": "Ctrl+l",
  "goto.file": "Ctrl+p",
  "goto.symbol": "Ctrl+Shift+s",
  "view.orchestrator": "Ctrl+1",
  "view.backlog": "Ctrl+2",
  "tab.close": "Ctrl+w",
  "find.inFiles": "Ctrl+Shift+f",
  "git.commit": "Ctrl+Enter",
  "git.push": "Ctrl+Shift+k",
  "git.rebase": "Ctrl+Shift+r",
  "git.merge": "Ctrl+Shift+m",
  "git.branches": "Ctrl+Shift+b",
  "git.graph": "Ctrl+g",
  "agent.spawn": "Ctrl+Shift+n",
  "file.save": "Ctrl+s",
  "ws.splitRight": "Ctrl+\\",
  "ws.sidebar": "Ctrl+b",
  "tools.perf": "Ctrl+Shift+u",
  "settings.open": "Ctrl+,",
  "extensions.open": "Ctrl+Shift+x",
};

let current: CommandRegistryService | null = null;

function setup(opts: { face?: "deck" | "ide"; preset?: "vscode" | "intellij"; keymap?: Record<string, string> } = {}) {
  const face = signal<"deck" | "ide">(opts.face ?? "ide");
  const settings = signal({ keymap: opts.keymap ?? {}, keymapTerminal: {}, keymapPreset: opts.preset ?? "vscode" });
  const card = { id: "agent:a1", agentId: "a1", source: "agent", name: "alpha" };
  const deck = { face, current: signal<typeof card | null>(card), selected: signal(null), setFace: vi.fn((f: "deck" | "ide") => face.set(f)), walk: vi.fn(), nextBlocked: vi.fn(), openInIde: vi.fn(), totals: () => null, cycleChanges: vi.fn(), expand: vi.fn() };
  const dialogs = { agentOf: (c: { agentId?: string } | null) => (c?.agentId ? ag : null), openFiles: vi.fn(), openCommit: vi.fn(), openPush: vi.fn() };
  const git = { openCommit: vi.fn(), openPush: vi.fn() };
  const needs = { togglePanel: vi.fn() };
  const ag = { id: "a1", name: "alpha", projectId: "p1", status: "running", commits: 1 };
  TestBed.configureTestingModule({
    providers: [
      provideZonelessChangeDetection(),
      { provide: SettingsStore, useValue: { settings, openModal: vi.fn(), openWhatsNew: vi.fn() } },
      { provide: ExtensionsStore, useValue: { openModal: vi.fn() } },
      { provide: AgentRuntimeService, useValue: { activeAgent: signal(ag) } },
      { provide: AgentActionsService, useValue: { anyRunning: () => false, act: vi.fn(), toggleRun: vi.fn(), toggleRunAll: vi.fn() } },
      { provide: AgentWorkStore, useValue: { changesFor: () => ({ data: [{ path: "x" }] }) } },
      { provide: ProjectActionsService, useValue: { all: () => [{ id: "p1" }], projectOf: () => ({ branch: "main" }) } },
      { provide: EditorNavService, useValue: { goTo: vi.fn() } },
      { provide: ToolWindowStore, useValue: { toggle: vi.fn() } },
      { provide: FileSaveService, useValue: { saveAll: vi.fn() } },
      { provide: EditsStore, useValue: { dirtyKeys: signal(new Set()) } },
      { provide: TabCloseGuardService, useValue: { requestClose: vi.fn() } },
      { provide: DeckService, useValue: deck },
      { provide: DeckDialogsService, useValue: dialogs },
      { provide: GitDialogsService, useValue: git },
      { provide: DevPanelStore, useValue: { openResources: vi.fn() } },
      { provide: NavHistoryService, useValue: { canBack: signal(false), canForward: signal(false), back: vi.fn(), forward: vi.fn() } },
      { provide: NeedsYouService, useValue: needs },
    ],
  });
  const reg = TestBed.inject(CommandRegistryService);
  current = reg;
  const ui = TestBed.inject(UiStore);
  return { reg, ui, deck, face, settings, needs, dialogs, git };
}

function byId(reg: CommandRegistryService) {
  return new Map(reg.commands().map((c) => [c.id, c]));
}

/** Dispatch a keydown from `target` (document.body by default) and say whether the app took it. */
function press(key: string, mods: { ctrl?: boolean; shift?: boolean; alt?: boolean } = {}, target: HTMLElement = document.body): boolean {
  const e = new KeyboardEvent("keydown", { key, ctrlKey: !!mods.ctrl, shiftKey: !!mods.shift, altKey: !!mods.alt, bubbles: true, cancelable: true });
  target.dispatchEvent(e);
  return e.defaultPrevented;
}

describe("keymap presets", () => {
  it("IntelliJ replaces a few bindings; a user binding wins over both and drops the alt", () => {
    expect(resolveBinding("search.everywhere", { kbd: "Ctrl+k", kbdAlt: "Shift Shift" }, "vscode", {})).toEqual({ kbd: "Ctrl+k", kbdAlt: "Shift Shift" });
    expect(resolveBinding("search.everywhere", { kbd: "Ctrl+k", kbdAlt: "Shift Shift" }, "intellij", {})).toEqual({ kbd: "Shift Shift", kbdAlt: undefined });
    expect(resolveBinding("palette.open", { kbd: "Ctrl+k", kbdAlt: "Ctrl+Shift+p" }, "intellij", {})).toEqual({ kbd: "Ctrl+Shift+a", kbdAlt: undefined });
    expect(resolveBinding("palette.open", { kbd: "Ctrl+k" }, "intellij", { "palette.open": "Alt+p" })).toEqual({ kbd: "Alt+p" });
    expect(Object.keys(INTELLIJ).length).toBeGreaterThan(0);
  });
});

describe("CommandRegistryService (ADE-10)", () => {
  afterEach(() => {
    current?.stop();
    current = null;
    TestBed.resetTestingModule();
  });

  it("carries the spec's table", () => {
    const { reg } = setup();
    const cmds = byId(reg);
    for (const [id, kbd] of Object.entries(SPEC)) {
      expect(cmds.get(id)?.kbd, id).toBe(kbd);
    }
    expect(cmds.get("deck.next")?.kbd).toBe("j");
    expect(cmds.get("deck.prev")?.kbd).toBe("k");
    expect(cmds.get("deck.nextBlocked")?.kbd).toBe("Alt+n");
  });

  it("no binding is claimed twice, in either preset", () => {
    for (const preset of ["vscode", "intellij"] as const) {
      const { reg } = setup({ preset });
      expect([...clashes(reg.commands())], preset).toEqual([]);
      current = null;
      TestBed.resetTestingModule();
    }
  });

  it("the preset and a user binding reach the dispatcher", () => {
    const { reg, settings } = setup({ preset: "intellij" });
    expect(byId(reg).get("palette.open")?.kbd).toBe("Ctrl+Shift+a");
    settings.update((s) => ({ ...s, keymap: { "palette.open": "Alt+p" } }));
    expect(byId(reg).get("palette.open")?.kbd).toBe("Alt+p");
  });

  it("j / k and ⌥N belong to Agent mode only while it shows; elsewhere ⌥N opens Needs you", () => {
    const { reg, deck, face, needs } = setup({ face: "deck" });
    reg.start();
    expect(press("j")).toBe(true);
    expect(deck.walk).toHaveBeenLastCalledWith(1);
    expect(press("k")).toBe(true);
    expect(deck.walk).toHaveBeenLastCalledWith(-1);
    expect(press("n", { alt: true })).toBe(true);
    expect(deck.nextBlocked).toHaveBeenCalledTimes(1);
    expect(reg.overlay()).toBeNull();

    face.set("ide");
    expect(press("j")).toBe(false);
    expect(press("n", { alt: true })).toBe(true);
    expect(needs.togglePanel).toHaveBeenCalledTimes(1);
    expect(deck.nextBlocked).toHaveBeenCalledTimes(1);
  });

  it("in Agent mode Ctrl+Enter / Ctrl+Shift+K / O act on the harness session (decision 0051)", () => {
    const { reg, deck, dialogs, git } = setup({ face: "deck" });
    const session = { id: "h:s1", source: "harness", name: "s1", chat: { via: "local", address: "s1" } };
    (deck.current as unknown as { set(v: unknown): void }).set(session);
    (deck as { totals: unknown }).totals = () => ({ files: 2, add: 3, del: 0 });
    reg.start();
    expect(press("Enter", { ctrl: true })).toBe(true);
    expect(dialogs.openCommit).toHaveBeenLastCalledWith(session);
    expect(press("K", { ctrl: true, shift: true })).toBe(true);
    expect(dialogs.openPush).toHaveBeenLastCalledWith(session);
    expect(press("o")).toBe(true);
    expect(dialogs.openFiles).toHaveBeenLastCalledWith(session);
    expect(git.openCommit).not.toHaveBeenCalled();
    expect(git.openPush).not.toHaveBeenCalled();
  });

  it("Agent mode (T00): ⌥C cycles the changes column, E expands, O opens a file — only while it shows", () => {
    const { reg, deck, face, dialogs } = setup({ face: "deck" });
    reg.start();
    expect(press("c", { alt: true })).toBe(true);
    expect(deck.cycleChanges).toHaveBeenCalledTimes(1);
    expect(press("e")).toBe(true);
    expect(deck.expand).toHaveBeenCalledTimes(1);
    expect(press("o")).toBe(true);
    expect(dialogs.openFiles).toHaveBeenCalledTimes(1);
    face.set("ide");
    expect(press("e")).toBe(false);
    expect(deck.expand).toHaveBeenCalledTimes(1);
  });

  it("N opens the one Needs-you panel (the bell's)", () => {
    const { reg, needs } = setup();
    reg.start();
    expect(press("n")).toBe(true);
    expect(needs.togglePanel).toHaveBeenCalledTimes(1);
    expect(reg.overlay()).toBeNull();
  });

  it("a bare key never fires from inside an open pane (a preview looks idle but is where one types)", () => {
    const { reg } = setup();
    reg.start();
    const pane = document.createElement("app-pane-node");
    const inner = document.createElement("div");
    pane.appendChild(inner);
    document.body.appendChild(pane);
    expect(press("n", {}, inner)).toBe(false);
    expect(reg.overlay()).toBeNull();
    expect(press("n", { alt: true }, inner)).toBe(true);
    pane.remove();
  });

  it("a focused terminal keeps its plain chords; Ctrl+Shift chords and Shift Shift still reach the app", () => {
    const { reg } = setup();
    reg.start();
    const xterm = document.createElement("textarea");
    xterm.className = "xterm-helper-textarea";
    document.body.appendChild(xterm);
    expect(press("k", { ctrl: true }, xterm)).toBe(false); // readline kill-line
    expect(press("w", { ctrl: true }, xterm)).toBe(false); // readline delete-word
    expect(press("j", {}, xterm)).toBe(false);
    expect(press("p", { ctrl: true, shift: true }, xterm)).toBe(true);
    expect(reg.overlay()?.kind).toBe("palette");
    xterm.remove();
  });

  it("Ctrl+Enter is a form's, not the commit's, while typing; Ctrl+K opens Search Everywhere anywhere else", () => {
    const { reg } = setup();
    reg.start();
    const input = document.createElement("input");
    document.body.appendChild(input);
    expect(press("Enter", { ctrl: true }, input)).toBe(false);
    expect(press("k", { ctrl: true }, input)).toBe(true);
    expect(reg.overlay()?.kind).toBe("search");
    input.remove();
  });
});
