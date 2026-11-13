/**
 * Item 82b: the prompt history kept in a file per workspace, as ratatui's
 * `history_is_kept_per_folder_in_a_file_capped_at_500` and
 * `history_is_keyed_by_the_workspace_not_the_process_folder`.
 */

import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

import { SurfaceStore } from "@getorrery/client/node";

import { HISTORY_CAP, Screen, historyFileFor, historyKey, keepHistoryIn } from "../src/screen.js";
import { frames } from "./fake.js";

/** What the `ui-screen` banner names as the workspace. */
const WORKSPACE = "~/projects/app";

/** A screen over `ui-screen`; `banner` false leaves the workspace unknown. */
function screen(banner = true): Screen {
  const store = new SurfaceStore();
  const s = new Screen(store, "graphite", () => 0);
  if (banner) for (const f of frames("ui-screen")) store.apply(f);
  s.sync();
  return s;
}

const send = (s: Screen, text: string): void => {
  for (const ch of text) s.key(ch === "\n" ? { code: "enter", shift: true } : { code: "char", ch });
  s.key({ code: "enter" });
};

const dirs: string[] = [];
const tempDir = (): string => {
  const d = mkdtempSync(join(tmpdir(), "orrery-history-"));
  dirs.push(d);
  return d;
};
afterEach(() => {
  keepHistoryIn(null);
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

describe("prompt history", () => {
  it("survives a restart, newlines included; a line led by a space is not kept", () => {
    const dir = tempDir();
    const file = historyFileFor(dir, WORKSPACE);
    keepHistoryIn(dir);
    const s = screen();
    send(s, "two\nlines");
    send(s, " secret-ish");
    expect(readFileSync(file, "utf8")).toBe('"two\\nlines"\n');

    const again = screen();
    again.key({ code: "up" });
    expect(again.text).toBe("two\nlines");
  });

  it("is cut to the cap, skips a torn line, and an unwritable file changes nothing", () => {
    const dir = tempDir();
    const file = historyFileFor(dir, WORKSPACE);
    const many = Array.from({ length: HISTORY_CAP + 20 }, (_, i) => JSON.stringify(`p${i}`) + "\n").join("");
    writeFileSync(file, many + "not json\n");
    keepHistoryIn(dir);
    const s = screen();
    expect(readFileSync(file, "utf8").trim().split("\n")).toHaveLength(HISTORY_CAP);
    for (let i = 0; i < HISTORY_CAP; i++) s.key({ code: "up" });
    expect(s.text).toBe("p20");

    keepHistoryIn(file); // a file where the folder should be
    const blocked = screen();
    send(blocked, "still works");
    blocked.key({ code: "up" });
    expect(blocked.text).toBe("still works");
  });

  it("is keyed by the workspace, never the process folder", () => {
    expect(historyFileFor("h", "C:\\work\\one")).not.toBe(historyFileFor("h", "C:\\work\\two"));
    const a = historyFileFor("h", "/home/ada/proj");
    expect(a).toBe(historyFileFor("h", "/home/ada/proj"));
    expect(a).toBe(join("h", "-home-ada-proj.jsonl"));
    expect(a).not.toContain(historyKey(process.cwd()));

    // Nothing is named or written until the banner names the workspace.
    const dir = join(tempDir(), "history");
    keepHistoryIn(dir);
    const s = screen(false);
    s.key({ code: "up" });
    expect(existsSync(dir)).toBe(false);
    for (const f of frames("ui-screen")) s.store.apply(f);
    s.sync();
    send(s, "late");
    expect(readFileSync(historyFileFor(dir, WORKSPACE), "utf8")).toBe('"late"\n');
  });

  it("names a workspace as ratatui does", () => {
    expect(historyKey("C:\\Users\\Ada\\My Proj")).toBe("c--users-ada-my-proj");
  });
});
