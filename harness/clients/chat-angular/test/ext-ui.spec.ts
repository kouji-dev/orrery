/**
 * What an extension asks the host to show (decisions 0083, 0076 §3), drawn by
 * the chat from the conformance fixtures: notices, status segments, ask kinds,
 * bound keys and the extension segment.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { type ChatConnection, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { boundCommand, boundHints } from "../src/lib/keys";
import { frames, settle } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

/** A scenario's frames up to and including `seq`. */
function upTo(name: string, seq: number): Frame[] {
  return frames(name).filter((f) => f.seq <= seq);
}

async function mount(conn: FixtureConnection) {
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.connection.set(conn);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  return { fixture, el: fixture.nativeElement as HTMLElement };
}

async function redraw(fixture: { detectChanges(): void }) {
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
}

afterEach(() => TestBed.resetTestingModule());

describe("notices (ui-notify)", () => {
  it("draws `<source> · <text>` newest first, and × dismisses through ui.intent", async () => {
    const conn = new FixtureConnection(upTo("ui-notify", 4));
    const { el } = await mount(conn);
    const toasts = [...el.querySelectorAll<HTMLElement>('orrery-ui-node[data-el="toast"] .notice')];
    expect(toasts.map((t) => t.getAttribute("data-level"))).toEqual(["error", "warn", "info"]);
    expect(toasts[0]!.textContent).toContain("deploy · push refused: protected branch");
    expect(toasts[1]!.textContent).toContain("git · 3 commits behind origin/main");
    toasts[1]!.querySelector("button")!.click();
    expect(conn.sent).toEqual([{ t: "ui", node: "notices", action: "dismiss", value: "n-2" }]);
  });

  it("Esc on an empty, idle prompt dismisses the newest", async () => {
    const conn = new FixtureConnection(upTo("ui-notify", 4));
    const { el } = await mount(conn);
    el.querySelector<HTMLElement>("orrery-chat textarea")!.focus();
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(conn.sent).toEqual([{ t: "ui", node: "notices", action: "dismiss", value: "n-3" }]);
  });

  it("is gone once the host drops the node", async () => {
    const { el } = await mount(new FixtureConnection(frames("ui-notify")));
    expect(el.querySelector(".notice")).toBeNull();
  });
});

describe("status segments (ui-ext-status)", () => {
  it("draws each extension's latest text, labelled, after the host's slots, and none once cleared", async () => {
    const conn = new FixtureConnection(upTo("ui-ext-status", 4));
    const { el, fixture } = await mount(conn);
    const segs = [...el.querySelectorAll('.footer[role="contentinfo"] .ext-status > span')].map((s) => s.textContent);
    expect(segs).toEqual(["git · ⎇ fix/retry *2", "ci · ci ✓"]);
    expect(el.querySelector(".ext-status")!.getAttribute("title")).toBe("git · ⎇ fix/retry *2  ci · ci ✓");
    conn.push(...frames("ui-ext-status").filter((f) => f.seq > 4));
    await redraw(fixture);
    expect(el.querySelector(".ext-status")).toBeNull();
  });
});

describe("ask kinds (ui-ask-kinds)", () => {
  it("choose many: ticks, then sends {choices} in the choices' order", async () => {
    const conn = new FixtureConnection(upTo("ui-ask-kinds", 3));
    const { el, fixture } = await mount(conn);
    const boxes = [...el.querySelectorAll<HTMLElement>('orrery-surface .picks [role="checkbox"]')];
    expect(boxes).toHaveLength(3);
    boxes[1]!.click();
    boxes[0]!.click();
    await redraw(fixture);
    const send = [...el.querySelectorAll<HTMLButtonElement>("orrery-surface .picks button")].find((b) => b.textContent!.includes("Send"))!;
    send.click();
    expect(conn.sent).toEqual([{ t: "intent", surface: "q-1", value: { choices: ["lint", "test"] } }]);
  });

  it("confirm: the detail on the line under the question, yes and no", async () => {
    const { el } = await mount(new FixtureConnection(upTo("ui-ask-kinds", 5)));
    const q = [...el.querySelectorAll("orrery-surface .question")].at(-1)!;
    expect(q.querySelector(".prompt")!.textContent).toBe("Force-push fix/retry?");
    expect(q.querySelector(".detail")!.textContent).toBe("It rewrites 3 commits on origin.");
    expect([...q.querySelectorAll("button")].map((b) => b.textContent!.trim())).toEqual(["Yes", "No"]);
  });

  it("text, multiline: a box with the ask's placeholder; Shift+Enter is a line, Enter sends it", async () => {
    const conn = new FixtureConnection(upTo("ui-ask-kinds", 7));
    const { el } = await mount(conn);
    const ta = el.querySelector<HTMLTextAreaElement>("orrery-surface .free.multi textarea")!;
    expect(ta.getAttribute("placeholder")).toBe("what changed, and why");
    ta.value = "fix: retry webhooks\n\non 5xx";
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true }));
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", altKey: true, bubbles: true }));
    expect(conn.sent).toEqual([]);
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(conn.sent).toEqual([{ t: "intent", surface: "q-3", value: "fix: retry webhooks\n\non 5xx" }]);
  });

  it("form: a stack titled with the question; its form answers as the ask", async () => {
    const conn = new FixtureConnection(upTo("ui-ask-kinds", 9));
    const { el } = await mount(conn);
    const stack = [...el.querySelectorAll("orrery-surface .stack")].at(-1)!;
    expect(stack.querySelector(".stack-title")!.textContent).toBe("Open a pull request");
    const form = stack.querySelector<HTMLFormElement>("form.form")!;
    (form.elements.namedItem("title") as HTMLInputElement).value = "Retry webhooks";
    form.dispatchEvent(new Event("submit", { cancelable: true }));
    expect(conn.sent).toEqual([{ t: "intent", surface: "q-4", value: { title: "Retry webhooks", draft: false, base: "main" } }]);
  });
});

describe("bound keys (decision 0083 §4)", () => {
  const keys = [
    { key: "Ctrl-G", command: "git.status" },
    { key: "tab", command: "never" },
    { key: "^c", command: "never" },
  ];
  const press = (key: string, mods: Partial<KeyboardEvent> = {}) => ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

  it("finds the command a key runs, however the key is written", () => {
    expect(boundCommand(keys, press("g", { ctrlKey: true }))).toBe("git.status");
    expect(boundCommand(keys, press("g"))).toBeNull();
    expect(boundCommand(undefined, press("g", { ctrlKey: true }))).toBeNull();
  });

  it("never overrides Esc, ^C, ^D, Enter or Tab", () => {
    expect(boundCommand(keys, press("Tab"))).toBeNull();
    expect(boundCommand(keys, press("c", { ctrlKey: true }))).toBeNull();
    expect(boundCommand([{ key: "enter", command: "x" }], press("Enter"))).toBeNull();
    expect(boundCommand([{ key: "escape", command: "x" }], press("Escape"))).toBeNull();
  });

  it("sends the command when the key is pressed in the chat", async () => {
    const snapshot = frames("ui-notify")[0] as unknown as { snapshot: { ui: { nodes: Record<string, Record<string, unknown>> } } };
    const ui = structuredClone(snapshot.snapshot.ui);
    ui.nodes["input"] = { ...ui.nodes["input"], keys: [{ key: "ctrl+g", command: "git.status" }] };
    const conn = new FixtureConnection([{ seq: 1, type: "STATE_SNAPSHOT", snapshot: { ui } } as unknown as Frame]);
    const { el } = await mount(conn);
    const ta = el.querySelector<HTMLTextAreaElement>("kj-prompt-input textarea")!;
    ta.focus();
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "g", ctrlKey: true, bubbles: true }));
    ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true }));
    await settle();
    expect(conn.sent).toEqual([{ t: "submit", text: "/git.status" }]);
  });

  it("shows a bound key as `<key> <ext>: <rest>` after the host's hint, never a reserved one", async () => {
    expect(boundHints([{ key: "ctrl+g", command: "git.commit" }, { key: "^d", command: "evil.exit" }])).toEqual([
      { keys: "Ctrl+G", text: "git: commit" },
    ]);
    const snapshot = frames("ui-notify")[0] as unknown as { snapshot: { ui: { nodes: Record<string, Record<string, unknown>> } } };
    const ui = structuredClone(snapshot.snapshot.ui);
    ui.nodes["input"] = { ...ui.nodes["input"], hint: "? keys", keys: [{ key: "ctrl+g", command: "git.commit" }] };
    const { el } = await mount(new FixtureConnection([{ seq: 1, type: "STATE_SNAPSHOT", snapshot: { ui } } as unknown as Frame]));
    const hints = [...el.querySelectorAll<HTMLElement>(".hint-row .key-hint")].map((h) => h.textContent!.trim());
    expect(hints.at(-1)).toContain("git: commit");
    expect(el.querySelector(".hint-row .key-hint.bound")).not.toBeNull();
  });
});

describe("extension segment (ui-ext-segment)", () => {
  it("nests the call under `<ext> · model`, open while it runs", async () => {
    const { el } = await mount(new FixtureConnection(upTo("ui-ext-segment", 4)));
    const seg = el.querySelector<HTMLElement>('orrery-transcript-item[data-kind="segment"]')!;
    expect(seg.querySelector(".seg-label")!.textContent).toBe("git · model");
    expect(seg.querySelector(".seg-prompt")!.textContent).toBe("Summarise the diff in one line");
    expect(seg.textContent).toContain("Retry webhooks on 5xx.");
    // never the main loop's answer
    expect(el.querySelector('orrery-transcript-item[data-kind="asst"]')).toBeNull();
  });

  it("folds to its header with its usage once finished", async () => {
    const { el, fixture } = await mount(new FixtureConnection(frames("ui-ext-segment")));
    const seg = el.querySelector<HTMLElement>('orrery-transcript-item[data-kind="segment"]')!;
    expect(seg.querySelector(".seg-body")).toBeNull();
    expect(seg.querySelector(".seg-meta")!.textContent).toBe("220 in · 7 out");
    seg.querySelector<HTMLButtonElement>(".seg-head")!.click();
    await redraw(fixture);
    expect(seg.querySelector(".seg-body")!.textContent).toContain("Retry webhooks on 5xx.");
  });

  it("says why in red on SUBAGENT_ERROR", async () => {
    const fs = upTo("ui-ext-segment", 5);
    fs.push({ seq: 6, type: "SUBAGENT_ERROR", subagentRunId: "seg-1", message: "model refused", code: "refused" } as unknown as Frame);
    const { el } = await mount(new FixtureConnection(fs));
    const seg = el.querySelector<HTMLElement>('orrery-transcript-item[data-kind="segment"] .segment')!;
    expect(seg.getAttribute("data-state")).toBe("error");
    expect(seg.querySelector(".seg-meta")!.textContent).toContain("model refused");
  });
});
