// What a page's answer must be to be taken, and how a place is kept and read back (views/pick.ts, decision 0225).
import { describe, expect, it } from "vitest";
import { answer, boxAt, placeOf, readPlace, type Ask, type Box, type Part } from "../views/pick";

const SIZE = { w: 800, h: 600 };
const q: Ask = { n: "part-1", o: "http://localhost:3000", w: 800, op: "part", x: 10, y: 10 };
const part = { tag: "button", text: "Pay 12.00", find: "#pay", near: "Total 12.00", box: { x: 10, y: 20, w: 80, h: 30 }, spot: [40, 63], holds: false };
const said = (more: Record<string, unknown> = {}, of: Record<string, unknown> = {}) => ({ n: "part-1", href: "http://localhost:3000/cart", w: 800, part: { ...part, ...of }, ...more });

describe("an answer", () => {
  it("is taken when it fits its question, in the pane's points", () => {
    expect(answer(JSON.stringify(said()), q, SIZE)).toEqual({ href: "http://localhost:3000/cart", part });
    // A page at 50 %: its points are half as wide.
    expect(answer(JSON.stringify(said({ w: 1600 })), q, SIZE)?.part?.box).toEqual({ x: 5, y: 10, w: 40, h: 15 });
  });
  it("an answer that is not well formed is dropped", () => {
    const text = JSON.stringify(said());
    const bad: unknown[] = [
      said(),
      undefined,
      "part-1",
      text + " ".repeat(40_000),
      JSON.stringify(said({ n: "part-2" })),
      JSON.stringify(said({ href: "http://localhost:4000/cart" })),
      JSON.stringify(said({ w: 0 })),
      text.replace('"x":10', '"x":NaN'),
      text.replace('"x":10', '"x":null'),
      text.replace('"x":10', '"x":1e999'),
      JSON.stringify(said({}, { box: { x: 900, y: 20, w: 80, h: 30 } })),
      JSON.stringify(said({}, { tag: "<b" })),
      JSON.stringify(said({}, { text: 4 })),
      JSON.stringify(said({}, { spot: [1] })),
      JSON.stringify(said({}, { holds: "yes" })),
    ];
    for (const b of bad) expect(answer(b, q, SIZE), String(b).slice(0, 120)).toBeNull();
    const marks: Ask = { n: "marks-1", o: q.o, w: 800, op: "marks", marks: [{ tag: "a", text: "", find: "a", near: "" }] };
    const stand = { as: "same", box: part.box };
    const all = (l: unknown[]) => answer(JSON.stringify({ n: "marks-1", href: "http://localhost:3000/", w: 800, marks: l }), marks, SIZE);
    expect(all([stand])?.marks).toEqual([stand]);
    expect(all([stand, stand])).toBeNull();
    expect(all([])).toBeNull();
    expect(all([{ ...stand, as: "here" }])).toBeNull();
  });
  it("a text becomes one plain line", () => {
    expect(answer(JSON.stringify(said({}, { text: "Pay\n12\u202e.00\u0007 " })), q, SIZE)?.part?.text).toBe("Pay 12 .00");
  });
});

describe("a place", () => {
  const whole = (over: Partial<Part>): Part => ({ ...part, spot: [40, 63], ...over });
  it("reads back as it was written", () => {
    const long = whole({ text: "é".repeat(200), near: "n".repeat(80), find: "f".repeat(300), holds: true });
    const url = `http://localhost:3000/${"a".repeat(970)}`;
    const place = placeOf(url, long);
    expect(place.at.length).toBeLessThanOrEqual(200);
    expect(place.label.length).toBeLessThanOrEqual(200);
    expect(place.quote.length).toBeLessThanOrEqual(2000);
    expect(readPlace(place)).toEqual({ url, mark: { tag: "button", text: long.text, find: long.find, near: long.near } });
    expect(placeOf("http://localhost:3000/cart?id=7", whole({ holds: true }))).toMatchObject({
      label: 'button "Pay 12.00" · localhost:3000/cart',
      quote: "Address: http://localhost:3000/cart?id=\nElement: button\nText: Pay 12.00\nNear: Total 12.00\nFind: #pay\nSpot: 40% 63%",
    });
    expect(readPlace(placeOf("http://localhost:3000/cart", null))).toEqual({ url: "http://localhost:3000/cart", mark: null });
  });
  it("two parts never share an at", () => {
    const at = (p: Partial<Part>) => placeOf("http://localhost:3000/", whole(p)).at;
    const path = "div > ".repeat(45);
    const all = [at({}), at({ text: "Pay 13.00" }), at({ near: "x" }), at({ find: `${path}a` }), at({ find: `${path}b` }), at({ holds: true }), at({ holds: true, spot: [1, 1] })];
    expect(new Set(all).size).toBe(all.length);
  });
  it("an agent's at is an address and a path", () => {
    expect(readPlace({ at: "localhost:3000/cart  #pay > b" })).toEqual({ url: "http://localhost:3000/cart", mark: { tag: "", text: "", find: "#pay > b", near: "" } });
    expect(readPlace({ at: "http://localhost:3000/cart" })).toEqual({ url: "http://localhost:3000/cart", mark: null });
  });
  it("a broken one, or one of another site, does not read", () => {
    for (const place of [{}, { at: 4 }, { at: "" }, { at: "T-12" }, { at: "https://example.com/ #pay" }, { at: "x", quote: "Element: button\nFind: #pay" }, { at: "x", quote: "Address: https://example.com/\nElement: a" }, { at: "x", quote: "Address: http://localhost:3000/\nElement: <b" }, { at: "x", quote: "Address: http://localhost:3000\nElement: a" }]) expect(readPlace(place), JSON.stringify(place)).toBeNull();
  });
});

it("the box stands beside the part", () => {
  const pane = { w: 1000, h: 800 };
  // As the app draws it: 8 points under the point it is given, 400 by 340.
  const covers = (b: Box) => {
    const p = boxAt(b, { x: 5, y: 5 }, pane);
    return p.x < b.x + b.w && p.x + 400 > b.x && p.y + 8 < b.y + b.h && p.y + 348 > b.y;
  };
  expect(boxAt({ x: 100, y: 100, w: 80, h: 30 }, { x: 110, y: 110 }, pane)).toEqual({ x: 100, y: 130 });
  const low = boxAt({ x: 100, y: 600, w: 80, h: 30 }, { x: 110, y: 610 }, pane);
  expect(low.x).toBe(188);
  for (const b of [{ x: 100, y: 100, w: 80, h: 30 }, { x: 100, y: 600, w: 80, h: 30 }, { x: 900, y: 600, w: 80, h: 30 }, { x: 0, y: 700, w: 1000, h: 100 }]) expect(covers(b), JSON.stringify(b)).toBe(false);
  expect(boxAt({ x: 0, y: 0, w: 1000, h: 800 }, { x: 300, y: 200 }, pane)).toEqual({ x: 300, y: 200 });
});
