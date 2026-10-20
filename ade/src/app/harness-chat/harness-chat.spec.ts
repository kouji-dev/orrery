/**
 * The ADE's chat on the harness (platform plan 05): the IPC transport, the
 * service (local node, relay), the session picker and the panel's attach
 * flow, all against a scripted node (`FixtureHarnessBackend`): no `orrery`,
 * no network, no model.
 */

import { OrrDiffComponent, OrrDotComponent, OrrFileTreeComponent, OrrIconComponent } from "@orrery/ui";
import { type ChatHead, OrreryChatComponent, OrreryReviewCardComponent, OrreryConsentComponent, OrreryTranscriptItemComponent } from "@orrery/chat";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { Component, EventEmitter, type WritableSignal, input, provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { AguiSession, type Frame, conformance } from "@orrery/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { HARNESS_BACKEND } from "./harness-backend";
import { HarnessChatPanelComponent } from "./harness-chat-panel.component";
import { HarnessChatService } from "./harness-chat.service";
import { FixtureHarnessBackend, type HarnessFixture } from "./fixture-backend";
import { NodeIpcTransport } from "./node-transport";
import { SessionChangesComponent, chatRows, fileEdits } from "./session-changes.component";
import { diffLines } from "@orrery/ui";
import { HarnessSessionPickerComponent } from "./session-picker.component";
import { CloudMachinesComponent } from "../cloud/cloud-machines.component";
import { CloudSignInComponent } from "../cloud/cloud-sign-in.component";
import { CloudService } from "../cloud/cloud.service";
import { DeckService } from "../deck/deck.service";
import { assembleReviewMessage, ReviewStore, type ReviewPayload } from "../agents/review.store";
import { AgentReviewService } from "../agents/agent-review.service";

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

  it("acks the node's connection for its stream and sends every request as it (decision 0058)", async () => {
    const backend = new FixtureHarnessBackend({ sessions: SESSIONS, script: frames("text-only") });
    backend.events = async (_b, _t, _q, _on) => ({ id: 3, conn: 7 });
    const conns: (number | null | undefined)[] = [];
    const control = backend.control.bind(backend);
    backend.control = (b, t, body, conn) => (conns.push(conn), control(b, t, body, conn));
    const t = new NodeIpcTransport(backend, backend.endpoint.http, null);
    expect((await t.connect({ format: "json", protocol: "1.0", session: "api-refactor" })).conn).toBe(7);
    // Every request, `consent.answer` and a flow's `intent` included, goes as the stream's connection.
    await t.send({ t: "sessions.list", id: "x" } as never);
    expect(conns).toEqual([7]);
    // A node too old to say: no conn in the ack, none on the request.
    backend.events = async () => ({ id: 4, conn: null });
    expect((await t.connect({ format: "json", protocol: "1.0", session: "api-refactor" })).conn).toBeUndefined();
    await t.send({ t: "sessions.list", id: "y" } as never);
    expect(conns).toEqual([7, null]);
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

  it("asks again for a node it remembers: a restarted node on another port is used, a stopped one is started again", async () => {
    // Seen in the running app: the deck remembered a node, the node was
    // restarted, and New session failed with `POST /control: error sending
    // request for url (http://127.0.0.1:<old port>/control)`.
    const { svc, backend } = service();
    await svc.localIfRunning(); // nothing yet
    await svc.ensureLocal();
    expect(backend.ensured).toBe(1);
    const moved = { ...backend.endpoint, http: "http://127.0.0.1:59999", pid: 4242, started: false };
    backend.nodeStatus = async () => moved;
    expect((await svc.ensureLocal())?.http).toBe("http://127.0.0.1:59999");
    expect((await svc.localIfRunning())?.pid).toBe(4242);
    expect(backend.ensured).toBe(1);
    backend.nodeStatus = async () => null;
    expect(await svc.localIfRunning()).toBeNull();
    expect(svc.node()).toBeNull();
    expect(await svc.ensureLocal()).not.toBeNull();
    expect(backend.ensured).toBe(2);
    expect(svc.nodeState()).toBe("ready");
  });

  it("says why the node did not start, and retries", async () => {
    const { svc } = service({ startFails: "no harness `orrery` found: install the Orrery Harness CLI, or set ORRERY_HARNESS_BIN" });
    expect(await svc.ensureLocal()).toBeNull();
    expect(svc.nodeState()).toBe("error");
    expect(svc.nodeError()).toMatch(/ORRERY_HARNESS_BIN/);
  });

  it("starts a new session in its repository (`sessions.new`) and names it", async () => {
    const { svc } = service();
    expect(await svc.startLocalSession({ repo: "/repo" })).toEqual({ id: "fixture-1", machine: null, repo: "/repo", branch: "main", prompted: false });
    expect(svc.sessions().map((s) => s.id)).toContain("fixture-1");
  });

  it("falls back to the list diff on a node without `sessions.new`: the id only", async () => {
    const { svc } = service({ sessions: SESSIONS, noSessionsNew: true });
    expect(await svc.startLocalSession({ repo: "/repo" })).toEqual({ id: "fixture-1" });
  });

  it("starts a session on another machine through the relay, and falls back on an older node", async () => {
    const { svc, backend } = service({
      cloud: {
        signedIn: true,
        machines: [{ id: "m-1", name: "gpu-box", presence: "online" }],
        nodes: { "m-1": { sessions: [{ id: "s-a", label: "/w/api", clients: 0, started_ms: 1 }] }, "m-2": { noSessionsNew: true } },
      },
    });
    const made = await svc.startRelaySession("m-1", { repo: "/w/api", prompt: "go" });
    expect(made).toEqual({ id: "m-1-1", machine: "m-1", repo: "/w/api", branch: "main", prompted: true });
    expect(backend.relayOpened[0]).toBe("ws://relay.fixture/client/m-1");
    expect(backend.remote.get("m-1")!.sent.find((r) => r["t"] === "sessions.new")).toMatchObject({ repo: "/w/api", prompt: "go" });

    const old = await svc.startRelaySession("m-2", { repo: "/w/x" });
    expect(old).toEqual({ id: "m-2-1", machine: "m-2", repo: null, branch: null, prompted: false });
    expect(backend.relayOpened).toContain("ws://relay.fixture/client/m-2/new");
  });

  it("a node that refuses `sessions.new` says why, not the fallback's error", async () => {
    // Seen in the running app: a repository path the node refused showed
    // "ws ...: not connected; call connect() first" from the list-diff fallback.
    const { svc, backend } = service({
      cloud: { signedIn: true, machines: [{ id: "m-1", name: "gpu-box", presence: "online" }], nodes: { "m-1": {} } },
    });
    const node = backend.remote.get("m-1")!;
    const control = node.control.bind(node);
    node.control = (b: Record<string, unknown>) => {
      if (b["t"] === "sessions.new") throw new Error("`/x/ws` is not the top of a repository: name the repository itself");
      return control(b);
    };
    const ticket = backend.relayTicket.bind(backend);
    backend.relayTicket = async (m: string, s?: string | null) => {
      if (s === "new") throw new Error("ws ws://relay.fixture/client/m-1: not connected; call connect() first");
      return ticket(m, s);
    };
    await expect(svc.startRelaySession("m-1", { repo: "/x/ws", prompt: "go" })).rejects.toThrow(
      "`m-1` did not start the session: `/x/ws` is not the top of a repository: name the repository itself",
    );
  });

  it("opens a relayed session through the relay's client route, the token in the hello", async () => {
    const sent: string[] = [];
    const urls: string[] = [];
    class FakeWs {
      readyState = 0;
      binaryType = "";
      private on: Record<string, (e: unknown) => void> = {};
      constructor(url: string) {
        urls.push(url);
        setTimeout(() => {
          this.readyState = 1;
          this.on["open"]?.(undefined);
        });
      }
      send(data: string) {
        sent.push(data);
        if (sent.length === 1) setTimeout(() => this.on["message"]?.({ data: JSON.stringify({ format: "json", protocol: "1.0", last_seq: 0 }) }));
      }
      close() {}
      addEventListener(type: string, fn: (e: unknown) => void) {
        this.on[type] = fn;
      }
    }
    const backend = new FixtureHarnessBackend({ cloud: { signedIn: false } });
    (backend as { WebSocket?: unknown }).WebSocket = FakeWs;
    TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: HARNESS_BACKEND, useValue: backend }] });
    const svc = TestBed.inject(HarnessChatService);
    await expect(svc.open({ via: "relay", address: "m-1/api-refactor" })).rejects.toThrow(/not_signed_in/);
    await backend.cloudLoginStart("https://relay.fixture");
    await backend.cloudLoginPoll();
    await backend.cloudLoginPoll();
    await expect(svc.open({ via: "relay", address: "api-refactor" })).rejects.toThrow(/names no machine/);
    const opened = await svc.open({ via: "relay", address: "m-1/api-refactor", machineName: "gpu-box" });
    expect(opened.machine).toBe("gpu-box");
    const it = opened.connection.frames()[Symbol.asyncIterator]();
    void it.next();
    await settle(5);
    expect(urls[0]).toBe("ws://relay.fixture/client/m-1/api-refactor");
    const hello = JSON.parse(sent[0]!) as Record<string, unknown>;
    expect(hello).toMatchObject({ machine: "m-1", session: "api-refactor", client: "orrery-chat", token: "occ_fixture" });
    expect(hello["draws"]).toContain("consent");
    await opened.close();
  });
});

@Component({ selector: "orr-icon", template: "" })
class IconStub {
  readonly name = input<string>("");
  readonly size = input<string>("");
  readonly color = input<string | null>(null);
}

/** @orrery/chat draws orr-diff for edits (signal inputs: JIT cannot wire them). */
@Component({ selector: "orr-diff", template: "" })
class DiffStub {
  readonly lines = input<unknown>(null);
  readonly file = input<string>("");
  readonly keys = input<boolean>(true);
}

/** orr-filetree: the rows as the shared list draws them (`.o-changes__row`, `.o-changes__name`), flat. */
@Component({
  selector: "orr-filetree",
  inputs: ["files", "selected", "mode", "heading", "emptyText"],
  outputs: ["selectedChange", "modeChange"],
  template: `@for (f of files; track f.path) {<button type="button" class="o-changes__row" [attr.aria-selected]="f.path === selected" (click)="selectedChange.emit(f.path)"><span class="o-changes__name">{{ f.path }}</span></button>}`,
})
class FileTreeStub {
  files: { path: string }[] = [];
  selected: string | null = null;
  mode = "tree";
  heading = "";
  emptyText = "";
  selectedChange = new EventEmitter<string>();
  modeChange = new EventEmitter<string>();
}

@Component({ selector: "orr-dot", template: "" })
class DotStub {
  readonly state = input<string>("idle");
  readonly pulse = input<boolean>(false);
}

describe("chat panel", () => {
  let backend: FixtureHarnessBackend;
  let ui: UiStore;
  /** The session the deck's changes column reads, as the real `DeckService` holds it. */
  let chatLive: WritableSignal<{ address: string; state: unknown; readDiff: unknown } | null>;
  /** The deck's changes column asked open (Agent mode), by path. */
  let opened: (string | null)[];
  /** The banner facts the panel publishes for the deck's header. */
  let chatHead: WritableSignal<{ address: string; head: ChatHead } | null>;

  function mount(fixture: HarnessFixture) {
    backend = new FixtureHarnessBackend(fixture);
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]) } },
        {
          provide: DeckService,
          useValue: { chatLive, chatHead, openChanges: (p: string | null) => opened.push(p) },
        },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    // @orrery/chat composes @orrery/ui too
    TestBed.overrideComponent(OrreryChatComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryConsentComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryTranscriptItemComponent, { remove: { imports: [OrrDiffComponent] }, add: { imports: [DiffStub] } });
    TestBed.overrideComponent(SessionChangesComponent, { remove: { imports: [OrrIconComponent, OrrFileTreeComponent] }, add: { imports: [IconStub, FileTreeStub] } });
    TestBed.overrideComponent(HarnessSessionPickerComponent, {
      remove: { imports: [OrrIconComponent, OrrDotComponent] },
      add: { imports: [IconStub, DotStub] },
    });
    TestBed.overrideComponent(CloudMachinesComponent, { remove: { imports: [OrrIconComponent, OrrDotComponent] }, add: { imports: [IconStub, DotStub] } });
    TestBed.overrideComponent(CloudSignInComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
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
    chatLive = signal(null);
    opened = [];
    chatHead = signal(null);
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
    // A chat tab (not the deck) keeps the chat's own banner.
    expect(el.querySelector("orrery-chat .banner")).not.toBeNull();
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

  it("starts a new session, repo first: the node runs its first message (`sessions.new`)", async () => {
    const { f, el, tabId } = mount({ sessions: SESSIONS, script: frames("text-only") });
    await render(f);
    (el.querySelector("[data-testid=hc-new] button") ?? el.querySelector("[data-testid=hc-new]") as HTMLElement as HTMLButtonElement).click();
    await render(f);
    const first = el.querySelector("[data-testid=hc-first] textarea") as HTMLTextAreaElement;
    first.value = "summarise the crates";
    first.dispatchEvent(new Event("input", { bubbles: true }));
    el.querySelector("[aria-label='New session']")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }));
    await render(f);
    await render(f);
    expect(ui.tabs().find((t) => t.id === tabId)?.chat).toEqual({ via: "local", address: "fixture-1", repo: "/code/orrery", branch: "main" });
    // the node started the turn itself: the chat sends nothing twice
    expect(backend.sent.find((r) => r["t"] === "turn.submit")).toBeUndefined();
    expect(el.textContent).toContain("three crates: proto, provider and kernel.");
  });

  it("a new session on another machine does not take this machine's project path: the machine's workspace, or a repo its sessions use", async () => {
    // Seen in the running app: New session on a relayed machine sent the
    // ADE's first project (a path on THIS disk) as the repository.
    const { f, el } = mount({
      sessions: SESSIONS,
      cloud: {
        signedIn: true,
        machines: [{ id: "m-1", name: "gpu-box", presence: "online" }],
        nodes: { "m-1": { sessions: [{ id: "s-a", label: "/w/api", clients: 0, started_ms: 1 }] } },
      },
    });
    await render(f);
    const newOn = el.querySelector("[data-testid=hc-relay] [data-testid=cloud-new-session]")!;
    ((newOn.querySelector("button") ?? newOn) as HTMLButtonElement).click();
    await render(f);
    const picker = f.debugElement.query((d) => d.componentInstance instanceof HarnessSessionPickerComponent).componentInstance as unknown as {
      repo(): string;
      repoOptions(): { value: string }[];
      repoPlaceholder(): string;
    };
    expect(picker.repo()).toBe("");
    expect(picker.repoOptions().map((o) => o.value)).toEqual(["/w/api"]);
    expect(picker.repoPlaceholder()).toBe("gpu-box's workspace");
    // back to this machine: its projects again
    (el.querySelector("[data-testid=hc-where-local]") as HTMLButtonElement).click();
    await render(f);
    expect(picker.repo()).toBe("/code/orrery");
    (el.querySelector("[data-testid=hc-where-machine]") as HTMLButtonElement).click();
    await render(f);
    expect(picker.repo()).toBe("");
    const first = el.querySelector("[data-testid=hc-first] textarea") as HTMLTextAreaElement;
    first.value = "go";
    first.dispatchEvent(new Event("input", { bubbles: true }));
    el.querySelector("[aria-label='New session']")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }));
    await render(f);
    await render(f);
    expect(backend.remote.get("m-1")!.sent.find((r) => r["t"] === "sessions.new")).toMatchObject({ repo: null, prompt: "go" });
  });

  it("an older node (no `sessions.new`): the chat sends the first message once attached", async () => {
    const { f, el, tabId } = mount({ sessions: SESSIONS, script: frames("text-only"), noSessionsNew: true });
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

  it("shows a session's setup and live changes; Changes opens the review in place, never the Full IDE", async () => {
    const setup = (seq: number, value: Record<string, unknown>): Frame => ({ seq, type: "CUSTOM", name: "orrery.session.setup", value }) as unknown as Frame;
    const changes = frames("ui-changes").filter((x) => (x as { name?: string }).name === "orrery.session.changes")[0]!;
    const { f, el, tabId } = mount({
      sessions: SESSIONS,
      history: { "api-refactor": [setup(1, { phase: "resolving" }), setup(2, { phase: "install", line: "npm ci" }), { ...changes, seq: 3 }] },
      // the session's workspace (its `sessions.list` label), read by `harness_file_diff`
      files: { "kouji-dev/orrery|new.rs": { old: "", new: "fn main() {}\nfn new() {}\n" } },
    });
    ui.setChatTarget(tabId, { via: "local", address: "api-refactor" });
    await render(f);
    expect(el.querySelector("[data-testid=hc-setup]")?.textContent).toBe("setting up");
    const rail = el.querySelector("orrery-session-rail")!;
    expect(rail.querySelector('[aria-label="Setting up"]')).not.toBeNull();
    expect([...rail.querySelectorAll(".o-changes__row:not(.o-changes__row--dir)")].map((x) => x.getAttribute("data-path"))).toEqual(["src/a.rs", "new.rs"]);
    // local: no machine to stream from
    expect(rail.querySelector('[aria-label="Live changes"] .live')?.textContent ?? "").not.toContain("streaming from");
    expect(el.querySelector("[data-testid=hc-open-changes]")?.textContent).toContain("2");
    const tabs = ui.tabs().length;

    // a file in the rail: the review on that file, the conversation kept attached underneath
    rail.querySelector<HTMLElement>('.o-changes__row:not(.o-changes__row--dir)[data-path="new.rs"]')!.click();
    await render(f);
    const review = el.querySelector("app-session-changes")!;
    expect(review).not.toBeNull();
    expect(el.querySelector("orrery-chat")!.classList).toContain("hc-away");
    expect([...review.querySelectorAll("orr-filetree .o-changes__name")].map((x) => x.textContent)).toEqual(["src/a.rs", "new.rs"]);
    expect(review.querySelector("[aria-selected=true] .o-changes__name")?.textContent).toBe("new.rs");
    // a local session: the worktree's own diff, drawn by the chat's edit card
    // (the card's orr-diff is stubbed here: assert the lines it is handed)
    const sc = f.debugElement.query(By.directive(SessionChangesComponent)).componentInstance as { item(): { kind: string; files: { lines: { t: string; text: string }[] }[] } | null };
    expect(review.querySelector("[data-testid=sc-diff]")).not.toBeNull();
    expect(sc.item()!.files[0]!.lines.filter((l) => l.t === "add").map((l) => l.text)).toEqual(["fn main() {}", "fn new() {}"]);
    expect(ui.tabs().length).toBe(tabs);
    expect(backend.clients("api-refactor")).toBe(1);

    // ↑ walks the list; Esc is back to the conversation
    review.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    await render(f);
    expect(review.querySelector("[aria-selected=true] .o-changes__name")?.textContent).toBe("src/a.rs");
    // unreadable there and no edit of it in the conversation: said, not a blank pane
    expect(review.querySelector("[data-testid=sc-nodiff]")?.textContent).toContain("src/a.rs");
    review.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await render(f);
    expect(el.querySelector("app-session-changes")).toBeNull();
    expect(el.querySelector("orrery-chat")!.classList).not.toContain("hc-away");

    // the bar's Changes toggles it, on the first file
    const btn = (el.querySelector("[data-testid=hc-open-changes] button") ?? el.querySelector("[data-testid=hc-open-changes]")) as HTMLButtonElement;
    btn.click();
    await render(f);
    expect(el.querySelector("app-session-changes [aria-selected=true] .o-changes__name")?.textContent).toBe("src/a.rs");
    btn.click();
    await render(f);
    expect(el.querySelector("app-session-changes")).toBeNull();
  });

  it("in Agent mode the panel hands its chat to the deck's changes column; a changed file opens the column, not a review in place", async () => {
    const changes = frames("ui-changes").filter((x) => (x as { name?: string }).name === "orrery.session.changes")[0]!;
    backend = new FixtureHarnessBackend({ sessions: SESSIONS, history: { "api-refactor": [{ ...changes, seq: 1 }] } });
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive, chatHead, openChanges: (p: string | null) => opened.push(p) } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(SessionChangesComponent, { remove: { imports: [OrrIconComponent, OrrFileTreeComponent] }, add: { imports: [IconStub, FileTreeStub] } });
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "local", address: "api-refactor" });
    await render(f);
    const el = f.nativeElement as HTMLElement;
    expect(chatLive()?.address).toBe("api-refactor");
    expect((chatLive()!.state as { changes(): { path: string }[] }).changes().map((c) => c.path)).toEqual(["src/a.rs", "new.rs"]);
    // the rail's file: the deck's column on that file, no in-place review
    const rail = f.debugElement.query(By.css("orrery-session-rail"));
    rail.triggerEventHandler("openChange", "new.rs");
    await render(f);
    expect(opened).toEqual(["new.rs"]);
    expect(el.querySelector("app-session-changes")).toBeNull();
    f.destroy();
    expect(chatLive()).toBeNull();
  });

  it("in the thread (Agent mode): the review queue is the card above the composer; edit, remove, send (one turn) and discard use the ReviewStore", async () => {
    backend = new FixtureHarnessBackend({ sessions: SESSIONS });
    const sent: { address: string; text: string }[] = [];
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive, chatHead, openChanges: () => undefined } },
        // the real service delivers the message as one turn (agent-review.service.ts); here: what it is handed
        {
          provide: AgentReviewService,
          useValue: { sendReview: (key: string, p: ReviewPayload) => sent.push({ address: key.slice("harness:".length), text: assembleReviewMessage(p) }) },
        },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(OrreryReviewCardComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    const reviews = TestBed.inject(ReviewStore);
    const key = "harness:api-refactor";
    const base = { view: "diff" as const, lang: "rust", side: "new" as const, snippet: "", lines: [] as string[] };
    reviews.add(key, { ...base, file: "src/a.rs", fromLine: 12, toLine: 12, note: "rename this" });
    reviews.add(key, { ...base, file: "src/a.rs", fromLine: 20, toLine: 24, note: "extract" });
    reviews.add(key, { ...base, file: "src/b.rs", fromLine: 3, toLine: 3, note: "why?" });
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "local", address: "api-refactor" });
    await render(f);
    const el = f.nativeElement as HTMLElement;

    const card = el.querySelector("orrery-review-card section")!;
    expect(card.querySelector(".title")!.textContent).toBe("Review · 3 comments in 2 files");
    expect(card.querySelector(".sub")!.textContent).toBe("sent as one turn");
    expect([...card.querySelectorAll(".ln")].map((x) => x.textContent)).toEqual(["L12", "L20-24", "L3"]);
    expect(el.querySelector(".dockwrap")!.contains(card)).toBe(true);
    expect([...card.querySelectorAll(".acts kj-button")].map((b) => b.textContent!.trim())).toEqual(["Send review to api-refactor", "Discard"]);

    // edit one, remove one
    const first = card.querySelector<HTMLInputElement>(".row .field")!;
    first.value = "rename it";
    first.dispatchEvent(new Event("change", { bubbles: true }));
    card.querySelectorAll<HTMLButtonElement>(".rm")[1]!.click();
    await render(f);
    expect(reviews.list(key).map((c) => c.note)).toEqual(["rename it", "why?"]);
    expect(el.querySelector("orrery-review-card .title")!.textContent).toBe("Review · 2 comments in 2 files");

    // send: one turn to the session, the queue empties, the card goes
    const note = el.querySelector<HTMLInputElement>("orrery-review-card .note")!;
    note.value = "mind the tests";
    note.dispatchEvent(new Event("change", { bubbles: true }));
    el.querySelectorAll<HTMLElement>("orrery-review-card .acts kj-button")[0]!.click();
    await render(f);
    expect(sent).toHaveLength(1);
    expect(sent[0]!.address).toBe("api-refactor");
    expect(sent[0]!.text).toContain("[general] mind the tests");
    expect(sent[0]!.text).toContain("src/a.rs:12");
    expect(reviews.list(key)).toEqual([]);
    expect(el.querySelector("orrery-review-card section")).toBeNull();

    // discard empties the queue without sending
    reviews.add(key, { ...base, file: "src/c.rs", fromLine: 1, toLine: 1, note: "x" });
    await render(f);
    el.querySelectorAll<HTMLElement>("orrery-review-card .acts kj-button")[1]!.click();
    await render(f);
    expect(reviews.list(key)).toEqual([]);
    expect(sent).toHaveLength(1);
  });

  it("in the deck: the chat draws no banner, the deck's header gets its facts; a chat tab keeps its banner", async () => {
    backend = new FixtureHarnessBackend({ sessions: SESSIONS });
    TestBed.configureTestingModule({
      imports: [HarnessChatPanelComponent],
      providers: [
        provideZonelessChangeDetection(),
        { provide: HARNESS_BACKEND, useValue: backend },
        { provide: ProjectsStore, useValue: { all: signal([]) } },
        { provide: DeckService, useValue: { chatLive, chatHead, openChanges: (p: string | null) => opened.push(p) } },
      ],
    });
    TestBed.overrideComponent(HarnessChatPanelComponent, { remove: { imports: [OrrIconComponent] }, add: { imports: [IconStub] } });
    TestBed.overrideComponent(SessionChangesComponent, { remove: { imports: [OrrIconComponent, OrrFileTreeComponent] }, add: { imports: [IconStub, FileTreeStub] } });
    const f = TestBed.createComponent(HarnessChatPanelComponent);
    f.componentRef.setInput("session", { via: "local", address: "api-refactor" });
    await render(f);
    const el = f.nativeElement as HTMLElement;
    expect(el.querySelector("orrery-chat")).not.toBeNull();
    expect(el.querySelector("orrery-chat .banner")).toBeNull();
    expect(el.querySelector(".hc-bar")).toBeNull();
    expect(chatHead()?.address).toBe("api-refactor");
    expect(chatHead()?.head.title).toBeTruthy();
    f.destroy();
    expect(chatHead()).toBeNull();
  });

  it("names the person for the chat's `you`: the signed-in Cloud account, else the OS user; the avatar shows the initial", async () => {
    const you = async (fixture: HarnessFixture) => {
      const { f, el } = mount({ sessions: SESSIONS, ...fixture });
      await TestBed.inject(CloudService).refresh();
      await render(f);
      (el.querySelector("[data-testid=hc-session]") as HTMLButtonElement).click();
      await render(f);
      const chat = f.debugElement.query(By.directive(OrreryChatComponent)).componentInstance as OrreryChatComponent;
      const name = chat.you();
      TestBed.resetTestingModule();
      return name;
    };
    expect(await you({ cloud: { signedIn: true, account: { name: "Ada Lovelace", github_login: "ada", email: "ada@example.com" } } })).toBe("Ada Lovelace");
    expect(await you({ cloud: { signedIn: true, account: { name: null, github_login: "ada", email: "ada@example.com" } } })).toBe("ada");
    expect(await you({ cloud: { signedIn: true, account: { name: "", github_login: null, email: "ada@example.com" } } })).toBe("ada@example.com");
    expect(await you({ cloud: { signedIn: false }, osUser: "narut" })).toBe("narut");
    expect(await you({ cloud: { signedIn: false }, osUser: null })).toBeNull();
  });

  it("the person's message sits on the right with their initial in the avatar", async () => {
    const { f, el } = mount({ sessions: SESSIONS, script: frames("text-only"), cloud: { signedIn: false }, osUser: "narut" });
    await TestBed.inject(CloudService).refresh();
    await render(f);
    (el.querySelector("[data-testid=hc-session]") as HTMLButtonElement).click();
    await render(f);
    const chat = f.debugElement.query(By.directive(OrreryChatComponent)).componentInstance as unknown as { state(): { send(t: string): Promise<unknown> } | null };
    void chat.state()?.send("hello there");
    await render(f);
    const mine = el.querySelector("article.o-turn--user");
    expect(mine?.textContent).toContain("hello there");
    expect(mine?.querySelector(".o-turn__avatar")?.textContent?.trim()).toBe("N");
    expect(mine?.querySelector(".o-turn__avatar")?.getAttribute("aria-label")).toBe("narut");
  });
});

describe("fileEdits", () => {
  const hunk = (text: string) => ({ t: "hunk" as const, text });
  const add = (b: number, text: string) => ({ t: "add" as const, b, text });
  it("takes one file's orr-diff lines out of edit cards that hold several, across turns", () => {
    const items = [
      { kind: "edits" as const, key: "t1", title: "edited 2 files", add: 2, del: 0, open: false, diff: [],
        files: [
          { name: "a.rs", add: 1, del: 0, lines: [hunk("@@ -0,0 +1,1 @@"), add(1, "fn a()")] },
          { name: "b.rs", add: 1, del: 0, lines: [hunk("@@ -0,0 +1,1 @@"), add(1, "fn b()")] },
        ] },
      { kind: "user" as const, key: "u", text: "more", via: null, steer: false },
      { kind: "edits" as const, key: "t2", title: "edited 1 file", add: 1, del: 0, open: false, diff: [],
        files: [{ name: "a.rs", add: 1, del: 0, lines: [hunk("@@ -1,0 +2,1 @@"), add(2, "fn a2()")] }] },
    ];
    const a = fileEdits(items, "a.rs")!;
    expect(a.add).toBe(2);
    expect(a.lines.map((r) => r.text)).toEqual(["@@ -0,0 +1,1 @@", "fn a()", "@@ -1,0 +2,1 @@", "fn a2()"]);
    expect(fileEdits(items, "b.rs")!.lines.map((r) => r.text)).toEqual(["@@ -0,0 +1,1 @@", "fn b()"]);
    expect(fileEdits(items, "c.rs")).toBeNull();
  });
});

describe("chatRows", () => {
  it("draws hunks with context, numbered as a unified diff", () => {
    const before = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].join("\n") + "\n";
    const after = ["a", "b", "c", "D", "e", "f", "g", "h", "i", "j", "k"].join("\n") + "\n";
    const rows = chatRows(diffLines(before, after, 1));
    expect(rows.map((r) => `${r.sign}${r.n} ${r.text}`)).toEqual([
      "@ @@ -3,3 +3,3 @@",
      " 3 c",
      "-4 d",
      "+4 D",
      " 5 e",
      "@ @@ -10,1 +10,2 @@",
      " 10 j",
      "+11 k",
    ]);
    expect(chatRows(diffLines("x\n", "x\r\n"))).toEqual([]);
    expect(chatRows(diffLines("", "new\n")).map((r) => r.text)).toEqual(["@@ -0,0 +1,1 @@", "new"]);
  });
});
