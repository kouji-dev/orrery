/**
 * Plan 42 W4.1 (decision 0093): the client as a library. A registered
 * component draws its kind, as React inline and as rows in the full screen
 * and the catalog; an unknown kind keeps the fallback; a bad id is refused
 * with the fix.
 */

import type { Frame } from "@getorrery/client";
import type { Placed, Surface, UiDoc } from "@getorrery/protocol";
import { afterEach, describe, expect, it } from "vitest";

import type { Node } from "../src/catalog.js";
import type { ComponentProps } from "../src/index.js";

// Colours on for this file (truecolor), so a component's styles reach its
// rows and the frame. Set before Ink (and its colour detection) loads.
process.env.FORCE_COLOR = "3";
// Off Windows the client reads truecolor from this, not from Ink's level.
process.env.COLORTERM = "truecolor";
const { Text } = await import("ink");
const { render } = await import("ink-testing-library");
const { draw, plainRows } = await import("../src/catalog.js");
const { Misconfigured, componentLines, createClient, probeCase } = await import("../src/index.js");
const { clearRenderers } = await import("../src/registry.js");
const { from } = await import("@getorrery/cells");
const { SurfaceNode, drawable } = await import("../src/surfaces/index.js");
const { App } = await import("../src/app.js");
const { FakeConnection, frames, settle } = await import("./fake.js");

afterEach(() => {
  clearRenderers();
});

function Gantt({ props, width }: ComponentProps) {
  const tasks = (props["tasks"] as unknown[] | undefined) ?? [];
  return <Text>GANTT {tasks.length} tasks at {width}</Text>;
}

const gantt = () => createClient({ components: { "acme.gantt": Gantt } });

function surface(kind: string): Surface {
  return {
    id: "g-1",
    kind: {
      t: "custom",
      kind,
      payload: { tasks: [{ name: "build" }, { name: "ship" }] },
      fallback: { kind: { t: "text", value: "the fallback" } },
    },
  } as unknown as Surface;
}

function node(kind: string): Node {
  return {
    type: "custom",
    kind,
    props: { tasks: [{ name: "build" }] },
    fallback: { type: "text", value: "the fallback" },
  } as unknown as Node;
}

describe("createClient", () => {
  it("registers and draws a custom kind", () => {
    gantt();
    const ui = render(<SurfaceNode node={drawable(surface("acme.gantt"))} width={40} />);
    const frame = ui.lastFrame() ?? "";
    expect(frame).toContain("GANTT 2 tasks at 40");
    expect(frame).not.toContain("the fallback");
    ui.unmount();

    // The full screen and the catalog draw rows: the same component, as text.
    expect(plainRows(componentLines("acme.gantt", { tasks: [] }, 30) ?? [])).toEqual(["GANTT 0 tasks at 30"]);
    const rows = plainRows(draw(node("acme.gantt"), {}, false, 40, false)).join("\n");
    expect(rows).toContain("GANTT 1 tasks at 40");
    expect(rows).not.toContain("the fallback");
  });

  it("an unknown kind falls back", () => {
    gantt();
    expect(componentLines("other.thing", {}, 40)).toBeNull();
    const ui = render(<SurfaceNode node={drawable(surface("other.thing"))} width={40} />);
    expect(ui.lastFrame()).toContain("the fallback");
    ui.unmount();
    expect(plainRows(draw(node("other.thing"), {}, false, 40, false)).join("\n")).toContain("the fallback");
  });

  it("refuses a kind that is not an element id, with the fix", () => {
    expect(() => createClient({ components: { gantt: Gantt } })).toThrow(Misconfigured);
    expect(() => createClient({ components: { gantt: Gantt } })).toThrow("<ext>.<name>");
    expect(() => createClient({ components: { ".gantt": Gantt } })).toThrow("<ext>.<name>");
    expect(componentLines("gantt", {}, 40)).toBeNull();
  });

  it("refuses a kind registered twice to another component", () => {
    gantt();
    expect(() => gantt()).not.toThrow();
    expect(() => createClient({ components: { "acme.gantt": () => <Text>other</Text> } })).toThrow("registered twice");
  });

  it("with no components is the shipped client", () => {
    expect(() => createClient()).not.toThrow();
    expect(componentLines("acme.gantt", {}, 40)).toBeNull();
  });

  it("the fixture probe counts a registered kind as drawn", () => {
    gantt();
    expect(probeCase("acme.gantt", { tasks: [] })).toBeNull();
    expect(probeCase("consent", {})).toBeNull();
    expect(probeCase("other.thing", {})).toContain("createClient");
  });
});

/** Green, and a bold RGB orange: what the full screen must keep. */
function Coloured({ props }: ComponentProps) {
  return (
    <Text>
      <Text color="green">done {String(props["n"])}</Text> <Text bold color="#ff8800">late</Text>
    </Text>
  );
}

/** The ui-notify layout with `acme.gantt` placed in the right pane. */
function placedGantt(): Frame {
  const snap = structuredClone(frames("ui-notify")[0]!) as Frame & { snapshot: { ui: UiDoc } };
  const doc = snap.snapshot.ui;
  const id = "placed:ext:acme:gantt";
  const p: Placed = { id: "gantt", owner: "ext:acme", placement: "pane.right", title: "Roadmap" };
  const surface = {
    kind: { t: "custom", kind: "acme.gantt", payload: { n: 3 }, fallback: { kind: { t: "text", value: "the fallback" } } },
  } as unknown as Surface;
  doc.nodes[id] = { type: "surface", surface };
  doc.placed = { [id]: p };
  (doc.nodes[doc.root] as { right?: string[] }).right = [id];
  return { ...snap, seq: 1 } as Frame;
}

describe("a component in the full screen", () => {
  it("keeps its colours and styles as classes", () => {
    createClient({ components: { "acme.gantt": Coloured } });
    const [row] = componentLines("acme.gantt", { n: 3 }, 30) ?? [];
    const runs = (row ?? []).filter((s) => s.k === "t" && s.text.trim() !== "");
    expect(runs).toContainEqual({ k: "t", text: "done 3", cls: "ok" });
    expect(runs).toContainEqual({ k: "t", text: "late", cls: "b fg#ff8800" });
  });

  it("draws on the first frame, colours kept, never the fallback", async () => {
    createClient({ components: { "acme.gantt": Coloured } });
    const connection = new FakeConnection([placedGantt()]);
    const ui = render(<App connection={connection} session="s" width={120} height={30} />);
    await settle(10);
    // Every frame that draws the pane draws the component: none waited for a tick.
    const panes = ui.frames.filter((f) => f.includes("Roadmap"));
    expect(panes.length).toBeGreaterThan(0);
    for (const f of panes) {
      expect(f).toContain("done 3");
      expect(f).not.toContain("the fallback");
    }
    // The RGB orange, as given; green as the theme's `ok` (graphite #57c98a).
    expect(panes[0]).toContain("\u001B[38;2;255;136;0m");
    expect(panes[0]).toContain("\u001B[38;2;87;201;138m");
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
  });
});

/** The fixture's `buildgraph.dag`, drawn by the client: its node count, in green. */
function Dag({ props, width }: ComponentProps) {
  const nodes = (props["nodes"] as unknown[] | undefined) ?? [];
  return <Text color="green">DAG {nodes.length} nodes at {width}</Text>;
}

/** Plays `custom-with-fallback` (a tool returns a `custom` surface into the thread); the last frame. */
async function threadFrame(): Promise<string> {
  const connection = new FakeConnection(frames("custom-with-fallback"));
  const ui = render(<App connection={connection} session="s" width={100} height={30} />);
  await settle(10);
  const frame = ui.lastFrame() ?? "";
  connection.close();
  await settle(4);
  ui.unmount();
  await settle(2);
  ui.cleanup();
  return frame;
}

describe("a component inline in the thread", () => {
  it("draws natively through the shared renderer, colours kept", async () => {
    createClient({ components: { "buildgraph.dag": Dag } });
    // The shared renderer's hook: a thread surface (here inside a stack) at the width it is given.
    const stack = { kind: { t: "stack", children: [surface("buildgraph.dag")] } } as unknown as Surface;
    const rows = from.surfaceLines(stack, {}, 50, false);
    expect(plainRows(rows).join("\n")).toContain("DAG 0 nodes at 50");
    expect(rows.flat()).toContainEqual({ k: "t", text: "DAG 0 nodes at 50", cls: "ok" });

    const frame = await threadFrame();
    expect(frame).toMatch(/DAG 3 nodes at \d+/);
    expect(frame).not.toContain("proto -> agui -> kernel");
  });

  it("an unregistered kind still draws its fallback", async () => {
    createClient({ components: { "acme.gantt": Gantt } });
    expect(plainRows(from.surfaceLines(surface("other.thing"), {}, 50, false)).join(" ")).toContain("the fallback");
    const frame = await threadFrame();
    expect(frame).toContain("proto -> agui -> kernel");
    expect(frame).not.toContain("GANTT");
  });
});
