/**
 * Platform decision 0014 §8: a session that moves closes its clients with
 * `orrery.moved { machine, epoch }`; `sessionConnection` re-attaches to the
 * same session id on that machine (through `follow`), and every request
 * after goes there. `handoff(to)` asks for the move.
 */

import { describe, expect, it } from "vitest";

import { sessionConnection } from "../src/public-api";

type Frame = { seq: number; type: string; name?: string; value?: unknown };

/** An `AguiSession`, as far as the chat uses one. */
function fake(name: string, frames: Frame[], log: string[]) {
  return {
    conn: 0,
    declare: () => undefined,
    attach: async (address: string) => void log.push(`${name} attach ${address}`),
    async *events() {
      for (const f of frames) yield f;
    },
    submit: async (text: string) => (log.push(`${name} submit ${text}`), null),
    handoff: async (to: string) => (log.push(`${name} handoff ${to}`), { started: true }),
    close: async () => void log.push(`${name} close`),
    cancel: async () => undefined,
    answer: async () => undefined,
    intent: async () => undefined,
    uiIntent: async () => undefined,
  };
}

describe("a moved session", () => {
  it("follows the session to its machine and sends there from then on", async () => {
    const log: string[] = [];
    const moved = { seq: 3, type: "CUSTOM", name: "orrery.moved", value: { session: "s-1", machine: "m-vps", machine_name: "vps", epoch: 2 } };
    const pc = fake("pc", [{ seq: 1, type: "RUN_STARTED" }, moved, { seq: 4, type: "RUN_FINISHED" }], log);
    const vps = fake("vps", [{ seq: 1, type: "CUSTOM", name: "orrery.session.setup", value: { phase: "ready" } }], log);
    const followed: unknown[] = [];
    const conn = sessionConnection(pc as never, "m-pc/s-1", undefined, async (m) => (followed.push(m), vps as never));
    await conn.handoff!("vps");
    const seen: Frame[] = [];
    for await (const f of conn.frames()) seen.push(f as Frame);
    expect(seen.map((f) => f.name ?? f.type)).toEqual(["RUN_STARTED", "orrery.moved", "orrery.session.setup"]);
    expect(followed).toEqual([moved.value]);
    await conn.submit("go on");
    expect(log).toEqual(["pc attach m-pc/s-1", "pc handoff vps", "pc close", "vps attach m-vps/s-1", "vps submit go on"]);
  });

  it("stops at the move when nothing follows it", async () => {
    const log: string[] = [];
    const moved = { seq: 3, type: "CUSTOM", name: "orrery.moved", value: { session: "s-1", machine: "m-vps" } };
    const conn = sessionConnection(fake("pc", [moved, { seq: 4, type: "RUN_FINISHED" }], log) as never, "s-1");
    const seen: Frame[] = [];
    for await (const f of conn.frames()) seen.push(f as Frame);
    expect(seen.map((f) => f.name ?? f.type)).toEqual(["orrery.moved"]);
  });
});
