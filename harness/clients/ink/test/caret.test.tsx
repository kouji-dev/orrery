/**
 * The prompt's caret, key for key with ratatui's `composer.rs` tests: where
 * typing goes, the keys that move it, and where it is drawn.
 */

import { describe, expect, it } from "vitest";

import { SurfaceStore } from "@getorrery/client/node";

import { edit, isDelete, placeCaret, type Typed } from "../src/caret.js";
import { keyOf } from "../src/fullscreen.js";
import { type Key, Screen } from "../src/screen.js";
import { frames } from "./fake.js";

/** A fullscreen screen over `ui-screen`, where typing goes into the input. */
function screen(): Screen {
  const store = new SurfaceStore();
  for (const f of frames("ui-screen")) store.apply(f);
  const s = new Screen(store, "graphite", () => 0);
  s.sync();
  return s;
}

const type = (s: Screen, text: string): void => {
  for (const ch of text) s.key({ code: "char", ch });
};
const press = (s: Screen, ...keys: Key[]): void => {
  for (const k of keys) s.key(k);
};
const before = (s: Screen): string => s.text.slice(0, s.caret);
const sent = (s: Screen): unknown => s.key({ code: "enter" });

const LEFT: Key = { code: "left" };

describe("the prompt's caret", () => {
  it("inserts at the caret after ←", () => {
    const s = screen();
    type(s, "hello wrold");
    press(s, LEFT, LEFT, LEFT);
    type(s, "X");
    expect(sent(s)).toEqual([{ t: "submit", text: "hello wrXold" }]);
  });

  it("ctrl+a goes home and types nothing", () => {
    const s = screen();
    type(s, "abc def");
    press(s, { code: "char", ch: "a", ctrl: true });
    type(s, "1");
    press(s, { code: "delete" });
    type(s, "2");
    expect(s.text).toBe("12bc def");
  });

  it("→, home, end and ctrl+e", () => {
    const s = screen();
    type(s, "abc");
    press(s, { code: "home" }, { code: "right" });
    type(s, "X");
    expect(s.text).toBe("aXbc");
    press(s, { code: "end" });
    type(s, "Y");
    press(s, { code: "char", ch: "a", ctrl: true }, { code: "char", ch: "e", ctrl: true });
    type(s, "Z");
    expect(s.text).toBe("aXbcYZ");
  });

  it("home and end stay on the caret's line", () => {
    const s = screen();
    type(s, "one");
    press(s, { code: "enter", shift: true });
    type(s, "two");
    press(s, { code: "home" });
    type(s, ">");
    expect(s.text).toBe("one\n>two");
  });

  it("backspace and delete remove around the caret", () => {
    const s = screen();
    type(s, "abcd");
    press(s, LEFT, LEFT, { code: "backspace" });
    expect(s.text).toBe("acd");
    press(s, { code: "delete" });
    expect(s.text).toBe("ad");
  });

  it("ctrl+←→ and alt+b/f move by word", () => {
    const s = screen();
    type(s, "one two  three");
    press(s, { code: "left", ctrl: true });
    expect(s.text.slice(s.caret)).toBe("three");
    press(s, { code: "left", ctrl: true });
    expect(s.text.slice(s.caret)).toBe("two  three");
    press(s, { code: "char", ch: "b", alt: true });
    expect(s.caret).toBe(0);
    press(s, { code: "char", ch: "f", alt: true });
    expect(before(s)).toBe("one");
    press(s, { code: "right", ctrl: true });
    expect(before(s)).toBe("one two");
    expect(s.text).toBe("one two  three");
  });

  it("ctrl+w and alt+backspace delete the word before", () => {
    const s = screen();
    type(s, "git commit  -m");
    press(s, { code: "char", ch: "w", ctrl: true });
    expect(s.text).toBe("git commit  ");
    press(s, { code: "backspace", alt: true });
    expect(s.text).toBe("git ");
  });

  it("ctrl+u clears the line", () => {
    const s = screen();
    type(s, "abc");
    press(s, LEFT, { code: "char", ch: "u", ctrl: true });
    expect([s.text, s.caret]).toEqual(["", 0]);
  });

  it("an unhandled chord never types its letter", () => {
    const s = screen();
    type(s, "ab");
    press(s, { code: "char", ch: "x", ctrl: true }, { code: "char", ch: "x", alt: true });
    expect(s.text).toBe("ab");
  });

  it("↑↓ move between lines before history", () => {
    const s = screen();
    type(s, "old");
    sent(s);
    type(s, "abcd");
    press(s, { code: "enter", shift: true });
    type(s, "xy");
    press(s, { code: "up" });
    expect(before(s)).toBe("ab");
    press(s, { code: "end" }, { code: "down" });
    expect(s.caret).toBe(s.text.length);
    press(s, { code: "up" }, { code: "up" });
    expect(s.text).toBe("old");
    press(s, { code: "down" });
    expect(s.text).toBe("abcd\nxy");
  });

  it("never splits a character", () => {
    const s = screen();
    type(s, "é日本 x");
    press(s, LEFT, LEFT, { code: "backspace" });
    expect(s.text).toBe("é日 x");
    press(s, LEFT);
    type(s, "ü");
    expect(s.text).toBe("éü日 x");
    press(s, { code: "delete" });
    expect(s.text).toBe("éü x");
    // A surrogate pair is one step.
    const t: Typed = { text: "a😀b", at: 3 };
    expect(edit(t, { code: "left" })!.at).toBe(1);
    expect(edit({ ...t, at: 1 }, { code: "delete" })!.text).toBe("ab");
  });

  it("is drawn on the cell where typing goes, on the second line too", () => {
    const s = screen();
    type(s, "ab");
    press(s, { code: "enter", shift: true });
    type(s, "cd");
    press(s, LEFT);
    const cur = (rows: ReturnType<Screen["draw"]>): string[] =>
      rows.flatMap((l) => l.filter((g) => g.k === "t" && g.cls.split(" ").includes("cur")).map((g) => (g.k === "t" ? g.text : "")));
    expect(cur(s.draw(60, 24))).toEqual(["d"]);
    press(s, { code: "up" });
    expect(cur(s.draw(60, 24))).toEqual(["b"]);
  });

  it("leaves the rows alone with the caret at the end", () => {
    const rows = [[{ k: "t" as const, text: "ab", cls: "i" }, { k: "t" as const, text: " ", cls: "cur" }]];
    expect(placeCaret(rows, "ab", 2)).toBe(rows);
  });
});

describe("reading Delete", () => {
  it("tells Delete from Backspace by the bytes", () => {
    expect(isDelete("\u001B[3~")).toBe(true);
    expect(isDelete("\u007F")).toBe(false);
    const ink = { delete: true } as import("ink").Key;
    expect(keyOf("", ink, "\u001B[3~").code).toBe("delete");
    expect(keyOf("", ink, "\u007F").code).toBe("backspace");
  });
});
