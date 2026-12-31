import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, type Answer, type Double } from "@getorrery/app/testing";
import { cannotShow, lineAt, loadCommitted, type Big, type Doc } from "../views/files";
import { canTurn, loadLarge, loadPart, movedOn, PART, partText, WHOLE } from "../views/parts";

const P = "/p/big.json";

let app: Double | undefined;
afterEach(() => app?.uninstall());

const part = (text: string, from: number, size: number, more = {}) => ({ text, from, to: from + text.length, size, modified: 7, ...more });
const serve = (answers: Record<string, Answer>, state = {}) => (app = createDouble({ answers, state }).install());
/** The node's `read_part` (`orrery-transport/src/view.rs`) over `bytes`, for any place asked: it ends a part as that does. */
function node(bytes: Uint8Array) {
  const decode = (b: Uint8Array) => new TextDecoder("utf-8", { ignoreBOM: true }).decode(b);
  const inside = (b: number | undefined) => b !== undefined && (b & 0xc0) === 0x80;
  const utf8Only = (b: Uint8Array, stream = false) => {
    try {
      return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(b, { stream });
    } catch {
      return undefined;
    }
  };
  const one = (from: number, to: number) => from >= 0 && [...(utf8Only(bytes.subarray(from, to)) ?? "")].length === 1;
  const answer = (from: number) => {
    let to = Math.min(from + PART, bytes.length);
    // `fits`: a control character takes six bytes of the answer.
    let room = 3 * PART;
    for (let i = from; i < to; i++) {
      const b = bytes[i];
      room -= b === 10 || b === 13 || b === 9 || b === 34 || b === 92 ? 2 : b < 0x20 ? 6 : b >= 0x80 ? 3 : 1;
      if (room < 0) to = i;
    }
    if (to < bytes.length) {
      const line = bytes.subarray(from, to).lastIndexOf(10);
      // No line end: without a character cut at its end (`stream`: an answer of nothing is one begun).
      const start = [1, 2, 3].map((n) => to - n).find((i) => !inside(bytes[i])) ?? to;
      to = line >= 0 ? from + line + 1 : utf8Only(bytes.subarray(start, to), true) === "" ? start : to;
    }
    const lead = [1, 2, 3].map((n) => from - n).find((i) => !inside(bytes[i])) ?? from;
    const begun = lead < from ? ([1, 2, 3].find((n) => one(lead, from + n)) ?? 0) : 0;
    const shown = bytes.subarray(from + begun, to);
    return { text: decode(shown), from: from + begun, to, size: bytes.length, modified: 7, ...(utf8Only(shown) === undefined && { lossy: true }) };
  };
  serve({});
  const place = (key: PropertyKey) => (String(key).startsWith(`part ${P} `) ? Number(String(key).split(" ")[2]) : undefined);
  Object.setPrototypeOf(app!.answers, new Proxy({}, { has: (_, k) => place(k) !== undefined, get: (_, k) => (place(k) === undefined ? undefined : answer(place(k)!)) }));
  return decode;
}

const load = (from = 0, told: (read: number, size: number) => void = () => {}, live = () => true) => loadLarge(P, from, live, told);
const text = (d: Doc | undefined) => (d?.ok ? d.text : undefined);

describe("a file over what one call reads", () => {
  it("is its parts joined, its lines counted, and says how much is read", async () => {
    serve({ [`part ${P} 0`]: part("a\r\nb\r\n", 0, 9), [`part ${P} 6`]: part("c\nx", 6, 9) });
    const said: number[][] = [];
    const d = await load(0, (...a) => said.push(a));
    expect(d).toEqual({ ok: true, text: "a\r\nb\r\nc\nx", big: { size: 9, modified: 7, lines: 4, long: false } });
    expect(said).toEqual([[6, 9]]);
  });

  it("is an ordinary text when one part is all of it, and not UTF-8 when any part is not", async () => {
    serve({ [`part ${P} 0`]: part("ab", 0, 2) });
    expect(await load()).toEqual({ ok: true, text: "ab" });
    serve({ [`part ${P} 0`]: part("a\n", 0, 4), [`part ${P} 2`]: part("b\n", 2, 4, { lossy: true }) });
    expect(await load()).toMatchObject({ ok: true, text: "a\nb\n", lossy: true });
  });

  it("is not read on once it is left, nor when it is binary", async () => {
    serve({ [`part ${P} 0`]: part("a\n", 0, 4) });
    expect(await load(0, () => {}, () => false)).toBeUndefined();
    app!.answers[`part ${P} 0`] = part("\0\0", 0, 4);
    expect(cannotShow((await load())!)).toBe("Binary file: no preview");
    expect(app!.calls.filter((c) => c.fn === "readTextPart")).toHaveLength(2);
  });

  it("starts again once when it changes between two parts, then is shown as it was read", async () => {
    serve({ [`part ${P} 0`]: part("old\n", 0, 8), [`part ${P} 4`]: part("new\n", 4, 8, { modified: 8 }) });
    // Written once: the second read finds one file.
    const d = await load(0, () => (app!.answers[`part ${P} 0`] = part("own\n", 0, 8, { modified: 8 })));
    expect(d).toMatchObject({ text: "own\nnew\n", big: { modified: 8 } });
    // Written all the time: the time it was first read at stays, so the disk's differs.
    app!.answers[`part ${P} 0`] = part("old\n", 0, 8);
    const e = await load();
    expect(e).toMatchObject({ text: "old\nnew\n", big: { modified: 7 } });
    app!.answers[`part ${P} ${2 ** 52}`] = part("", 8, 8, { modified: 8 });
    expect(await movedOn(P, (e as { big: Big }).big)).toBe(true);
  });

  it("stops where a file cut meanwhile ends", async () => {
    serve({ [`part ${P} 0`]: part("a\n", 0, 8), [`part ${P} 2`]: { text: "", from: 2, to: 2, size: 2, modified: 8 } });
    expect(text(await load())).toBe("a\n");
  });

  it("asks the disk for its size and time alone; a failed read says nothing, a file gone does", async () => {
    const b: Big = { size: 9, modified: 7, lines: 1, long: false };
    serve({ [`part ${P} ${2 ** 52}`]: part("", 9, 9) });
    expect(await movedOn(P, b)).toBe(false);
    app!.answers[`part ${P} ${2 ** 52}`] = fail("not connected", "offline");
    expect(await movedOn(P, b)).toBe(false);
    app!.answers[`part ${P} ${2 ** 52}`] = fail("could not read it", "missing");
    expect(await movedOn(P, b)).toBe(true);
  });

  it("on an older machine or service, names it and says what to update", async () => {
    const old = { [`part ${P} 0`]: fail("the Orrery on this machine reads no file over 4 MiB", "unsupported") };
    serve(old);
    const here = await load();
    expect(cannotShow(here!)).toBe("Too large to show");
    expect(here).toMatchObject({ why: expect.stringContaining("Orrery's service"), fix: expect.stringContaining("Restart service") });
    app!.uninstall();
    serve(old, { focused: { machine: "build-box" } });
    expect(await load()).toMatchObject({ why: expect.stringContaining("the Orrery on build-box"), fix: expect.stringContaining("Update Orrery there") });
  });

  it("has nothing to compare with when git's answer is cut", async () => {
    serve({ "exec git --no-optional-locks show HEAD:./big.json": { ...execOk("half"), truncated: true } });
    expect(await loadCommitted(P)).toBeUndefined();
  });
});

describe("a file over 20 MB", () => {
  const size = 53.25 * PART;
  const at = (from: number, to: number): Big => ({ size, modified: 7, lines: 2, long: false, part: { from, to } });

  it("is the part it was left on, or the first when that is gone or the file is small now", async () => {
    serve({ [`part ${P} 0`]: part("a\n", 0, size), [`part ${P} 90`]: part("b\n", 90, size) });
    expect(await load()).toMatchObject({ text: "a\n", big: { part: { from: 0, to: 2 } } });
    expect(await load(90)).toMatchObject({ text: "b\n", big: { part: { from: 90, to: 92 } } });
    app!.answers[`part ${P} 90`] = { text: "", from: 80, to: 80, size: 80, modified: 9 };
    app!.answers[`part ${P} 0`] = part("whole", 0, 5);
    expect(await load(90)).toEqual({ ok: true, text: "whole" });
  });

  it("turns to the next and the first part, and back to the one that ends where this one starts", async () => {
    // Three bytes for one character, in the line it cuts: the place is in bytes.
    serve({
      [`part ${P} 0`]: part("one\n", 0, size),
      [`part ${P} 100`]: part("next\n", 100, size),
      [`part ${P} 50`]: { text: "\u20AC\nwhole line\n", from: 50, to: PART + 50, size, modified: 7 },
    });
    const b = at(PART + 50, 100);
    expect(text(await loadPart(P, b, "next"))).toBe("next\n");
    expect(text(await loadPart(P, b, "first"))).toBe("one\n");
    expect(await loadPart(P, b, "previous")).toMatchObject({ text: "whole line\n", big: { lines: 2, part: { from: 54, to: PART + 50 } } });
    // Near the start there is no line to cut.
    expect(text(await loadPart(P, at(4, 100), "previous"))).toBe("one\n");
  });

  const line = "2026-12-31 INFO request 200 caf\u00E9 ";
  const log = Array.from({ length: 260_000 }, (_, i) => `${line}${i}\n`).join("");
  const utf = (s: string) => new TextEncoder().encode(s);
  it.each([
    ["a log", utf(log)],
    ["a log that is not UTF-8", Uint8Array.from(log, (c) => c.charCodeAt(0))],
    ["a last line longer than a part", utf(`${log.slice(0, 5e6)}\n${"x".repeat(1.5 * PART)}`)],
    ["the same, not UTF-8", Uint8Array.from(`${log.slice(0, 5e6)}\n${"\u00E9x".repeat(0.75 * PART)}`, (c) => c.charCodeAt(0))],
    ["one line of three-byte characters", utf("\u20AC".repeat(PART))],
    ["one of four-byte ones, after a line", utf(`a\n${"\u{1F600}".repeat(0.7 * PART)}`)],
    ["control characters", utf(`${"\u0001".repeat(3000)}\n`.repeat(3000))],
  ])("walked back from its last part shows every byte: %s", async (_, bytes) => {
    const decode = node(bytes);
    let from = bytes.length;
    let turn: "last" | "previous" = "last";
    for (let turns = 0; from > 0; turns++) {
      expect(turns).toBeLessThan(20);
      const d = await loadPart(P, { size: bytes.length, modified: 7, lines: 1, long: false, part: { from, to: bytes.length } }, turn);
      if (!d.ok) throw new Error(d.why);
      const now = d.big!.part!;
      // It reaches the one before, and holds all it says it does.
      expect(now.to).toBeGreaterThanOrEqual(from);
      expect(now.from).toBeLessThan(from);
      expect(d.text.startsWith(decode(bytes.subarray(now.from, now.to)))).toBe(true);
      ({ from } = now);
      turn = "previous";
    }
  });

  it("turns to the last part, and says a file cut meanwhile is shorter", async () => {
    serve({ [`part ${P} ${size - PART}`]: { text: "cut\nlast\n", from: size - PART, to: size, size, modified: 7 } });
    expect(await loadPart(P, at(0, 100), "last")).toMatchObject({ text: "last\n", big: { part: { from: size - PART + 4, to: size } } });
    app!.answers[`part ${P} ${size - PART}`] = { text: "", from: 9, to: 9, size: 9, modified: 8 };
    expect(await loadPart(P, at(0, 100), "last")).toMatchObject({ ok: false, why: expect.stringContaining("shorter"), fix: expect.stringContaining("ctrl+r") });
  });

  it("names the part, and where there is none to turn to", () => {
    expect(partText(at(0, PART - 9))).toBe("Part 1 of 54 · 0 to 4 MB of 213 MB");
    expect(partText(at(2 * PART - 40, 3 * PART - 70))).toBe("Part 3 of 54 · 8 to 12 MB of 213 MB");
    expect(partText(at(size - PART + 9, size))).toBe("Part 54 of 54 · 209 to 213 MB of 213 MB");
    expect([canTurn(at(0, 9), "previous"), canTurn(at(0, 9), "next")]).toEqual([false, true]);
    expect([canTurn(at(9, size), "first"), canTurn(at(9, size), "last")]).toEqual([true, false]);
    expect(WHOLE).toBe(5 * PART);
  });

  it("counts a line number in the part", () => {
    expect(lineAt("9", 2, "part")).toEqual({ why: "the part has 2 lines" });
  });
});
