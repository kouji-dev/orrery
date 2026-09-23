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
    expect(out).toContain("◆ Orrery");
    expect(out).toContain("v0.1.0 · ~/projects/app");
    expect(out).toContain("Type a message, or / for commands");
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
  });

});
