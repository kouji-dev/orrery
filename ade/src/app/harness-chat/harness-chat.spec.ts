/**
 * The ADE's chat on the harness (platform plan 05): the IPC transport, the
 * service (local node, relay), the session picker and the panel's attach
 * flow, all against a scripted node (`FixtureHarnessBackend`): no `orrery`,
 * no network, no model.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { Component, input, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { AguiSession, type Frame, conformance } from "@orrery/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { IconComponent } from "../shared/icon.component";
import { StatusDotComponent } from "../shared/status-dot.component";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { HARNESS_BACKEND } from "./harness-backend";
import { HarnessChatPanelComponent } from "./harness-chat-panel.component";
import { HarnessChatService } from "./harness-chat.service";
import { FixtureHarnessBackend, type HarnessFixture } from "./fixture-backend";
import { NodeIpcTransport } from "./node-transport";
import { HarnessSessionPickerComponent } from "./session-picker.component";

const here = dirname(fileURLToPath(import.meta.url));
const FIXTURES = join(here, "../../../../harness/clients/conformance");

function frames(name: string): Frame[] {
  return conformance.framesOf(conformance.parse(readFileSync(join(FIXTURES, `${name}.jsonl`), "utf8"), name));
}

async function settle(ms = 0): Promise<void> {
  for (let i = 0; i < 6; i += 1) await new Promise((r) => setTimeout(r, ms));
}

const SESSIONS = [
  { id: "api-refactor", label: "kouji-dev/orrery", clients: 0, started_ms: 1 },
  { id: "docs-pass", label: "kouji-dev/docs", clients: 0, started_ms: 2 },
];

describe("NodeIpcTransport", () => {
  it("names the session, the client and what it draws in the events query, and parses frames", async () => {
    const backend = new FixtureHarnessBackend({ sessions: SESSIONS });
    let query = "";
    const events = backend.events.bind(backend);
    backend.events = (b, t, q, on) => ((query = q), events(b, t, q, on));
    const t = new NodeIpcTransport(backend, backend.endpoint.http, null);
    const got: Frame[] = [];
    t.subscribe((f) => got.push(f));
    await t.connect({ format: "json", protocol: "1.0", session: "docs-pass", since: 3, client: "orrery-chat", draws: ["consent", "thread"] });
    expect(Object.fromEntries(new URLSearchParams(query))).toEqual({ since: "3", session: "docs-pass", client: "orrery-chat", draws: "consent,thread" });
    backend.push("docs-pass", frames("text-only"));
    expect(got.map((f) => f.type)).toContain("TEXT_MESSAGE_CONTENT");
    expect(backend.clients("docs-pass")).toBe(1);
    await t.close();
    expect(backend.clients("docs-pass")).toBe(0);
  });

  it("refuses with the node's own words", async () => {
    const backend = new FixtureHarnessBackend({ sessions: SESSIONS });
    const t = new NodeIpcTransport(backend, backend.endpoint.http, null);
    await expect(t.connect({ format: "json", protocol: "1.0", session: "nope" })).rejects.toThrow(/sessions\.list/);
  });

  it("carries control requests, each with its session, through the backend", async () => {
    const backend = new FixtureHarnessBackend({ sessions: SESSIONS, script: frames("text-only") });
    const session = AguiSession.over(new NodeIpcTransport(backend, backend.endpoint.http, null));
    await session.attach("api-refactor");
    expect(await session.submit("hello")).toBe("turn-1");
    expect(backend.sent.at(-1)).toMatchObject({ t: "turn.submit", session: "api-refactor", input: { text: "hello" } });
  });
});

describe("HarnessChatService", () => {
  function service(fixture: HarnessFixture = { sessions: SESSIONS }) {
    const backend = new FixtureHarnessBackend(fixture);
    TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: HARNESS_BACKEND, useValue: backend }] });
    return { svc: TestBed.inject(HarnessChatService), backend };
  }
  afterEach(() => TestBed.resetTestingModule());

  it("starts the local node once, then lists its sessions", async () => {
    const { svc, backend } = service();
    const [a, b] = await Promise.all([svc.ensureLocal(), svc.ensureLocal()]);
    expect(a).toBe(b);
    expect(backend.ensured).toBe(1);
    expect(svc.nodeState()).toBe("ready");
    expect(svc.sessions().map((s) => s.id)).toEqual(["api-refactor", "docs-pass"]);
  });

  it("says why the node did not start, and retries", async () => {
    const { svc } = service({ startFails: "no harness `orrery` found: install the Orrery Harness CLI, or set ORRERY_HARNESS_BIN" });
    expect(await svc.ensureLocal()).toBeNull();
    expect(svc.nodeState()).toBe("error");
    expect(svc.nodeError()).toMatch(/ORRERY_HARNESS_BIN/);
  });

  it("starts a new session and names it", async () => {
    const { svc } = service();
    expect(await svc.startLocalSession("/repo")).toBe("fixture-1");
    expect(svc.sessions().map((s) => s.id)).toContain("fixture-1");
  });

  it("opens a relayed session over WebSocket with machine and session in the hello", async () => {
    const sent: string[] = [];
    class FakeWs {
      static OPEN = 1;
      readyState = 0;
      onopen: (() => void) | null = null;
      onmessage: ((e: { data: string }) => void) | null = null;
      onclose: ((e: { code: number; reason: string }) => void) | null = null;
      onerror: ((e: unknown) => void) | null = null;
      constructor(readonly url: string) {
        setTimeout(() => {
          this.readyState = 1;
          this.onopen?.();
        });
      }
      send(data: string) {
        sent.push(data);
        if (sent.length === 1) setTimeout(() => this.onmessage?.({ data: JSON.stringify({ format: "json", protocol: "1.0", last_seq: 0 }) }));
      }
      close() {}
      addEventListener(type: string, fn: (e: never) => void) {
        (this as unknown as Record<string, unknown>)[`on${type}`] = fn;
      }
      removeEventListener() {}
    }
    const backend = new FixtureHarnessBackend();
    (backend as { WebSocket?: unknown }).WebSocket = FakeWs;
    TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: HARNESS_BACKEND, useValue: backend }] });
    const svc = TestBed.inject(HarnessChatService);
    expect(() => svc.open({ via: "relay", address: "cloud-orrery-1/api-refactor" })).toThrow(/no relay set/);
    svc.setRelay({ url: "wss://relay.example/attach", token: "t0k" });
    expect(() => svc.open({ via: "relay", address: "api-refactor" })).toThrow(/names no machine/);
    const opened = svc.open({ via: "relay", address: "cloud-orrery-1/api-refactor" });
    expect(opened.machine).toBe("cloud-orrery-1");
    const it = opened.connection.frames()[Symbol.asyncIterator]();
    void it.next();
    await settle(5);
    const hello = JSON.parse(sent[0]!) as Record<string, unknown>;
    expect(hello).toMatchObject({ machine: "cloud-orrery-1", session: "api-refactor", client: "orrery-chat" });
    expect(hello["draws"]).toContain("consent");
    await opened.close();
  });
});

@Component({ selector: "app-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string>("");
  readonly color = input<string | null>(null);
}

@Component({ selector: "app-status-dot", template: "" })
class DotStub {
  readonly status = input<string>("idle");
}

describe("chat panel", () => {
  let backend: FixtureHarnessBackend;
  let ui: UiStore;

  function mount(fixture: HarnessFixture) {
    backend = new FixtureHarnessBackend(fixture);
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [IconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(HarnessSessionPickerComponent, {
      remove: { imports: [IconComponent, StatusDotComponent] },
      add: { imports: [IconStub, DotStub] },
    });
    ui = TestBed.inject(UiStore);
    const tabId = ui.openChat();
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("tabId", tabId);
    f.detectChanges();
    return { f, el: f.nativeElement as HTMLElement, tabId };
  }

  async function render(f: { detectChanges(): void; whenStable(): Promise<unknown> }) {
    for (let i = 0; i < 4; i += 1) {
      await settle();
      f.detectChanges();
      await f.whenStable();
    }
  }

  beforeEach(() => {
    try {
      localStorage.clear();
    } catch {
      /* jsdom without storage */
    }
  });
  afterEach(() => TestBed.resetTestingModule());

  it("opens on the picker, starts the node, and lists its sessions", async () => {
    const { f, el } = mount({ sessions: SESSIONS });
    await render(f);
    expect(backend.ensured).toBe(1);
    expect(el.querySelector("app-harness-session-picker")).not.toBeNull();
    expect([...el.querySelectorAll("[data-testid=hc-session] .hc-sid")].map((e) => e.textContent)).toEqual(["api-refactor", "docs-pass"]);
  });

  it("shows the node's failure and a retry", async () => {
    const { f, el } = mount({ startFails: "`orrery node up` failed: no provider" });
    await render(f);
    expect(el.querySelector("[role=alert]")?.textContent).toContain("no provider");
    expect([...el.querySelectorAll("button")].some((b) => b.textContent?.includes("Retry"))).toBe(true);
  });

  it("attaches to a picked session, draws a turn and answers consent through the node", async () => {
    const { f, el, tabId } = mount({ sessions: SESSIONS, script: frames("consent-prompt") });
    await render(f);
    (el.querySelector("[data-testid=hc-session]") as HTMLButtonElement).click();
    await render(f);
    expect(ui.tabs().find((t) => t.id === tabId)?.chat).toEqual({ via: "local", address: "api-refactor" });
    expect(el.querySelector("[data-testid=hc-address]")?.textContent).toBe("api-refactor");
    expect(el.querySelector("orrery-chat")).not.toBeNull();
    expect(backend.clients("api-refactor")).toBe(1);

    // A turn typed in another client of the same session shows here.
    await backend.control("", null, { t: "turn.submit", session: "api-refactor", input: { text: "clean" } });
    await render(f);
    expect(el.textContent).toContain("I will remove the build directory.");
    const consent = el.querySelector("orrery-consent");
    expect(consent).not.toBeNull();

    const allow = [...consent!.querySelectorAll("button")].find((b) => /allow/i.test(b.textContent ?? ""))!;
    allow.click();
    await render(f);
    expect(backend.sent.find((r) => r["t"] === "consent.answer")).toMatchObject({ prompt: "prompt-1" });
    expect(el.querySelector("orrery-consent")).toBeNull();
  });

  it("starts a new session, repo first, and sends its first message", async () => {
    const { f, el, tabId } = mount({ sessions: SESSIONS, script: frames("text-only") });
    await render(f);
    (el.querySelector("[data-testid=hc-new] button") ?? el.querySelector("[data-testid=hc-new]") as HTMLElement as HTMLButtonElement).click();
    await render(f);
    expect(el.querySelector("[aria-label='New session']")).not.toBeNull();
    const first = el.querySelector("[data-testid=hc-first] textarea") as HTMLTextAreaElement;
    first.value = "summarise the crates";
    first.dispatchEvent(new Event("input", { bubbles: true }));
    el.querySelector("[aria-label='New session']")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }));
    await render(f);
    await render(f);
    expect(ui.tabs().find((t) => t.id === tabId)?.chat).toEqual({ via: "local", address: "fixture-1", repo: "/code/orrery" });
    expect(backend.sent.find((r) => r["t"] === "turn.submit")).toMatchObject({ session: "fixture-1", input: { text: "summarise the crates" } });
    expect(el.textContent).toContain("three crates: proto, provider and kernel.");
  });

  it("switches back to the picker", async () => {
    const { f, el, tabId } = mount({ sessions: SESSIONS });
    ui.setChatTarget(tabId, { via: "local", address: "docs-pass" });
    await render(f);
    expect(el.querySelector("orrery-chat")).not.toBeNull();
    (el.querySelector("[data-testid=hc-switch] button") ?? (el.querySelector("[data-testid=hc-switch]") as HTMLButtonElement) as HTMLButtonElement).click();
    await render(f);
    expect(el.querySelector("app-harness-session-picker")).not.toBeNull();
    expect(backend.clients("docs-pass")).toBe(0);
  });
});
