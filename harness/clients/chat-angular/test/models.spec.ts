/**
 * `/model`'s picker (element `models`, L2·20) as the chat draws it: the
 * models by name under their provider, a choice sent as its index across
 * groups, and a line when a provider lists none. Found in platform plan 10's
 * run: the chip opened a row of buttons numbered 1–48 and nothing else.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { UiDoc } from "@getorrery/protocol";

import { type ChatConnection, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { Script } from "./script";
import { MARK, settle } from "./fixtures";
import { hintParts } from "../src/lib/keys";

function screen(groups: unknown[]): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "overlay", "input", "footer"] },
      thread: { type: "thread", children: [] },
      overlay: { type: "overlay", children: ["models"] },
      models: { type: "element", el: "models", props: { groups, selected: 0 } },
      input: { type: "input", mode: "answer", placeholder: "choose above", hint: "↑↓ move · enter choose · esc cancel" },
      footer: { type: "footer", model: null },
    },
  } as unknown as UiDoc;
}

const attached: HTMLElement[] = [];

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

async function mount(groups: unknown[], attach = false) {
  const conn = new FixtureConnection(new Script().anim(MARK).ui(screen(groups)).frames);
  const fixture = TestBed.createComponent(Host);
  if (attach) {
    // On the page before the session draws, as in an app.
    document.body.appendChild(fixture.nativeElement as HTMLElement);
    attached.push(fixture.nativeElement as HTMLElement);
  }
  fixture.componentInstance.connection.set(conn);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { conn, fixture, el, picker: el.querySelector('orrery-ui-node[data-el="models"]')! };
}

afterEach(() => {
  for (const host of attached.splice(0)) host.remove();
  TestBed.resetTestingModule();
});

describe("the model picker", () => {
  it("lists models by name under their provider and sends the row's index", async () => {
    const { conn, picker } = await mount([
      {
        provider: "gemini",
        status: "3 models",
        models: [{ id: "gemini-2.5-flash" }, { id: "gemini-2.5-flash-lite", note: "in use" }, { id: "+ add a model…" }],
      },
      { provider: "+", status: "another provider", models: [{ id: "set up a provider (/providers)" }] },
    ]);
    const text = picker.textContent ?? "";
    expect(text).toContain("gemini");
    expect(text).toContain("gemini-2.5-flash-lite");
    expect(text).toContain("in use");
    const rows = [...picker.querySelectorAll<HTMLButtonElement>('button[role="option"]')];
    expect(rows.map((b) => b.querySelector(".label")!.textContent!.trim())).toEqual([
      "gemini-2.5-flash",
      "gemini-2.5-flash-lite",
      "+ add a model…",
      "set up a provider (/providers)",
    ]);
    // Never a bare number for a label.
    expect(rows.some((b) => /^\d+$/.test(b.textContent!.trim()))).toBe(false);
    rows[1]!.click();
    rows[3]!.click();
    expect(conn.sent).toEqual([
      { t: "ui", node: "models", action: "choose", value: 1 },
      { t: "ui", node: "models", action: "choose", value: 3 },
    ]);
  });

  it("says so when a provider lists no models", async () => {
    const { picker } = await mount([
      { provider: "ollama", status: "lists no models · add one by id", models: [{ id: "+ add a model…" }] },
    ]);
    expect(picker.textContent).toContain("ollama lists no models");
    expect(picker.querySelectorAll('button[role="option"]')).toHaveLength(1);
  });

  it("says so when no provider is set up", async () => {
    const { picker } = await mount([]);
    expect(picker.textContent).toContain("no providers set up");
  });
});

const GEMINI = [
  { provider: "gemini", status: "2 models", models: [{ id: "gemini-2.5-flash" }, { id: "gemini-2.5-flash-lite", note: "in use" }] },
];

/** Owner-reported (platform plan 10): the picker sat over the top of the thread, said "esc closes" in words, ignored Esc and stayed. */
describe("the model picker as an overlay", () => {
  async function shown() {
    return mount(GEMINI, true);
  }

  it("is docked above the composer, at the bottom of the conversation", async () => {
    const { el } = await shown();
    const overlay = el.querySelector("section.overlay")!;
    expect(overlay.closest(".dockwrap")).not.toBeNull();
    const input = el.querySelector(".dockwrap .input")!;
    expect(overlay.compareDocumentPosition(input) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(overlay.classList).toContain("o-popover");
  });

  it("draws its keys as caps, each said once", async () => {
    const { el } = await shown();
    const foot = el.querySelector(".overlay-keys")!;
    expect([...foot.querySelectorAll("kbd")].map((k) => k.textContent)).toEqual(["↑↓", "Enter", "Esc"]);
    expect([...foot.querySelectorAll(".key-hint")].map((h) => h.textContent!.trim())).toEqual(["↑↓move", "Enterchoose", "Esccancel"]);
    expect(foot.textContent).not.toMatch(/esc\s*(closes|escape)/i);
    // The hint is the overlay's: not said a second time under the composer.
    expect(el.querySelector(".hint-row")).toBeNull();
  });

  it("opens with the row under the cursor focused, and Esc closes it without stopping a turn", async () => {
    const { el, conn } = await shown();
    expect(document.activeElement?.textContent?.trim()).toBe("gemini-2.5-flash");
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    // A click on the page leaves the focus nowhere: Esc still closes it.
    (document.activeElement as HTMLElement).blur();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(conn.sent).toEqual([
      { t: "ui", node: "models", action: "close", value: null },
      { t: "ui", node: "models", action: "close", value: null },
    ]);
    expect(el.querySelector("section.overlay")).not.toBeNull();
  });

  it("moves between rows with the arrows", async () => {
    await shown();
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(document.activeElement?.textContent).toContain("gemini-2.5-flash-lite");
  });

  it("is gone once the harness takes it after a choice", async () => {
    const { el, conn, fixture } = await shown();
    el.querySelector<HTMLButtonElement>('section.overlay button[role="option"]')!.click();
    expect(conn.sent).toEqual([{ t: "ui", node: "models", action: "choose", value: 0 }]);
    conn.push({ seq: conn.nextSeq(), type: "STATE_DELTA", delta: [
      { op: "remove", path: "/ui/nodes/overlay/children/0" },
      { op: "remove", path: "/ui/nodes/models" },
    ] } as never);
    await settle();
    fixture.detectChanges();
    expect(el.querySelector("section.overlay")).toBeNull();
    expect(el.querySelector(".hint-row")?.textContent).toContain("cancel");
  });
});

describe("hintParts", () => {
  it("splits a hint into keys and what they do", () => {
    expect(hintParts("↑↓ move · enter choose · esc cancel")).toEqual([
      { keys: "↑↓", text: "move" },
      { keys: "Enter", text: "choose" },
      { keys: "Esc", text: "cancel" },
    ]);
    expect(hintParts("ctrl+k palette · queued messages run after this turn")).toEqual([
      { keys: "Ctrl+K", text: "palette" },
      { keys: null, text: "queued messages run after this turn" },
    ]);
  });
});
