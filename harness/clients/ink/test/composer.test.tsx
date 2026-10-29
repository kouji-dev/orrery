/**
 * The composer (decision 0004): the input says what it wants - a label before
 * the value, a hint under it - and shows where typing goes with a caret, an
 * inverse cell, only while typing goes there.
 */

import { describe, expect, it } from "vitest";

// The caret is an inverse cell: styles are on for this file, so the escape
// that draws it is in the frame. Set before Ink (and its colour detection)
// loads.
process.env.FORCE_COLOR = "1";
const { render } = await import("ink-testing-library");
const { Composer } = await import("../src/composer.js");
const { settle } = await import("./fake.js");

const INVERSE = "\u001B[7m";
const plain = (s: string | undefined): string => (s ?? "").replace(/\u001B\[[0-9;]*m/g, "");

describe("the composer", () => {
  it("draws the label before the value, the hint under it, and a caret", async () => {
    const ui = render(
      <Composer
        active
        busy={false}
        masked
        label="Gemini API key"
        hint="paste the key · enter to save · esc back"
        placeholder="type the value"
        width={60}
        onSubmit={() => {}}
        onCancel={() => {}}
      />,
    );
    await settle(2);
    const lines = plain(ui.lastFrame()).split("\n");
    expect(lines[0]).toContain("Gemini API key › ");
    expect(lines[0]).toContain("type the value");
    expect(lines[1]).toContain("paste the key · enter to save · esc back");
    expect(ui.lastFrame()).toContain(INVERSE);

    ui.stdin.write("sk-abc");
    await settle(2);
    const typed = plain(ui.lastFrame());
    expect(typed).not.toContain("sk-abc");
    expect(typed.split("\n")[0]).toContain("Gemini API key › ••••••");
    ui.unmount();
    ui.cleanup();
  });

  it("shows no caret where typing does not go", async () => {
    const ui = render(
      <Composer active={false} busy={false} placeholder="answer above" onSubmit={() => {}} onCancel={() => {}} />,
    );
    await settle(2);
    expect(plain(ui.lastFrame())).toContain("› answer above");
    expect(ui.lastFrame()).not.toContain(INVERSE);
    ui.unmount();
    ui.cleanup();
  });
});
