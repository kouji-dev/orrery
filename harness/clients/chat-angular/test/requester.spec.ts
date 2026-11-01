/**
 * A flow's question another connection asked (harness decision 0058 §5):
 * the surface's `requester` (an overlay element's `props.requester`) names
 * the connection that sent the `command`. This client draws it read-only,
 * with "<client> is choosing…", and sends nothing for it; its own question,
 * or one with no requester, is drawn as before.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";
import type { UiDoc } from "@getorrery/protocol";

import { type ChatConnection, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { Script } from "./script";
import { MARK, frames, settle } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

const attached: HTMLElement[] = [];

async function mount(fs: Frame[], conn: number) {
  const c = new FixtureConnection(fs, { conn });
  const fixture = TestBed.createComponent(Host);
  document.body.appendChild(fixture.nativeElement as HTMLElement);
  attached.push(fixture.nativeElement as HTMLElement);
  fixture.componentInstance.connection.set(c);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  return { conn: c, el: fixture.nativeElement as HTMLElement };
}

afterEach(() => {
  for (const host of attached.splice(0)) host.remove();
  TestBed.resetTestingModule();
});

/** The conformance fixture up to its open question (`requester: {conn: 7, client: "ink"}`). */
const asked = () => frames("question-foreign-requester").slice(0, 2);

/** A Stack wrapping a form, asked by connection 7 with no client name. */
function stackedForm(): Frame[] {
  return [
    { seq: 1, type: "RUN_STARTED", threadId: "s", runId: "turn-1" } as Frame,
    {
      seq: 2,
      type: "STATE_DELTA",
      delta: [
        {
          op: "replace",
          path: "/surfaces/f-1",
          value: {
            id: "f-1",
            status: "pending",
            requester: { conn: 7 },
            kind: {
              t: "stack",
              dir: "column",
              title: "Set up a provider",
              children: [{ kind: { t: "form", submit: "Save", fields: [{ name: "key", label: "API key", required: true, kind: { t: "secret" } }] } }],
            },
          },
        },
      ],
    } as Frame,
  ];
}

function picker(requester: unknown): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "overlay", "input", "footer"] },
      thread: { type: "thread", children: [] },
      overlay: { type: "overlay", children: ["models"] },
      models: { type: "element", el: "models", props: { groups: [{ provider: "gemini", status: "1 model", models: [{ id: "gemini-2.5-flash" }] }], selected: 0, requester } },
      input: { type: "input", mode: "answer", placeholder: "choose above", hint: "↑↓ move · enter choose · esc cancel" },
      footer: { type: "footer", model: null },
    },
  } as unknown as UiDoc;
}

describe("a question another connection asked", () => {
  it("is drawn read-only with who is choosing, and a click sends nothing", async () => {
    const { conn, el } = await mount(asked(), 3);
    const q = el.querySelector('orrery-surface[data-kind="question"]')!;
    expect(q.getAttribute("data-held")).toBe("");
    expect(q.querySelector(".choosing")!.textContent).toBe("ink is choosing…");
    expect(q.querySelector(".prompt")!.textContent).toBe("Which model?");
    const buttons = [...q.querySelectorAll("kj-button")];
    expect(buttons.map((b) => b.textContent!.trim())).toEqual(["model-a", "model-b"]);
    expect(buttons.every((b) => b.querySelector("button")!.getAttribute("aria-disabled") === "true")).toBe(true);
    (buttons[1] as HTMLElement).click();
    expect(conn.sent).toEqual([]);
  });

  it("Esc in this chat sends no cancel: the question is the asker's to close", async () => {
    for (const [own, sent] of [[3, 0], [7, 1]] as const) {
      const { conn, el } = await mount(asked(), own);
      el.querySelector<HTMLTextAreaElement>("textarea")!.focus();
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      await settle();
      expect(conn.sent.filter((m) => m.t === "cancel")).toHaveLength(sent);
      for (const host of attached.splice(0)) host.remove();
      TestBed.resetTestingModule();
    }
  });

  it("is this client's own when the conn is its own: unchanged, the choice is sent", async () => {
    const { conn, el } = await mount(asked(), 7);
    const q = el.querySelector('orrery-surface[data-kind="question"]')!;
    expect(q.hasAttribute("data-held")).toBe(false);
    expect(q.querySelector(".choosing")).toBeNull();
    (q.querySelectorAll("kj-button")[1] as HTMLElement).click();
    expect(conn.sent).toEqual([{ t: "intent", surface: "q-1", value: "b" }]);
  });

  it("holds a Stack's form too: one line on the stack, every field disabled, nothing submitted", async () => {
    const { conn, el } = await mount(stackedForm(), 3);
    const stack = el.querySelector('orrery-surface[data-kind="stack"]')!;
    expect([...stack.querySelectorAll(".choosing")].map((x) => x.textContent)).toEqual(["another client is choosing…"]);
    const form = stack.querySelector("form")!;
    expect(form.querySelector("fieldset")!.disabled).toBe(true);
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    expect(conn.sent).toEqual([]);
  });
});

describe("an overlay picker another connection opened", () => {
  it("draws its rows disabled with the line, no key hints, and Esc sends no close", async () => {
    const { conn, el } = await mount(new Script().anim(MARK).ui(picker({ conn: 7, client: "ink" })).frames, 3);
    const p = el.querySelector('orrery-ui-node[data-el="models"]')!;
    expect(p.querySelector(".choosing")!.textContent).toBe("ink is choosing…");
    const rows = [...p.querySelectorAll<HTMLButtonElement>('button[role="option"]')];
    expect(rows.length).toBe(1);
    expect(rows[0]!.disabled).toBe(true);
    expect(el.querySelector(".overlay-keys")).toBeNull();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(conn.sent).toEqual([]);
  });

  it("the composer says who is choosing, not the asker's \"choose above\"", async () => {
    for (const [own, said] of [[3, "ink is choosing…"], [7, "choose above"]] as const) {
      const { el } = await mount(new Script().anim(MARK).ui(picker({ conn: 7, client: "ink" })).frames, own);
      expect(el.querySelector("textarea")!.getAttribute("placeholder")).toBe(said);
      for (const host of attached.splice(0)) host.remove();
      TestBed.resetTestingModule();
    }
  });

  it("is this client's own picker when the conn matches: rows choose, Esc closes", async () => {
    const { conn, el } = await mount(new Script().anim(MARK).ui(picker({ conn: 3, client: "orrery-chat" })).frames, 3);
    const p = el.querySelector('orrery-ui-node[data-el="models"]')!;
    expect(p.querySelector(".choosing")).toBeNull();
    expect(el.querySelector(".overlay-keys")).not.toBeNull();
    p.querySelector<HTMLButtonElement>('button[role="option"]')!.click();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(conn.sent).toEqual([
      { t: "ui", node: "models", action: "choose", value: 0 },
      { t: "ui", node: "models", action: "close", value: null },
    ]);
  });
});
