/**
 * `/model`'s picker (element `models`, L2·20) as the chat draws it: the
 * models by name under their provider, a choice sent as its index across
 * groups, and a line when a provider lists none. Found in platform plan 10's
 * run: the chip opened a row of buttons numbered 1–48 and nothing else.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { UiDoc } from "@orrery/protocol";

import { type ChatConnection, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { Script } from "./script";
import { MARK, settle } from "./fixtures";

function screen(groups: unknown[]): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "overlay", "input", "footer"] },
      thread: { type: "thread", children: [] },
      overlay: { type: "overlay", children: ["models"] },
      models: { type: "element", el: "models", props: { groups, selected: 0 } },
      input: { type: "input", mode: "answer", placeholder: "choose above" },
      footer: { type: "footer", model: null },
    },
  } as unknown as UiDoc;
}

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

async function mount(groups: unknown[]) {
  const conn = new FixtureConnection(new Script().anim(MARK).ui(screen(groups)).frames);
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.connection.set(conn);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  return { conn, picker: el.querySelector('orrery-ui-node[data-el="models"]')! };
}

afterEach(() => TestBed.resetTestingModule());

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
