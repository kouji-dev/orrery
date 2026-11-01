/**
 * Ink on `orrery-client/1` (plan 36 task 10): `<App>`'s `Connection` is built
 * over a `ClientChannel`, so an installed Ink package draws through the same
 * messages any client gets. The channel itself is tested in `@getorrery/client`.
 */

import { describe, expect, it } from "vitest";

import type { ClientChannel, Frame } from "@getorrery/client/node";

import { channelConnection, endpointKind } from "../src/index.js";

function fakeChannel(frames: Frame[]) {
  const calls: Array<[string, ...unknown[]]> = [];
  const rec =
    (name: string) =>
    async (...args: unknown[]) => {
      calls.push([name, ...args]);
      return {};
    };
  const channel = {
    grants: ["draw", "tty"],
    protocol: "orrery-client/1",
    async *frames() {
      yield* frames;
    },
    submit: rec("submit"),
    cancel: rec("cancel"),
    consent: rec("consent"),
    intent: rec("intent"),
    uiIntent: rec("uiIntent"),
    command: rec("command"),
    reattach: rec("reattach"),
    watch: async (ext: string, key: string, on: (v: unknown) => void) => {
      calls.push(["watch", ext, key]);
      on("now");
      return async () => {
        calls.push(["unwatch", ext, key]);
      };
    },
    detach: rec("detach"),
    close: () => {
      calls.push(["close"]);
    },
  } as unknown as ClientChannel;
  return { channel, calls };
}

describe("channelConnection", () => {
  it("passes frames through and maps each intent to its control call", async () => {
    const seen: Frame[] = [{ type: "RUN_STARTED", seq: 1 } as Frame];
    const { channel, calls } = fakeChannel(seen);
    const connection = channelConnection(channel);

    const got: number[] = [];
    for await (const frame of connection.frames()) got.push(frame.seq);
    expect(got).toEqual([1]);

    await connection.submit("hi");
    await connection.cancel("turn-1");
    await connection.answer("p1", "allow-once");
    await connection.intent("q", { pick: 2 });
    await connection.uiIntent!("n", "press", null);
    await connection.command!("model", "fast");
    await connection.attach("s", 5);
    expect(calls).toEqual([
      ["submit", "hi"],
      ["cancel"],
      ["consent", "p1", "allow-once"],
      ["intent", "q", { pick: 2 }],
      ["uiIntent", "n", "press", null],
      ["command", "model", "fast"],
      ["reattach", 5],
    ]);
  });

  it("a first attach is not a re-attach: the channel attached when it connected", async () => {
    const { channel, calls } = fakeChannel([]);
    await channelConnection(channel).attach("s");
    expect(calls).toEqual([]);
  });

  it("watches and stops through state/watch", async () => {
    const { channel, calls } = fakeChannel([]);
    const values: unknown[] = [];
    const stop = await channelConnection(channel).watch!("theme", "current", (v) => values.push(v));
    await stop();
    expect(values).toEqual(["now"]);
    expect(calls).toEqual([
      ["watch", "theme", "current"],
      ["unwatch", "theme", "current"],
    ]);
  });

  it("close ends the channel", () => {
    const { channel, calls } = fakeChannel([]);
    channelConnection(channel).close();
    expect(calls).toEqual([["close"]]);
  });
});

describe("endpointKind", () => {
  it("sends pipe:, tcp:// and stdio to the client channel, http to serve's listener", () => {
    expect(endpointKind("tcp://127.0.0.1:9")).toBe("channel");
    expect(endpointKind("pipe:orrery-client-1-ab")).toBe("channel");
    expect(endpointKind("stdio")).toBe("channel");
    expect(endpointKind("http://127.0.0.1:9")).toBe("http");
    expect(endpointKind("https://x@host")).toBe("http");
  });
});
