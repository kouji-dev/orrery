/**
 * The conformance scenario `ui-screen`, drawn by the fullscreen layout: the
 * banner, the input the host declared, and the footer.
 *
 * In a file of its own: replaying this scenario and then another fullscreen
 * session in one worker exhausts ink-testing-library's heap — an open item in
 * plan 22, reproduced only under the test renderer so far.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { App } from "../src/app.js";
import { FakeConnection, frames, settle } from "./fake.js";

describe("the fullscreen layout", () => {
  it("draws the screen the host declared", async () => {
    const connection = new FakeConnection(frames("ui-screen"));
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(40);
    const out = ui.lastFrame() ?? "";
    // The banner's box (60 columns: under the 64 its logo needs), then the
    // input, its hint, and the footer, in the design's order.
    const lines = out.split("\n");
    const at = (text: string): number => lines.findIndex((l) => l.includes(text));
    expect(at("orrery"), out).toBeGreaterThanOrEqual(0);
    expect(lines[at("orrery")]).toContain("v0.1.0");
    expect(at("~/projects/app")).toBeGreaterThan(at("orrery"));
    // The host's own words for an empty prompt are the design's.
    expect(at("Ask anything · / commands")).toBeGreaterThan(at("~/projects/app"));
    expect(at("enter send")).toBe(at("Ask anything") + 2);
    expect(at("? keys")).toBe(lines.length - 2);
    expect(lines).toHaveLength(24);
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
  });

});
