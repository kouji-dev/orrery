import { describe, expect, it } from "vitest";
import { cells, columns, MAX_COLUMNS, NUMBER, recordAt, records, scan, separator, SLICE, type Records } from "../views/csv";

function read(text: string, sep = ","): Records {
  const r = records(text, sep);
  while (!r.done) scan(r);
  return r;
}
const all = (text: string, sep = ",") => {
  const r = read(text, sep);
  return Array.from({ length: r.count }, (_, i) => cells(r, i));
};
const lines = (r: Records) => [...r.line.subarray(0, r.count)];

/** How many signs of `text` a backtracking engine looks at to match `re`, for the few forms `NUMBER` is written in. */
function looks(re: RegExp, text: string): number {
  type Part = { what: RegExp | Part[]; min: number; max: number };
  const parse = (s: string): Part[] =>
    [...s.matchAll(/(\(([^)]*)\)|\[[^\]]*\]|\\.|.)([*+?]?)/g)].map(([, what, group, many]) => ({
      what: group === undefined ? new RegExp(`^${what}$`) : parse(group),
      min: many === "*" || many === "?" ? 0 : 1,
      max: many === "*" || many === "+" ? Infinity : 1,
    }));
  let n = 0;
  const go = ([part, ...rest]: Part[], at: number, then: (at: number) => boolean): boolean => {
    if (!part) return then(at);
    const { what, min, max } = part;
    const from = (at: number, had: number): boolean =>
      (had < max && (what instanceof RegExp ? (n++, what.test(text[at] ?? "") && from(at + 1, had + 1)) : go(what, at, (to) => from(to, had + 1)))) || (had >= min && go(rest, at, then));
    return from(at, 0);
  };
  // `^` and `$` are the two ends here.
  expect(go(parse(re.source.slice(1, -1)), 0, (at) => at === text.length)).toBe(re.test(text));
  return n;
}

describe("records and cells", () => {
  it("cuts plain records, CRLF or LF, with or without a last line end, a BOM left out", () => {
    const table = [["sku", "price"], ["007", "1.50"]];
    expect(all("sku,price\n007,1.50\n")).toEqual(table);
    expect(all("sku,price\r\n007,1.50")).toEqual(table);
    expect(all("\uFEFFsku,price\r\n007,1.50\r\n")).toEqual(table);
  });

  it("keeps separators, line ends and doubled quotes inside quotes", () => {
    expect(all('name,note\n"Bolt, M8","says ""tight"""\n"two\r\nlines",x\n"",y\n')).toEqual([
      ["name", "note"],
      ["Bolt, M8", 'says "tight"'],
      ["two\r\nlines", "x"],
      ["", "y"],
    ]);
  });

  it("opens a quote only at a cell's start", () => {
    // `1,5" pipe` must not pair with the next quote, two records below, and join the rows between.
    const text = 'size,name\n5" pipe,a\n6,b\n7" pipe,c\n';
    expect(all(text)).toEqual([["size", "name"], ['5" pipe', "a"], ["6", "b"], ['7" pipe', "c"]]);
    expect(read(text).unclosed).toBeUndefined();
    expect(all('a,b\n"x"y,z\n')).toEqual([["a", "b"], ["xy", "z"]]);
  });

  it("reads a quote that never closes as a plain sign, from its record on", () => {
    const r = read('a,b\n"one\ntwo",1\nx,"open\ny,"2"\nz,3');
    expect(r.unclosed).toBeUndefined();
    const bad = read('a,b\n"one\ntwo",1\nx,"open, never\ny,2\nz,3');
    expect(bad.unclosed).toEqual({ line: 4, record: 2 });
    expect(Array.from({ length: bad.count }, (_, i) => cells(bad, i))).toEqual([["a", "b"], ["one\ntwo", "1"], ["x", '"open', " never"], ["y", "2"], ["z", "3"]]);
    expect(lines(bad)).toEqual([1, 2, 4, 5, 6]);
  });

  it("says the line each record starts on, and which record holds a line", () => {
    const r = read('a,b\n"one\ntwo\nthree",1\n\nlast,2\n');
    expect(lines(r)).toEqual([1, 2, 5, 6]);
    expect([1, 2, 3, 4, 5, 6, 99].map((l) => recordAt(r, l))).toEqual([0, 1, 1, 1, 2, 3, 3]);
  });

  it("gives a formula and a leading zero as they are written", () => {
    expect(all("a\n=1+1\n+33612\n@SUM(A1)\n")).toEqual([["a"], ["=1+1"], ["+33612"], ["@SUM(A1)"]]);
  });

  it("holds nothing for an empty file, one record for titles alone", () => {
    expect(read("").count).toBe(0);
    expect(read("\uFEFF").count).toBe(0);
    expect(all("sku,price\n")).toEqual([["sku", "price"]]);
  });

  it("keeps the rest of a longer record in its last cell, separators in", () => {
    const r = read('a,b\n1,"2,2",3,4\n5,"6,6"\n');
    expect(cells(r, 1, 2)).toEqual(["1", '"2,2",3,4']);
    expect(cells(r, 2, 2)).toEqual(["5", "6,6"]);
    const wide = read(Array(MAX_COLUMNS + 5).fill("x").join(","));
    expect(cells(wide, 0)).toHaveLength(MAX_COLUMNS);
    expect(cells(wide, 0).at(-1)).toBe("x,x,x,x,x,x");
  });
});

describe("separator", () => {
  it("is the one that cuts most records alike, the comma for a tie or none", () => {
    expect(separator("a;b;c\n1,5;2;3\n1,7;2;3\n")).toBe(";");
    expect(separator("a\tb\n1, one\t2\n")).toBe("\t");
    expect(separator("a|b\n1|2\n")).toBe("|");
    expect(separator("a,b;c\n1,2;3\n")).toBe(",");
    expect(separator("one\ntwo\n")).toBe(",");
    expect(separator('"a,x";b\n"c,y,z";d\n')).toBe(";");
  });
});

describe("columns", () => {
  it("takes the widest record, names an empty title, and knows a column of numbers", () => {
    const got = columns(read("sku,,price\n007,a,-1.50\n12,b,\n9,c,1 200,extra\n"));
    expect(got.map((c) => c.title)).toEqual(["sku", "Column 2", "price", "Column 4"]);
    expect(got.map((c) => c.number)).toEqual([true, false, false, false]);
    expect(columns(read("a,b\n1.5,\n-2 %,\n")).map((c) => c.number)).toEqual([true, false]);
    expect(columns(read("a\n 12 % \n\"+1,234.50\"\n")).map((c) => c.number)).toEqual([true]);
  });

  it("knows a number in steps that grow with the cell, not with its square", () => {
    for (const cell of [(n: number) => `1${" ".repeat(n)}x`, (n: number) => `${"1".repeat(n)}x`, (n: number) => `1${",1".repeat(n)}x`]) expect(looks(NUMBER, cell(200)) / looks(NUMBER, cell(100))).toBeLessThan(2.5);
    // The counter sees the square it is there for.
    const square = /^\s*[-+]?\d+([.,]\d+)*\s*%?\s*$/;
    expect(looks(square, `1${" ".repeat(200)}x`) / looks(square, `1${" ".repeat(100)}x`)).toBeGreaterThan(3.5);
  });
});

describe("a big file", () => {
  it("is read in slices, in two numbers a record", () => {
    const text = "id,name\n" + Array.from({ length: 50_000 }, (_, i) => `${i},"row ""${i}"""\n`).join("");
    const r = records(text, ",");
    let slices = 0;
    while (!r.done) {
      const before = r.count;
      scan(r);
      expect(r.count - before).toBeLessThanOrEqual(SLICE);
      slices++;
    }
    expect(slices).toBeGreaterThan(2);
    expect(r.count).toBe(50_001);
    expect(cells(r, 50_000)).toEqual(["49999", 'row "49999"']);
    expect(r.at.byteLength + r.line.byteLength).toBeLessThan(2 * 1024 * 1024);
  });

  it("ends a slice inside a cell, and after so many letters", () => {
    const quotes = records(`a\n"${'""'.repeat(3 * SLICE)}\n\n"\nb\n`, ",");
    let slices = 0;
    for (; !quotes.done; slices++) scan(quotes);
    expect(slices).toBe(4);
    expect(lines(quotes)).toEqual([1, 2, 5]);
    expect(cells(quotes, 1)).toEqual([`${'"'.repeat(3 * SLICE)}\n\n`]);

    const long = records(`${"x".repeat(999)}\n`.repeat(50), ",");
    scan(long, SLICE, 10_000);
    expect(long.count).toBe(10);
  });

  it("finds the same records whatever the slices", () => {
    for (const text of ['a,b\r\n"one\r\n""two""\r\n",1\r\nx" y,"z"z\r\n\r\nlast', 'a,b\n"1\n2",x\n3,"open\n4,""5"" 6\n7']) {
      const whole = read(text);
      const bits = records(text, ",");
      while (!bits.done) scan(bits, 1, 1);
      expect([lines(bits), [...bits.at.subarray(0, bits.count)], bits.unclosed]).toEqual([lines(whole), [...whole.at.subarray(0, whole.count)], whole.unclosed]);
    }
  });

  it("searches a text with no quote for one once", () => {
    const r = records("a,b\n1,2\n3,4\n", ",");
    scan(r, 1);
    expect(r.quote).toBe(r.text.length);
  });
});
