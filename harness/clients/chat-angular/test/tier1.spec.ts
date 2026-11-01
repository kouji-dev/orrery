/**
 * Every Tier 1 node and element (harness decision 0042) is drawn: one screen
 * that holds them all, and a check per name. The chat declares exactly this
 * set at attach, so a name the decision adds fails here first.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";
import type { UiDoc } from "@getorrery/protocol";

import { type ChatConnection, CLIENT_NAME, FixtureConnection, OrreryChatComponent, TIER1, sessionConnection } from "../src/public-api";
import { Script } from "./script";
import { MARK, settle } from "./fixtures";

const el = (name: string, props: Record<string, unknown>) => ({ type: "element", el: name, props });

function everything(inputMode = "prompt"): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["banner", "update", "toast", "retry", "notify", "thread", "overlay", "dock", "input", "footer", "exit"] },
      banner: { type: "banner", name: "Orrery", version: "0.24.10", workspace: "~/app", trusted: false, harness: "payments-agent", branch: "main" },
      thread: { type: "thread", children: ["mode"] },
      overlay: { type: "overlay", children: ["trust"] },
      dock: { type: "dock", children: ["pick"] },
      pick: { type: "list", action: "model.pick", items: [{ label: "sonnet-4.6", value: "sonnet" }, { label: "haiku-4.5", value: "haiku", detail: "faster" }] },
      input: { type: "input", mode: inputMode, placeholder: "Type a message", label: inputMode === "secret" ? "API key" : null, hint: "Enter to send" },
      footer: { type: "footer", model: "sonnet-4.6", tokens: 1200, micro_usd: 4000, mode: "plan", children: ["status"] },
      status: { type: "status", state: "executing", title: "running tests", since_ms: 0 },
      trust: el("trust", { path: "~/app", hooks: ["pre-commit"], mcp: ["github"] }),
      toast: el("toast", { toasts: [{ kind: "success", text: "copied" }] }),
      retry: el("retry", { state: "waiting", text: "rate limited · retrying in", countdown: "8s", left: 6 }),
      update: el("update", { state: "available", latest: "0.25.0", current: "0.24.10" }),
      exit: el("exit", { harness: "payments-agent", rows: [["duration", "4m 12s"], ["cost", "$0.38"]], resume: "orrery --resume s-41" }),
      notify: el("notify", { title: "payments-agent needs you", body: "wants to run pnpm test" }),
      mode: el("mode", { mode: "plan", next: "bypass", state: "changed", footer: {} }),
    },
  } as unknown as UiDoc;
}

/** The input's hint as drawn — under the composer, or in the overlay's foot while one is open — keys as `[caps]`. */
function hintOf(el: HTMLElement): string | undefined {
  const row = el.querySelector(".hint-row") ?? el.querySelector(".overlay-keys");
  if (!row) return undefined;
  return [...row.querySelectorAll(".key-hint")]
    .map((h) => [...h.querySelectorAll("kbd")].map((k) => `[${k.textContent}]`).join("") + " " + (h.lastChild?.textContent ?? "").trim())
    .join(" · ");
}

function frames(inputMode = "prompt"): Frame[] {
  const s = new Script().anim(MARK);
  s.ui(everything(inputMode))
    .started("t1")
    .say("t1:m", "Running the tests.")
    .tool("c1", "builtin.bash", { command: "pnpm test" })
    .ask("p1", "bash(pnpm test) asks");
  return s.frames;
}

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" (notified)="notified.push($event)" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
  readonly notified: { title: string; body: string }[] = [];
}

async function mount(conn: FixtureConnection) {
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.connection.set(conn);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  return { fixture, el: fixture.nativeElement as HTMLElement };
}

afterEach(() => TestBed.resetTestingModule());

describe("Tier 1 (decision 0042)", () => {
  it("is the decision's set, and the chat declares all of it at attach", () => {
    expect([...TIER1]).toEqual(["layout", "banner", "thread", "message", "input", "footer", "status", "overlay", "dock", "consent", "trust", "toast", "retry", "update", "exit", "notify", "mode"]);
    const declared: { client: string; draws: readonly string[] }[] = [];
    const fake = { declare: (client: string, draws: readonly string[]) => declared.push({ client, draws }) };
    sessionConnection(fake as never, "s1");
    expect(declared).toEqual([{ client: CLIENT_NAME, draws: TIER1 }]);
  });

  it("draws every one of them from one screen", async () => {
    const conn = new FixtureConnection(frames());
    const { el, fixture } = await mount(conn);
    const chat = el.querySelector("orrery-chat")!;
    const drawn: Record<string, boolean> = {
      layout: chat.getAttribute("data-layout") === "fullscreen",
      banner: el.querySelector(".banner .name")?.textContent === "payments-agent" && !!el.querySelector(".banner .untrusted"),
      thread: !!el.querySelector('[role="log"][aria-label="Transcript"]'),
      message: !!el.querySelector('orrery-transcript-item[data-kind="asst"]'),
      input: el.querySelector("kj-prompt-input textarea")?.getAttribute("placeholder") === "Type a message" && hintOf(el) === "[Enter] to send",
      footer: (el.querySelector('.footer[role="contentinfo"]')?.textContent ?? "").includes("sonnet-4.6"),
      status: el.querySelector(".banner .state")?.getAttribute("data-state") === "waiting" || el.querySelector(".banner .state")?.getAttribute("data-state") === "executing",
      overlay: !!el.querySelector('section.overlay orrery-ui-node[data-el="trust"]'),
      dock: (el.querySelector("orrery-ui-node.dock")?.textContent ?? "").includes("haiku-4.5"),
      consent: !!el.querySelector("orrery-consent"),
      trust: (el.querySelector('orrery-ui-node[data-el="trust"]')?.textContent ?? "").includes("Do you trust the files in this folder?"),
      toast: (el.querySelector('orrery-ui-node[data-el="toast"]')?.textContent ?? "").includes("copied"),
      retry: (el.querySelector('orrery-ui-node[data-el="retry"]')?.textContent ?? "").includes("rate limited"),
      update: (el.querySelector('orrery-ui-node[data-el="update"]')?.textContent ?? "").includes("0.25.0"),
      exit: (el.querySelector('orrery-ui-node[data-el="exit"]')?.textContent ?? "").includes("orrery --resume s-41"),
      notify: (el.querySelector('orrery-ui-node[data-el="notify"]')?.textContent ?? "").includes("payments-agent needs you"),
      mode: (el.querySelector('orrery-ui-node[data-el="mode"]')?.textContent ?? "").includes("plan"),
    };
    expect(Object.keys(drawn).sort()).toEqual([...TIER1].sort());
    expect(Object.entries(drawn).filter(([, ok]) => !ok).map(([k]) => k)).toEqual([]);
    // notify reaches the host app once, for its own OS notification or push.
    expect(fixture.componentInstance.notified).toEqual([{ title: "payments-agent needs you", body: "wants to run pnpm test" }]);
  });

  it("sends a choice as ui.intent, the way the terminal clients do", async () => {
    const conn = new FixtureConnection(frames());
    const { el } = await mount(conn);
    const trust = el.querySelector('orrery-ui-node[data-el="trust"]')!;
    const second = [...trust.querySelectorAll("button")].find((b) => b.textContent!.includes("Trust for this session only"))!;
    second.click();
    const haiku = [...el.querySelectorAll("orrery-ui-node.dock button")].find((b) => b.textContent!.includes("haiku"))!;
    (haiku as HTMLButtonElement).click();
    const retryNow = [...el.querySelectorAll('orrery-ui-node[data-el="retry"] button')].find((b) => b.textContent!.includes("Retry now"))!;
    (retryNow as HTMLButtonElement).click();
    expect(conn.sent).toEqual([
      { t: "ui", node: "trust", action: "choose", value: 1 },
      { t: "ui", node: "pick", action: "model.pick", value: "haiku" },
      { t: "ui", node: "retry", action: "retry", value: null },
    ]);
  });

  it("masks the input when the host asks for a secret", async () => {
    const { el } = await mount(new FixtureConnection(frames("secret")));
    expect(el.querySelector("kj-prompt-input")).toBeNull();
    expect(el.querySelector('kj-password-input input[type="password"]')).not.toBeNull();
    expect(el.querySelector(".label-chip")!.textContent).toContain("API key");
  });
});
