/**
 * The default entry is browser-safe (platform plan 04): nothing reachable from
 * `src/index.ts` imports a `node:` module or `@getorrery/ext` (the Node channel).
 * Those are `@getorrery/client/node`'s, and the package's `exports` say so.
 */

import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

const src = join(dirname(fileURLToPath(import.meta.url)), "../src");

/** Every module specifier a file imports or re-exports, type-only imports excluded. */
function specifiers(file: string): string[] {
  const text = readFileSync(file, "utf8");
  const out: string[] = [];
  for (const m of text.matchAll(/^\s*(import|export)\s+(type\s+)?[^;]*?from\s+"([^"]+)"/gms)) {
    if (m[2]) continue;
    out.push(m[3]!);
  }
  for (const m of text.matchAll(/import\(\s*"([^"]+)"\s*\)/g)) out.push(m[1]!);
  return out;
}

/** The files reachable from `entry` by relative imports, and every bare specifier they name. */
function graph(entry: string): { files: string[]; bare: Set<string> } {
  const seen = new Set<string>();
  const bare = new Set<string>();
  const walk = (file: string) => {
    if (seen.has(file)) return;
    seen.add(file);
    for (const s of specifiers(file)) {
      if (s.startsWith(".")) walk(resolve(dirname(file), s.replace(/\.js$/, ".ts")));
      else bare.add(s);
    }
  };
  walk(join(src, entry));
  return { files: [...seen], bare };
}

describe("entries", () => {
  it("the default entry reaches no node: module and not the Node channel", () => {
    const { files, bare } = graph("index.ts");
    expect(files.map((f) => f.replaceAll("\\", "/").split("/src/")[1]).sort()).not.toContain("channel.ts");
    const nodeOnly = [...bare].filter((s) => s.startsWith("node:") || s === "@getorrery/ext");
    expect(nodeOnly).toEqual([]);
  });

  it("the node entry has the channel and the disk half of conformance", async () => {
    const { bare } = graph("node.ts");
    expect(bare.has("@getorrery/ext")).toBe(true);
    expect(bare.has("node:fs")).toBe(true);
    const node = await import("../src/node.js");
    expect(typeof node.connectClient).toBe("function");
    expect(typeof node.conformance.loadAll).toBe("function");
    expect(typeof node.AguiSession).toBe("function");
  }, 30_000); // the import compiles the whole entry: seconds on a busy machine

  it("the default entry's conformance parses text but does not read disk", async () => {
    const browser = await import("../src/index.js");
    expect("loadAll" in browser.conformance).toBe(false);
    expect("connectClient" in browser).toBe(false);
    const s = browser.conformance.parse('{"ev":{"seq":1,"type":"RUN_STARTED","threadId":"t","runId":"r"}}\n{"expect":{"last_seq":1,"live":"r","gaps":[],"turns":[]}}', "x");
    expect(s.steps.map((x) => x.kind)).toEqual(["event", "expect"]);
  });

  it("package.json routes `.` by condition, and names `./node`", () => {
    const pkg = JSON.parse(readFileSync(join(src, "../package.json"), "utf8")) as { exports: Record<string, unknown> };
    expect(pkg.exports["."]).toEqual({ node: "./src/node.ts", default: "./src/index.ts" });
    expect(pkg.exports["./node"]).toBe("./src/node.ts");
    expect(pkg.exports["./browser"]).toBe("./src/index.ts");
  });
});

describe("parseAddress", () => {
  it("reads `session` and `machine/session`, and refuses the rest naming the form", async () => {
    const { parseAddress, formatAddress } = await import("../src/index.js");
    expect(parseAddress("api-refactor")).toEqual({ machine: null, session: "api-refactor" });
    expect(parseAddress("cloud-orrery-1/api-refactor")).toEqual({ machine: "cloud-orrery-1", session: "api-refactor" });
    expect(formatAddress({ machine: "m", session: "s" })).toBe("m/s");
    for (const bad of ["", "a/b/c", "/s", "m/", "a b"]) {
      expect(() => parseAddress(bad)).toThrow("expected `session` or `machine/session`");
    }
  });

  it("parseEndpoint knows ws:// and wss:// with a token", async () => {
    const { parseEndpoint } = await import("../src/index.js");
    expect(parseEndpoint("ws://tok@relay.local:8443/attach")).toEqual({ kind: "ws", url: "ws://relay.local:8443/attach", token: "tok" });
    expect(parseEndpoint("wss://relay.orrery.dev")).toEqual({ kind: "ws", url: "wss://relay.orrery.dev" });
    expect(parseEndpoint("http://127.0.0.1:1")).toEqual({ kind: "http", url: "http://127.0.0.1:1" });
  });
});
