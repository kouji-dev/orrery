import { describe, expect, it } from "vitest";

import { pageTheme } from "../src/lib/code/monaco-diff.component";

describe("pageTheme", () => {
  it("reads light or dark off the code ground, whatever the theme is named", () => {
    const el = document.createElement("div");
    document.body.append(el);
    el.style.setProperty("--well", "#f6f5f1");
    expect(pageTheme(el)).toBe("light");
    el.style.setProperty("--well", "#121315");
    expect(pageTheme(el)).toBe("dark");
    el.remove();
  });
});
