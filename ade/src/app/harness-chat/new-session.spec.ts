/**
 * Agent mode's New session (platform plan 09 B): machine → repository →
 * provider → first message, against a scripted node and Cloud
 * (`FixtureHarnessBackend`): no `orrery`, no network, no model.
 */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { DeckService } from "../deck/deck.service";
import { HarnessFleetService } from "../deck/harness-fleet.service";
import type { DeckCard } from "../deck/deck-model";
import { ProjectsStore } from "../stores/projects.store";
import { UiStore } from "../ui/ui.store";
import { FixtureHarnessBackend, type HarnessFixture } from "./fixture-backend";
import { HARNESS_BACKEND } from "./harness-backend";
import { HarnessMissingService } from "./harness-missing";
import { NewSessionFlow } from "./new-session-flow";

const MACHINES: NonNullable<HarnessFixture["cloud"]>["machines"] = [
  { id: "m-gpu", name: "gpu-box", kind: "server", os: "linux", presence: "online", repos: ["https://github.com/o/api.git"] },
  { id: "m-old", name: "old-laptop", presence: "offline" },
];

function mount(fixture: HarnessFixture = {}) {
  const backend = new FixtureHarnessBackend(fixture);
  const calls: unknown[][] = [];
  const cards = signal<DeckCard[]>([]);
  const deck = {
    cards,
    setFace: (f: string) => calls.push(["setFace", f]),
    reveal: (id: string) => calls.push(["reveal", id]),
    sendToSession: (address: string, text: string) => calls.push(["send", address, text]),
  };
  // the rail lists a session once the fleet looks again
  const joined = new Set<string>();
  const fleet = {
    thisMachineIds: () => joined,
    noteThisMachine: (id: string) => joined.add(id),
    refresh: async () => {
      const local = backend.node.rows.map((r) => `harness:local:${r.id}`);
      const remote = [...backend.remote].flatMap(([m, n]) => n.rows.map((r) => `harness:relay:${m}/${r.id}`));
      cards.set([...local, ...remote].map((id) => ({ id }) as DeckCard));
    },
  };
  TestBed.configureTestingModule({
    providers: [
      provideZonelessChangeDetection(),
      NewSessionFlow,
      { provide: HARNESS_BACKEND, useValue: backend },
      { provide: ProjectsStore, useValue: { all: signal([{ id: "p1", name: "orrery", path: "/code/orrery" }]), pickDirectory: async () => "/code/other" } },
      { provide: DeckService, useValue: deck },
      { provide: HarnessFleetService, useValue: fleet },
      { provide: UiStore, useValue: { flash: (m: string) => calls.push(["flash", m]) } },
    ],
  });
  return { joined, flow: TestBed.inject(NewSessionFlow), backend, calls, missing: TestBed.inject(HarnessMissingService) };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i += 1) await new Promise((r) => setTimeout(r, 0));
}

describe("New session", () => {
  afterEach(() => TestBed.resetTestingModule());

  it("this machine without a provider: machine → repository → provider → prompt; the provider is written through the harness CLI", async () => {
    const { flow, backend, calls } = mount();
    await flow.load();
    expect(flow.steps()).toEqual(["machine", "repo", "provider", "prompt"]);
    expect(flow.machine()).toBe("local");
    expect(flow.repo()).toBe("/code/orrery");
    // the harness's own list, never the fixture
    expect(flow.kinds().map((k) => k.id)).toEqual(["anthropic", "gemini", "ollama", "openai", "openai-compat"]);

    await flow.advance();
    expect(flow.step()).toBe("repo");
    await flow.advance();
    expect(flow.step()).toBe("provider");
    flow.kind.set("anthropic");
    expect(flow.keyPlaceholder()).toBe("$ANTHROPIC_API_KEY, or the key itself");
    expect(flow.hasReasoning()).toBe(true);
    flow.apiKey.set("$ANTHROPIC_API_KEY");
    flow.model.set("claude-sonnet-4-5");
    flow.reasoning.set("high");
    await flow.advance();

    expect(backend.providerWrites).toEqual([{ kind: "anthropic", apiKey: "$ANTHROPIC_API_KEY", baseUrl: null, model: "claude-sonnet-4-5", reasoning: "high", verify: true }]);
    expect(flow.saved()?.default).toBe("anthropic");
    expect(flow.step()).toBe("prompt");
    expect(flow.providerLine()).toBe("anthropic · claude-sonnet-4-5");
    // the file is read back: a second open finds the default and skips the step
    expect((await backend.providers()).default).toBe("anthropic");

    const asked: unknown[] = [];
    const newSession = backend.newSession.bind(backend);
    backend.newSession = (b, t, ask) => (asked.push(ask), newSession(b, t, ask));
    flow.prompt.set("fix the build");
    await flow.advance();
    await settle();
    expect(asked).toEqual([{ repo: "/code/orrery", prompt: "fix the build" }]);
    expect(flow.started()).toMatchObject({ via: "local", address: "fixture-1", repo: "/code/orrery" });
    // opens in Agent mode's chat: the node took the prompt, so the card is only revealed
    expect(calls).toContainEqual(["setFace", "deck"]);
    expect(calls).toContainEqual(["reveal", "harness:local:fixture-1"]);
  });

  it("this machine joined to Cloud is offered once, as This machine", async () => {
    const { flow, joined } = mount({ cloud: { signedIn: true, machines: [{ id: "m-me", name: "my-pc", presence: "online" }, ...MACHINES], nodes: {} } });
    joined.add("m-me");
    await flow.load();
    expect(flow.machines().map((m) => m.id)).toEqual(["local", "m-gpu", "m-old"]);
  });

  it("skips the provider step once this machine has providers.default", async () => {
    const { flow, backend } = mount({ providers: { default: "ollama" } });
    await flow.load();
    expect(flow.steps()).toEqual(["machine", "repo", "prompt"]);
    await flow.advance();
    await flow.advance();
    expect(flow.step()).toBe("prompt");
    expect(flow.providerLine()).toBe("ollama");
    expect(backend.providerWrites).toEqual([]);
  });

  it("a refused key saves nothing, says why, and offers to save unchecked", async () => {
    const { flow, backend } = mount({ providers: { refuse: "`orrery providers add openai`: openai refused the key (401); nothing was saved" } });
    await flow.load();
    flow.step.set("provider");
    flow.kind.set("openai");
    flow.apiKey.set("sk-wrong");
    await flow.advance();
    expect(flow.step()).toBe("provider");
    expect(flow.providerError()).toContain("refused the key");
    expect(flow.canSaveUnchecked()).toBe(true);
    expect(await flow.saveProvider(false)).toBe(true);
    expect(backend.providerWrites.at(-1)).toMatchObject({ kind: "openai", apiKey: "sk-wrong", verify: false });
  });

  it("an endpoint provider needs its endpoint and gets no reasoning key; a keyless one sends no key", async () => {
    const { flow, backend } = mount();
    await flow.load();
    flow.step.set("provider");
    flow.kind.set("openai-compat");
    flow.reasoning.set("high");
    expect(flow.endpoint()).toBe("required");
    // "none needed" (the harness's word), yet some endpoints are keyed: the key stays, optional
    expect(flow.needsKey()).toBe(true);
    expect(flow.hasReasoning()).toBe(false);
    expect(flow.canSave()).toBe(false);
    flow.baseUrl.set("http://gpu:8000/v1");
    expect(flow.canSave()).toBe(true);
    await flow.saveProvider();
    expect(backend.providerWrites.at(-1)).toMatchObject({ kind: "openai-compat", baseUrl: "http://gpu:8000/v1", reasoning: null });
    flow.saved.set(null);
    flow.kind.set("ollama");
    flow.apiKey.set("ignored");
    expect(flow.needsKey()).toBe(false);
    expect(flow.endpointPlaceholder()).toBe("http://localhost:11434");
    await flow.saveProvider();
    expect(backend.providerWrites.at(-1)).toMatchObject({ kind: "ollama", apiKey: null });
  });

  it("another machine: no provider step; it says to set providers in Orrery Cloud → Agent defaults, and starts there", async () => {
    const { flow, backend, calls } = mount({
      cloud: { signedIn: true, machines: MACHINES, nodes: { "m-gpu": { sessions: [] } } },
    });
    await flow.load();
    const offline = flow.machines().find((m) => m.id === "m-old")!;
    expect(offline.off).toContain("offline");
    flow.pickMachine("m-old");
    expect(flow.machine()).toBe("local");

    flow.pickMachine("m-gpu");
    expect(flow.steps()).toEqual(["machine", "repo", "prompt"]);
    // its own repositories, never this machine's paths
    expect(flow.repoOptions().map((r) => r.value)).toEqual(["https://github.com/o/api.git", ""]);
    // the fixture backend cannot ask Cloud: the note says where providers come from
    expect(flow.remoteProviderNote()).toBe("gpu-box uses the providers set in Orrery Cloud → Agent defaults (or its own config.toml).");
    flow.remoteProvider.set(false);
    expect(flow.remoteProviderNote()).toBe("No provider yet on gpu-box — type /providers in the session or set one in Cloud.");
    // the way out: Cloud's Providers for that machine
    expect(flow.cloudLink()).toEqual({ url: "https://cloud.fixture/extensions?machine=m-gpu&tab=providers", label: "Set one in Cloud" });
    flow.remoteProvider.set(true);
    expect(flow.remoteProviderNote()).toBeNull();
    expect(flow.agentDefaultsUrl()).toBe("https://cloud.fixture/extensions?machine=m-gpu&tab=agents");
    expect(flow.cloudLink()).toEqual({ url: "https://cloud.fixture/extensions?machine=m-gpu&tab=agents", label: "Open Agent defaults" });
    flow.gitUrl.set("https://github.com/o/web.git");
    flow.step.set("prompt");
    await flow.advance();
    await settle();
    expect(backend.providerWrites).toEqual([]);
    expect(backend.remote.get("m-gpu")!.sent.find((r) => r["t"] === "sessions.new")).toMatchObject({ repo: "https://github.com/o/web.git" });
    expect(flow.started()).toMatchObject({ via: "relay", address: "m-gpu/m-gpu-1", machineName: "gpu-box" });
    expect(calls).toContainEqual(["reveal", "harness:relay:m-gpu/m-gpu-1"]);
  });

  it("says why there is no other machine: signed out, or none on the account", async () => {
    const out = mount();
    await out.flow.load();
    expect(out.flow.machines().map((m) => m.id)).toEqual(["local"]);
    expect(out.flow.machinesNote()).toContain("Sign in to Orrery Cloud");
    TestBed.resetTestingModule();
    const none = mount({ cloud: { signedIn: true, machines: [] } });
    await none.flow.load();
    expect(none.flow.machinesNote()).toContain("No other machine on your account yet");
  });

  it("no harness on this machine: the install hook hears it and this machine cannot be picked", async () => {
    const { flow, missing } = mount({ noHarness: true });
    await flow.load();
    expect(missing.missing()).toContain("no harness `orrery` found");
    const local = flow.machines()[0]!;
    expect(local.off).toBe("The Orrery Harness is not installed on this machine");
    expect(flow.canAdvance()).toBe(false);
    expect(flow.steps()).not.toContain("provider");
  });

  it("a refused sessions.new says what the node said, and the dialog stays open", async () => {
    const { flow, calls } = mount({ providers: { default: "ollama" }, startFails: "`orrery node up` failed (exit 6): no workspace at /nope" });
    await flow.load();
    flow.step.set("prompt");
    await flow.advance();
    expect(flow.started()).toBeNull();
    expect(flow.startError()).toBe("This machine did not start the session: `orrery node up` failed (exit 6): no workspace at /nope");
    expect(calls.some((c) => c[0] === "reveal")).toBe(false);
  });

  it("an older node (no sessions.new): the first message is sent once the chat is up", async () => {
    const { flow, calls } = mount({ providers: { default: "ollama" }, noSessionsNew: true });
    await flow.load();
    flow.step.set("prompt");
    flow.prompt.set("hello");
    await flow.advance();
    await settle();
    expect(calls).toContainEqual(["send", "fixture-1", "hello"]);
  });
});
