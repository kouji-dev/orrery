// Audit #5: text from a model, a tool or a feed is drawn as marks, never handed to the
// terminal as orders, as ratatui does (`printable`); a tab is a space.
import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { printable, t } from "@getorrery/cells";

import { Row, paint } from "../src/paint.js";
import { TextSurface } from "../src/surfaces/Text.js";
import { clip, extStatusRow, safe } from "../src/theme.js";

const EVIL = "a\x1b[2J\tb\u009bc\x07\x1b]52;c;cm0=\x07";

describe("escape codes in drawn text", () => {
  it("printable turns every control character into a mark, a tab into a space", () => {
    expect(printable(EVIL)).toBe("a�[2J b�c��]52;c;cm0=�");
  });

  it("a row hands the terminal none of them", () => {
    const { lastFrame, unmount } = render(<Row line={[t(EVIL, "")]} w={60} kind="mono" now={0} />);
    const frame = lastFrame() ?? "";
    expect(frame).not.toContain("\x1b[2J");
    expect(frame).not.toContain("\x1b]52");
    expect(frame).not.toContain("\x07");
    expect(frame).toContain("b�c");
    unmount();
  });

  it("nor does the exit summary printed to the normal screen", () => {
    const out = paint([[t(EVIL, "")]], "mono");
    expect(out).not.toContain("\x1b[2J");
    expect(out).not.toContain("\x07");
    expect(out).toContain("b�c");
  });

  it("nor does the screen without a layout: clip, status segments and text surfaces", () => {
    expect(clip(EVIL, 60)).not.toContain("\x1b");
    expect(extStatusRow([{ ext: "x", text: EVIL }], 60)).not.toContain("\x1b");
    expect(safe(`${EVIL}\nnext`)).toBe(`${printable(EVIL)}\nnext`);
    const { lastFrame, unmount } = render(<TextSurface node={{ kind: { t: "text", value: EVIL } }} width={60} />);
    expect(lastFrame() ?? "").not.toContain("\x1b[2J");
    unmount();
  });
});
