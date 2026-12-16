import { describe, expect, it } from "vitest";
import { isJson, JSON_KEYS_CAP, jsonKeys } from "../views/syntax";

describe("JSON keys", () => {
  const cut = (text: string) => jsonKeys(text).map((k) => text.split("\n")[k.line].slice(k.start, k.end));

  it("finds each key with its quotes, never a value", () => {
    const text = '{\n  "name": "files",\n  "nested": { "a": 1, "b": ["x", "y: z"] },\n  "n" : null\n}';
    expect(cut(text)).toEqual(['"name"', '"nested"', '"a"', '"b"', '"n"']);
    expect(jsonKeys(text)[0]).toEqual({ line: 1, start: 2, end: 8 });
  });

  it("takes escapes and a colon inside a string as text", () => {
    expect(cut('{ "a\\"b": "c\\": d", "e:f": 1 }')).toEqual(['"a\\"b"', '"e:f"']);
  });

  it("skips comments, and counts the lines a block comment holds", () => {
    const text = '{\n  // "no": 1\n  /* "no":\n  2 */ "yes": 3\n}';
    expect(cut(text)).toEqual(['"yes"']);
    expect(jsonKeys(text)[0].line).toBe(3);
  });

  it("leaves a string not closed on its line, an empty text and a text over the cap", () => {
    expect(cut('{ "open: 1,\n  "ok": 2 }')).toEqual(['"ok"']);
    expect(jsonKeys("")).toEqual([]);
    expect(jsonKeys(`{"a":1}${" ".repeat(JSON_KEYS_CAP)}`)).toEqual([]);
  });

  it("knows a JSON file by its name", () => {
    expect(["a.json", "tsconfig.JSONC", "x.json5", "C:\\p\\.prettierrc", "app.code-workspace"].map(isJson)).toEqual([true, true, true, true, true]);
    expect(["a.ts", "json.md", "notjson"].map(isJson)).toEqual([false, false, false]);
  });
});
