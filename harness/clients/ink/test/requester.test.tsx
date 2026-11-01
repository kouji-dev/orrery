/**
 * A question asked on another connection (decision 0058 §5, fixture
 * `question-foreign-requester`): drawn read-only, "<client> is choosing…",
 * no selection keys, and Enter sends no intent.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client/node";

import { App, type Connection } from "../src/app.js";
import { Screen } from "../src/screen.js";
import { FakeConnection, frames, settle } from "./fake.js";

const DOWN = "\u001B[B";
const ENTER = "\r";

/** The fixture up to the open question: `requester` is conn 7, `ink`. */
const asked = (): Frame[] => frames("question-foreign-requester").slice(0, 2);

/** A fullscreen document with a dock, at seq 0 so the fixture's numbering stands. */
function layout(overlay: Record<string, unknown> | null = null): Frame {
  const nodes: Record<string, unknown> = {
    root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", ...(overlay ? ["overlay"] : []), "dock", "input", "footer"] },
    banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
    thread: { type: "thread" },
    dock: { type: "dock" },
    input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
    footer: { type: "footer", children: ["status"] },
    status: { type: "status", state: "idle", title: "ready" },
    ...(overlay ? { overlay: { type: "overlay", children: ["pick"] }, pick: overlay } : {}),
  };
  return { seq: 0, type: "STATE_SNAPSHOT", snapshot: { ui: { root: "root", nodes } } } as unknown as Frame;
}

function connect(list: Frame[], conn: number): FakeConnection & Connection {
  return Object.assign(new FakeConnection(list), { conn });
}

async function done(ui: ReturnType<typeof render>, connection: FakeConnection): Promise<void> {
  connection.close();
  await settle(4);
  ui.unmount();
  await settle(2);
  ui.cleanup();
}

describe("another connection's question, fullscreen", () => {
  for (const width of [80, 40]) {
    it(`is drawn read-only with who is choosing, at ${width} columns, and Enter sends nothing`, async () => {
      const connection = connect([layout(), ...asked()], 3);
      const ui = render(<App connection={connection} session="sess-1" width={width} height={24} />);
      await settle(16);
      const out = ui.lastFrame() ?? "";
      expect(out, out).toContain("ink is choosing…");
      expect(out).toContain("Which model?");
      expect(out).not.toContain("enter choose");
      for (const line of out.split("\n")) expect([...line].length).toBeLessThanOrEqual(width);
      ui.stdin.write(DOWN);
      await settle(2);
      ui.stdin.write(ENTER);
      await settle(4);
      expect(connection.of("intent")).toEqual([]);
      await done(ui, connection);
    });
  }

  it("is this client's own when the requester is its connection: it answers", async () => {
    const connection = connect([layout(), ...asked()], 7);
    const ui = render(<App connection={connection} session="sess-1" width={80} height={24} />);
    await settle(16);
    expect(ui.lastFrame()).not.toContain("is choosing…");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("intent").map((c) => c.args)).toEqual([["q-1", { choice: "a" }]]);
    await done(ui, connection);
  });
});

describe("another connection's question, without a layout", () => {
  it("says who is choosing and leaves the keys to the composer", async () => {
    const connection = connect(asked(), 3);
    const ui = render(<App connection={connection} session="sess-1" width={40} />);
    await settle(12);
    const out = ui.lastFrame() ?? "";
    expect(out).toContain("ink is choosing…");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("intent")).toEqual([]);
    await done(ui, connection);
  });
});

describe("an overlay picker with another connection's requester", () => {
  const picker = (conn: number) => ({
    type: "element",
    el: "skills",
    props: { items: [{ name: "alpha", summary: "a" }, { name: "beta", summary: "b" }], requester: { conn, client: "ade" } },
  });
  const screenOf = (requester: number, own: number): Screen => {
    const store = new SurfaceStore();
    store.apply(layout(picker(requester)));
    const s = new Screen(store, "graphite");
    s.conn = own;
    s.sync();
    return s;
  };

  it("takes no keys and says who is choosing", () => {
    const s = screenOf(7, 3);
    expect(s.activeNode()).toBeNull();
    expect(Screen.text(s.draw(40, 24))).toContain("ade is choosing…");
    expect(s.key({ code: "enter" }).filter((o) => o.t === "ui")).toEqual([]);
  });

  it("is this client's to choose in when it asked", () => {
    const s = screenOf(7, 7);
    expect(s.activeNode()?.[0]).toBe("pick");
    expect(Screen.text(s.draw(40, 24))).not.toContain("is choosing…");
  });
});
