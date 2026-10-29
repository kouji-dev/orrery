import { describe, expect, it } from "vitest";

import { plain } from "../src/cells";
import { slash, type CmdItem } from "../src/el/chrome";

const items: CmdItem[] = Array.from({ length: 10 }, (_, i) => ({ name: `/c${String(i).padStart(2, "0")}`, usage: "", desc: "" }));

function shown(selected: number): string {
  return slash({ query: "/", items, selected, state: "ready" }, 80, false)
    .flatMap((i) => (i.k === "line" ? [plain(i.line)] : []))
    .join("\n");
}

describe("the slash popup", () => {
  it("shows a window that follows the cursor, so every command is reachable", () => {
    const first = shown(0);
    expect(first).toContain("❯ /c00");
    expect(first).toContain("/c05");
    expect(first).not.toContain("/c06");
    const last = shown(9);
    expect(last).toContain("❯ /c09");
    expect(last).toContain("/c04");
    expect(last).not.toContain("/c03");
  });
});
