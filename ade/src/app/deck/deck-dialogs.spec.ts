/** Agent mode's dialogs (T00): what Open a file lists, what Commit drafts and counts. */

import { describe, expect, it } from "vitest";

import { draftMessage, fileCount } from "../workspace/git/git-dialogs";
import { browseRows } from "./open-file-dialog.component";

describe("Open a file", () => {
  it("lists every file, changed ones with their letter, the rest none; the filter narrows", () => {
    const paths = ["README.md", "src/a.ts", "src/b.ts"];
    const changed = new Map([["src/a.ts", "M"]]);
    expect(browseRows(paths, changed, "").rows).toEqual([
      { path: "README.md", status: "" },
      { path: "src/a.ts", status: "M" },
      { path: "src/b.ts", status: "" },
    ]);
    expect(browseRows(paths, changed, " SRC/B ").rows.map((r) => r.path)).toEqual(["src/b.ts"]);
    expect(browseRows(paths, changed, "nothing")).toEqual({ rows: [], more: 0 });
  });

  it("draws at most 400 rows and says how many more", () => {
    const paths = Array.from({ length: 450 }, (_, i) => `f${i}.ts`);
    const r = browseRows(paths, new Map(), "");
    expect(r.rows).toHaveLength(400);
    expect(r.more).toBe(50);
  });
});

describe("Commit", () => {
  it("drafts the message from the agent's task, as T00 does", () => {
    expect(draftMessage({ name: "stripe-retry", task: "Add exponential-backoff retry to Stripe webhook handler" })).toBe(
      "stripe-retry: add exponential-backoff retry to Stripe webhook handler",
    );
    expect(draftMessage({ name: "x", task: "  " })).toBe("x: wip");
  });

  it("counts the checked files", () => {
    expect(fileCount(2, 3)).toBe("2 of 3 files");
    expect(fileCount(1, 1)).toBe("1 of 1 file");
  });
});
