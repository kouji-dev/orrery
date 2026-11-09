import { describe, expect, it } from "vitest";

import { plain } from "../src/cells";
import { panesList } from "../src/open";

describe("panesList", () => {
  it("marks each pane and the cursor, as orrery-cells panes_list does", () => {
    const rows = [
      { side: "left" as const, shown: true, names: "Tickets · Scratchpad" },
      { side: "right" as const, shown: false, names: "PR board · Standup" },
    ];
    const text = panesList(rows, 1, 48, false).map((l) => plain(l));
    expect(text).toHaveLength(4);
    expect(text[0]).toContain("panes");
    expect(text[0]).toContain("ctrl+p");
    expect(text[1]).toContain("◉ pane.left   Tickets · Scratchpad");
    expect(text[2]).toContain("○ pane.right  PR board · Standup");
  });
});
