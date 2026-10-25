/** Platform plans 11 and 14, the pure parts: a machine's provider in effect, pending local changes (older nodes), the history lines. */
import { describe, expect, it } from "vitest";

import type { ConfigLayer, Machine } from "../src/app/api/types";
import { machineHasProvider, pendingLocal } from "../src/app/lib/config";
import { entryChange, entryWho } from "../src/app/ui/config-history.component";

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

describe("config history lines", () => {
  it("reads a change, an addition and a removal", () => {
    expect(entryChange({ prev_shown: "a", new_shown: "b" })).toBe("a → b");
    expect(entryChange({ prev_shown: null, new_shown: "••••9z9z" })).toBe("not set → ••••9z9z");
    expect(entryChange({ prev_shown: "x", new_shown: null })).toBe("x → removed");
  });
  it("says who and how", () => {
    expect(entryWho({ origin: "hand", by_client: null }, "studio-pc")).toBe("studio-pc, by hand");
    expect(entryWho({ origin: "web", by_client: "web" }, null)).toBe("the web");
    expect(entryWho({ origin: "restore", by_client: "web" }, null)).toBe("the web, restored");
  });
});
