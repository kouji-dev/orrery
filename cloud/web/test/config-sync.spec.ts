/** Platform plan 11, the pure parts: a machine's provider in effect, pending local changes, the resolve body. */
import { describe, expect, it } from "vitest";

import type { ConfigLayer, Machine } from "../src/app/api/types";
import { machineHasProvider, pendingLocal } from "../src/app/lib/config";
import { resolveBody, shownValue } from "../src/app/ui/local-changes.component";

const layer = (keys: [string, unknown][]): ConfigLayer => ({ layer: "user", toml: "", keys: keys.map(([key, value]) => ({ key, value, secret: false, masked: null, updated_at: 0 })) });
const m = (id: string, extra: Partial<Machine> = {}) => ({ id, name: id, ...extra }) as Machine;

describe("machineHasProvider", () => {
  it("prefers what the node reports", () => {
    expect(machineHasProvider(m("a", { provider: "gemini" }), null, null)).toBe(true);
    expect(machineHasProvider(m("a", { provider: null }), layer([["providers.openai.apiKey", "x"]]), null)).toBe(false);
  });
  it("else reads Cloud's layers, then a provider the machine keeps locally", () => {
    expect(machineHasProvider(m("a"), layer([]), layer([]))).toBe(false);
    expect(machineHasProvider(m("a"), layer([["providers.gemini.auth", "oauth"]]), null)).toBe(true);
    expect(machineHasProvider(m("a"), layer([]), null, [{ key: "providers.ollama.baseUrl", shown: "http://x" }])).toBe(true);
    expect(machineHasProvider(m("a"), layer([]), null, [{ key: "providers.ollama.baseUrl", shown: null }])).toBe(false);
  });
});

describe("pendingLocal", () => {
  const changes = {
    a: [{ key: "providers.default", origin: "hand" }, { key: "providers.gemini.model", origin: "flow" }],
    b: [{ key: "agents.x.model", origin: "join" }],
  };
  it("names each machine's unanswered keys, never a flow's", () => {
    expect(pendingLocal([m("a"), m("b")], changes, null)).toEqual([
      { machineId: "a", machine: "a", keys: ["providers.default"], join: false },
      { machineId: "b", machine: "b", keys: ["agents.x.model"], join: true },
    ]);
    expect(pendingLocal([m("a"), m("b")], changes, "b", (k) => k.startsWith("providers."))).toEqual([]);
  });
});

describe("resolveBody", () => {
  it("ticked rows up or down; unticked left pending; scope only for this machine", () => {
    const rows = [
      { key: "a", on: true, pick: "machine" as const },
      { key: "b", on: true, pick: "cloud" as const },
      { key: "c", on: false, pick: "machine" as const },
    ];
    expect(resolveBody(rows)).toEqual({ upload: ["a"], use_cloud: ["b"] });
    expect(resolveBody(rows, "machine")).toEqual({ upload: ["a"], use_cloud: ["b"], scope: "machine" });
    expect(shownValue(null, "machine")).toBe("removed here");
    expect(shownValue(null, "cloud")).toBe("not set");
  });
});
