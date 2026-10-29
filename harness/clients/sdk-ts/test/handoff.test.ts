/**
 * Platform decision 0014 §8: `session.handoff { to }` asks the node to move
 * the session, and `orrery.moved { machine, epoch }` is the frame a client
 * re-attaches on. Driven against a fetch that plays the host.
 */

import { afterEach, describe, expect, it, vi } from "vitest";

import { AguiSession, MOVED, movedOf } from "../src/session.js";

afterEach(() => vi.unstubAllGlobals());

describe("handoff", () => {
  it("sends session.handoff with the machine and the answers it was given", async () => {
    const sent: Record<string, unknown>[] = [];
    vi.stubGlobal("fetch", async (_url: string, init?: RequestInit) => {
      sent.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
      return new Response(JSON.stringify({ started: true }));
    });
    const session = AguiSession.connect("http://127.0.0.1:1");
    await session.attach("s-1");
    await expect(session.handoff("vps", { untracked: "skip", turn: "wait" })).resolves.toEqual({ started: true });
    expect(sent.at(-1)).toMatchObject({ t: "session.handoff", session: "s-1", to: "vps", untracked: "skip", turn: "wait" });
    await session.handoff("pc");
    expect(sent.at(-1)).not.toHaveProperty("untracked");
  });

  it("reads orrery.moved, and nothing else, as a move", () => {
    const moved = { seq: 9, type: "CUSTOM", name: MOVED, value: { session: "s-1", machine: "m-vps", machine_name: "vps", epoch: 2, by: "orrery", at: 1 } };
    expect(movedOf(moved as never)).toEqual(moved.value);
    expect(movedOf({ seq: 1, type: "CUSTOM", name: "orrery.session.setup", value: { phase: "ready" } } as never)).toBeNull();
    expect(movedOf({ seq: 1, type: "CUSTOM", name: MOVED, value: { epoch: 2 } } as never)).toBeNull();
  });
});
