/** The pure parts: pending diff, palette filter, formatting, config reading, view models. */
import { describe, expect, it } from "vitest";

import type { ConfigLayer, Machine, SessionSummary } from "../src/app/api/types";
import { agents, extensionStates, keyMap, merged, mergedInventory, permission, profiles, providerStatus, providersLine, configuredProviders } from "../src/app/lib/config";
import { ago, money, monthly, shortDate } from "../src/app/lib/format";
import { filterPalette, moveActive, paletteItems } from "../src/app/lib/palette";
import { defaultsDiff, defaultsWrites, extensionKeyLine, pendingChanges, pendingDiff, pendingLabel, pendingWrites } from "../src/app/lib/pending";
import { byRepo, dotPulses, instancesLabel, machineView, onlineLabel, orrDot, sessionView } from "../src/app/lib/views";
import { nextInstanceName, normalizeCode, stepIndex } from "../src/app/pages/add-machine.page";
import { providerKeyLine } from "../src/app/pages/extensions.page";
import { splitSessions } from "../src/app/pages/home.page";
import { runOnChoices } from "../src/app/shell/new-session.component";
import { PROVIDERS } from "../src/app/lib/catalog";

const layer = (keys: [string, unknown, boolean?][]): ConfigLayer => ({
  layer: "user",
  toml: "",
  keys: keys.map(([key, value, secret]) => ({ key, value: secret ? null : value, secret: !!secret, masked: secret ? `••••${String(value).slice(-4)}` : null, updated_at: 0 })),
});

const machine = (p: Partial<Machine>): Machine => ({
  id: "m1", name: "box", kind: "computer", os: "Windows 11", size: "8 cores", node_version: "0.25.0", repos: [], presence: "online",
  last_seen_at: 1000, active_sessions: 0, created_at: 0, instance: null, ...p,
});

describe("pending diff (Extensions & agents)", () => {
  it("lists only what the toggles changed, in order", () => {
    const saved = { git: true, "web-search": false, agents: true };
    const draft = { git: true, "web-search": true, agents: false };
    expect(pendingChanges(saved, draft)).toEqual([
      { id: "web-search", from: false, to: true },
      { id: "agents", from: true, to: false },
    ]);
    expect(pendingChanges(saved, saved)).toEqual([]);
  });

  it("draws the config.toml diff the design shows", () => {
    expect(pendingDiff([{ id: "web-search", from: false, to: true }])).toEqual([
      { t: "ctx", text: "[extensions.web-search]" },
      { t: "del", text: "enabled = false" },
      { t: "add", text: "enabled = true" },
    ]);
  });

  it("names the count and the keys saving writes", () => {
    expect(pendingLabel(1)).toBe("1 change to save");
    expect(pendingLabel(2)).toBe("2 changes to save");
    expect(pendingWrites([{ id: "git", from: true, to: false }])).toEqual([{ key: "extensions.git.enabled", value: false }]);
    expect(extensionKeyLine("git", true)).toBe("[extensions.git] enabled = true");
  });
});

describe("palette", () => {
  const ms = [machineView(machine({ id: "m1", name: "narut-desktop" }), { machines: [], instances: [], sizes: [], user: null, machineConfigs: {} })];
  const ss = [sessionView({ machine_id: "m1", id: "api-refactor", title: null, repo: "kouji-dev/orrery", agent: "main", state: "waiting", needs_you: true, updated_at: 0 }, [machine({ id: "m1", name: "narut-desktop" })])];
  const items = paletteItems(ms, ss);

  it("lists machines, sessions, then commands", () => {
    expect(items.map((i) => i.group)).toEqual(["Computer", "Session", "Command", "Command", "Command"]);
  });

  it("matches the query against group, label and sub, case-insensitively", () => {
    expect(filterPalette(items, "ORRERY").map((i) => i.label)).toEqual(["api-refactor"]);
    expect(filterPalette(items, "command").map((i) => i.label)).toEqual(["New session…", "Create an instance", "Connect a computer"]);
    expect(filterPalette(items, "windows").map((i) => i.label)).toEqual(["narut-desktop"]);
    expect(filterPalette(items, "nothing like this")).toEqual([]);
  });

  it("shows eight at most and everything for an empty query", () => {
    const many = Array.from({ length: 12 }, (_, i) => ({ ...items[0]!, value: `v${i}` }));
    expect(filterPalette(many, "")).toHaveLength(8);
    expect(filterPalette(items, "  ")).toHaveLength(items.length);
  });

  it("wraps arrow-key movement", () => {
    expect(moveActive(0, -1, 3)).toBe(2);
    expect(moveActive(2, 1, 3)).toBe(0);
    expect(moveActive(0, 1, 0)).toBe(-1);
  });
});

describe("format", () => {
  it("prints money in the server's currency", () => {
    expect(money(835, "EUR")).toBe("€8.35");
    expect(money(900, "EUR")).toBe("€9");
    expect(monthly(1409, "EUR")).toBe("€14.09/mo");
    expect(money(500, "USD")).toBe("$5");
  });

  it("prints ages as the prototype does", () => {
    expect(ago(100, 105)).toBe("now");
    expect(ago(100, 140)).toBe("40s");
    expect(ago(0, 18 * 60)).toBe("18m");
    expect(ago(0, 7200)).toBe("2h");
    expect(ago(null, 1)).toBe("—");
    expect(shortDate("2026-11-01")).toBe("Nov 1");
  });
});

describe("config keys", () => {
  const user = layer([
    ["providers.anthropic.apiKey", "sk-ant-wxyz", true],
    ["extensions.web-search.enabled", true],
    ["permissions.push", "deny"],
    ["agents.reviewer.model", "gemini/2.5-pro"],
    ["agents.reviewer.tools", ["git.*"]],
  ]);
  const mach = layer([
    ["providers.ollama.baseUrl", "http://127.0.0.1:11434"],
    ["extensions.web-search.enabled", false],
  ]);

  it("merges the machine layer over the user layer", () => {
    const m = merged(user, mach);
    expect(extensionStates(m)["web-search"]).toBe(false);
    expect(extensionStates(keyMap(user))["web-search"]).toBe(true);
    // Not in any key: what the node reported (version and enabled), no fixed catalogue.
    const inv = [{ id: "git", version: "1.4.0", enabled: true, kind: null }];
    expect(extensionStates(m, inv)["git"]).toBe(true);
    expect(extensionStates(m)["git"]).toBeUndefined();
  });

  it("merges machines' inventories, keeping the newest version", () => {
    const list = mergedInventory([
      [{ id: "git", version: "1.4.0", enabled: true, kind: null }],
      [{ id: "git", version: "1.10.0", enabled: true, kind: null }, { id: "web-search", version: "0.3.1", enabled: false, kind: null }],
    ]);
    expect(list.map((e) => `${e.id}@${e.version}`)).toEqual(["git@1.10.0", "web-search@0.3.1"]);
  });

  it("reads permissions with the harness fallback", () => {
    expect(permission(keyMap(user), "permissions.push")).toBe("deny");
    expect(permission(keyMap(user), "permissions.shell")).toBe("ask");
  });

  it("says where a provider is set, and never shows a secret", () => {
    const s = providerStatus(keyMap(user), keyMap(mach), "anthropic");
    expect(s.where).toBe("cloud");
    expect(providerStatus(keyMap(user), keyMap(mach), "ollama").where).toBe("machine");
    expect(providerStatus(keyMap(user), keyMap(mach), "openai").where).toBe("");
    const def = PROVIDERS.find((p) => p.id === "anthropic")!;
    expect(providerKeyLine(def, s.credential)).toBe("[providers.anthropic] apiKey = ••••wxyz");
    expect(providerKeyLine(PROVIDERS.find((p) => p.id === "openai")!, null)).toBe('[providers.openai] apiKey = "$OPENAI_API_KEY"');
    expect(providersLine(configuredProviders(keyMap(user), keyMap(null)))).toBe("anthropic (synced)");
    expect(providersLine([])).toBe("none yet");
  });

  it("lists agents, the harness default first even when undeclared", () => {
    const list = agents(keyMap(user));
    expect(list.map((a) => a.name)).toEqual(["default", "reviewer"]);
    expect(list[1]).toMatchObject({ model: "gemini/2.5-pro", tools: ["git.*"], declared: true });
  });
});

describe("view models", () => {
  const raw = [
    machine({ id: "m1", name: "narut-desktop", presence: "online" }),
    machine({ id: "m2", name: "cloud-orrery-1", kind: "instance", presence: "needs", instance: { id: "i1", state: "ready", monthly_cents: 835, currency: "EUR", region: "fsn1" } }),
    machine({ id: "m3", name: "build-box", presence: "offline", last_seen_at: 0 }),
  ];
  const views = raw.map((m) => machineView(m, { machines: raw, instances: [], sizes: [], user: null, machineConfigs: {}, now: 7200 }));

  it("prices instances and counts what is online", () => {
    expect(views[1]).toMatchObject({ isInstance: true, price: "€8.35/mo", where: "Hetzner · fsn1", stateLabel: "needs you" });
    expect(views[0]!.price).toBe("");
    expect(views[2]!.seen).toBe("never seen");
    expect(onlineLabel(views)).toBe("2 of 3 machines online");
    expect(instancesLabel(views)).toBe("1 instance · €8.35/mo");
  });

  it("marks a session that needs you as waiting and groups by repo", () => {
    const s: SessionSummary[] = [
      { machine_id: "m2", id: "a", title: null, repo: "kouji-dev/orrery", agent: null, state: "running", needs_you: true, updated_at: 0 },
      { machine_id: "m1", id: "b", title: "t", repo: "kouji-dev/kouji-ui", agent: "reviewer", state: "done", needs_you: false, updated_at: 0 },
      { machine_id: "m1", id: "c", title: null, repo: "kouji-dev/orrery", agent: "main", state: "running", needs_you: false, updated_at: 0 },
    ];
    const sv = s.map((x) => sessionView(x, raw, 40));
    expect(sv[0]).toMatchObject({ state: "waiting", label: "waiting for you", onInstance: true, agent: "default", last: "40s" });
    expect(byRepo(sv).map((g) => [g.repo, g.sessions.map((x) => x.id)])).toEqual([
      ["kouji-dev/orrery", ["a", "c"]],
      ["kouji-dev/kouji-ui", ["b"]],
    ]);
    expect(splitSessions(sv).active.map((x) => x.id)).toEqual(["a", "c"]);
    expect(splitSessions(sv).earlier.map((x) => x.id)).toEqual(["b"]);
  });

  it("shows a hibernated session as held, not lost", () => {
    const h = sessionView({ machine_id: "m1", id: "h", title: null, repo: "kouji-dev/orrery", agent: "main", state: "hibernated", needs_you: false, updated_at: 0 }, raw, 40);
    expect(h).toMatchObject({ state: "hibernated", label: "hibernated · the next message resumes it", needsYou: false });
    expect(splitSessions([h]).active.map((x) => x.id)).toEqual(["h"]);
  });

  it("shows an offline machine's session as offline and kept, whatever its last state (decision 0013 §7)", () => {
    const off = [machine({ id: "m9", name: "build-box", presence: "offline" })];
    const d = sessionView({ machine_id: "m9", id: "d", title: null, repo: "kouji-dev/orrery", agent: "main", state: "done", needs_you: false, updated_at: 0 }, off, 40);
    expect(d).toMatchObject({ state: "offline", label: "node offline · kept in Cloud" });
    expect(orrDot(d.state)).toBe("offline");
  });

  it("offers online machines to run on, with the repo dot", () => {
    const online = views.filter((m) => m.presence !== "offline").map((m) => ({ ...m, repos: m.id === "m1" ? ["kouji-dev/orrery"] : [] }));
    const c = runOnChoices(online, "kouji-dev/orrery");
    expect(c.map((x) => [x.label, x.hasRepo, x.isInstance, x.note])).toEqual([
      ["narut-desktop", true, false, "repo already there"],
      ["cloud-orrery-1", false, true, "will clone it"],
    ]);
  });
});

describe("status dot (@getorrery/ui orr-dot)", () => {
  it("maps every Cloud state onto an orr-dot state; running and waiting pulse", () => {
    const all = ["online", "needs", "offline", "running", "waiting", "done", "failed", "idle", "hibernated"] as const;
    expect(all.map(orrDot)).toEqual(["online", "waiting", "offline", "running", "waiting", "done", "blocked", "idle", "offline"]);
    expect(all.filter(dotPulses)).toEqual(["needs", "running", "waiting"]);
  });
});

describe("add a machine", () => {
  it("maps instance states onto the five steps", () => {
    expect(["creating", "installing", "joining", "ready", "failed"].map((s) => stepIndex(s as never))).toEqual([0, 1, 3, 4, -1]);
  });
  it("normalises a typed device code", () => {
    expect(normalizeCode("kq7m4txp")).toBe("KQ7M-4TXP");
    expect(normalizeCode("kq7m-4txp-extra")).toBe("KQ7M-4TXP");
    expect(normalizeCode("ab")).toBe("AB");
  });
  it("suggests the next free instance name", () => {
    expect(nextInstanceName(["cloud-orrery-1", "narut-desktop"])).toBe("cloud-orrery-2");
    expect(nextInstanceName([])).toBe("cloud-orrery-1");
  });
});

describe("agent defaults pending", () => {
  const ch = [
    { key: "providers.default", from: "", to: "openai" },
    { key: "providers.openai.model", from: "gpt-4", to: "gpt-5.1" },
  ];
  it("diffs and writes the keys", () => {
    expect(defaultsDiff(ch)).toEqual([
      { t: "ctx", text: "[providers]" },
      { t: "add", text: 'default = "openai"' },
      { t: "ctx", text: "[providers.openai]" },
      { t: "del", text: 'model = "gpt-4"' },
      { t: "add", text: 'model = "gpt-5.1"' },
    ]);
    expect(defaultsWrites(ch)).toEqual([
      { key: "providers.default", value: "openai" },
      { key: "providers.openai.model", value: "gpt-5.1" },
    ]);
  });
});

describe("connect a computer", () => {
  it("installs per OS from the landing site", async () => {
    const { installCommand } = await import("../src/app/lib/catalog");
    expect(installCommand("windows")).toBe("irm https://orrery.kouji.dev/install.ps1 | iex");
    expect(installCommand("macos")).toBe("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
    expect(installCommand("linux")).toBe("curl -fsSL https://orrery.kouji.dev/install.sh | sh");
  });
  it("joins the relay, naming the cloud when known", async () => {
    const { joinCommand } = await import("../src/app/lib/catalog");
    expect(joinCommand("wss://relay.example", "https://cloud.example")).toBe("orrery node join wss://relay.example --cloud https://cloud.example");
    expect(joinCommand("wss://relay.example", null)).toBe("orrery node join wss://relay.example");
  });
  it("opens on the browser's OS", async () => {
    const { detectJoinOs } = await import("../src/app/lib/catalog");
    expect(detectJoinOs("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")).toBe("windows");
    expect(detectJoinOs("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toBe("macos");
    expect(detectJoinOs("Mozilla/5.0 (X11; Linux x86_64)")).toBe("linux");
    expect(detectJoinOs("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)")).toBe("linux");
  });
  it("counts a machine online unless offline", async () => {
    const { isOnline } = await import("../src/app/pages/add-machine.page");
    expect(isOnline({ presence: "online" })).toBe(true);
    expect(isOnline({ presence: "needs" })).toBe(true);
    expect(isOnline({ presence: "offline" })).toBe(false);
    expect(isOnline(undefined)).toBe(false);
  });
});

describe("profiles (harness decision 0060 §3)", () => {
  it("lists default first, always, then each [profile.<name>] once", () => {
    const layer = { keys: [
      { key: "profile.work.model", value: "m", secret: false, masked: null, updated_at: 0 },
      { key: "profile.work.env.GH", value: "$GH", secret: false, masked: null, updated_at: 0 },
      { key: "profile.default.model", value: "x", secret: false, masked: null, updated_at: 0 },
      { key: "profile.ci.extensions", value: ["git"], secret: false, masked: null, updated_at: 0 },
      { key: "providers.anthropic.model", value: "y", secret: false, masked: null, updated_at: 0 },
    ] } as unknown as ConfigLayer;
    expect(profiles(keyMap(layer))).toEqual(["default", "ci", "work"]);
    expect(profiles(keyMap(null))).toEqual(["default"]);
  });
});
