import { describe, it, expect } from "vitest";
import {
  componentStyles,
  formatFinding,
  parseTokenNames,
  scanKouji,
  scanText,
  scanTokenDefs,
  tokenNames,
} from "./check-tokens.mjs";

describe("scanTokenDefs (tokens live in ui/styles)", () => {
  const tokens = parseTokenNames(`
    @property --fs-code { syntax: "<length>"; inherits: true; initial-value: 13px; }
    :root { --accent: #a855f7; --sp-3: round(calc(6px * var(--density)), 1px); }
    [data-theme="orrery-light"] { --bg: #dedede; }`);

  it("parses declared and registered names", () => {
    expect([...tokens].sort()).toEqual(["--accent", "--bg", "--fs-code", "--sp-3"]);
  });

  it("reads the real tokens.css, including the code-surface tokens Monaco/xterm read", () => {
    const real = tokenNames();
    for (const t of ["--fs-code", "--lh-code", "--row-h", "--accent", "--well", "--density"]) {
      expect(real.has(t)).toBe(true);
    }
  });

  it("flags a redefinition in CSS, a component style and an inline style", () => {
    expect(scanTokenDefs(":root { --accent: red; }", "styles.css", tokens)).toEqual(["defines token --accent"]);
    expect(scanTokenDefs("styles: [`:host{--sp-3:4px}`]", "x.component.ts", tokens)).toEqual([
      "defines token --sp-3",
    ]);
    expect(scanTokenDefs('template: `<i style="--bg: #000"></i>`', "x.component.ts", tokens)).toEqual([
      "defines token --bg",
    ]);
    expect(scanTokenDefs("@property --fs-code { syntax: '<length>'; }", "styles.css", tokens)).toEqual([
      "registers token --fs-code",
    ]);
  });

  it("allows reading a token and defining an app-local property", () => {
    expect(scanTokenDefs(".a { color: var(--accent); --head-accent: var(--accent); }", "styles.css", tokens)).toEqual([]);
    expect(scanTokenDefs("getPropertyValue('--accent')", "x.ts", tokens)).toEqual([]);
  });

  it("ignores comments", () => {
    expect(scanTokenDefs("/* --accent: red */ .a{}", "styles.css", tokens)).toEqual([]);
    expect(scanTokenDefs("// --accent: red\nconst a = 1;", "x.ts", tokens)).toEqual([]);
  });
});

describe("scanKouji (kouji looks live in ui/styles)", () => {
  it("flags --kj-* declarations anywhere", () => {
    expect(scanKouji(".row { --kj-button-fg: red; }", "styles.css")).toEqual(["declares --kj-button-fg"]);
    expect(scanKouji('template: `<kj-button style="--kj-button-justify:center">`', "x.component.ts")).toEqual([
      "declares --kj-button-justify",
    ]);
  });

  it("flags selectors that target a kj class or element", () => {
    expect(scanKouji(".split .kj-button { flex: 1; }", "styles.css")).toEqual([
      "overrides kj selector `.split .kj-button`",
    ]);
    expect(scanKouji("app-select, kj-select { display: block; }", "styles.css")).toEqual([
      "overrides kj selector `kj-select`",
    ]);
    expect(
      scanKouji("styles: [`:host ::ng-deep .kj-badge { gap: 2px }`, `.x{}`]", "x.component.ts"),
    ).toEqual(["overrides kj selector `:host ::ng-deep .kj-badge`"]);
    expect(scanKouji("@media (hover:none) { .a > kj-tab { opacity: 1 } }", "styles.css")).toEqual([
      "overrides kj selector `.a > kj-tab`",
    ]);
  });

  it("allows using kj in templates and the reset that excludes kouji", () => {
    const tpl = 'template: `<kj-button class="kj-push" kjVariant="ghost">Go</kj-button> @if (a) { <kj-badge/> }`';
    expect(scanKouji(tpl, "x.component.ts")).toEqual([]);
    expect(scanKouji('*:where(:not([class*="kj-"])) { margin: 0; }', "styles.css")).toEqual([]);
    expect(scanKouji("/* .kj-button { } */ .a { color: var(--kj-fg-default); }", "styles.css")).toEqual([]);
  });

  it("extracts component styles from a string, a template and an array", () => {
    expect(componentStyles("styles: `.a{}`")).toBe(".a{}");
    expect(componentStyles("styles: ['.a{}', `.b{${1}}`]")).toBe(".a{}\n.b{0}");
  });

  it("names the file, the offender and where it lives", () => {
    const line = formatFinding("src/app/x.component.ts", { rule: "kouji", v: "declares --kj-button-fg" });
    expect(line).toContain("src/app/x.component.ts");
    expect(line).toContain("--kj-button-fg");
    expect(line).toContain("lives in ui/styles");
    expect(formatFinding("styles.css", { rule: "tokens", v: "defines token --accent" })).toContain(
      "lives in ui/styles",
    );
  });
});

describe("scanText", () => {
  it("flags px literals in target properties", () => {
    expect(scanText('style="padding:6px 10px 7px;gap:7px"')).toEqual([
      "padding: 6px 10px 7px",
      "gap: 7px",
    ]);
    expect(scanText("font-size:9.5px")).toEqual(["font-size: 9.5px"]);
  });

  it("allows tokens, 0, 1px borders, 999px, percentages", () => {
    expect(scanText("padding:var(--sp-3) var(--sp-5)")).toEqual([]);
    expect(scanText("height:1px")).toEqual([]);
    expect(scanText("border-radius:999px")).toEqual([]);
    expect(scanText("margin:0;width:100%")).toEqual([]);
  });

  it("covers width properties — a text container must grow with its text", () => {
    // These were deliberately out of scope until the type ramp was rebased, at
    // which point fixed-width panels began clipping their own contents.
    expect(scanText("max-height:320px;width:252px")).toEqual([
      "max-height: 320px",
      "width: 252px",
    ]);
  });

  it("still ignores line-height and border", () => {
    expect(scanText("line-height:20px;border:1px solid")).toEqual([]);
  });

  it("accepts the density-derived and responsive forms", () => {
    // A px literal multiplied by the density scalar IS the tokenized form.
    expect(scanText("width:round(calc(196px * var(--density)), 1px)")).toEqual([]);
    expect(scanText("max-width:calc(100vw - 32px)")).toEqual([]);
    expect(scanText("width:min(340px, 86%)")).toEqual([]);
  });

  it("exempts allowlisted px TOKENS, not whole declarations", () => {
    // Matching used to be a substring test on the raw declaration, so an entry
    // for "5px" silently permitted 15px/105px, and one matched token exempted
    // every other px beside it.
    expect(scanText("gap:5px", "conflict-view.component.ts")).toEqual([]);
    expect(scanText("padding:105px", "conflict-view.component.ts")).toEqual([
      "padding: 105px",
    ]);
    expect(scanText("padding:5px 55px", "conflict-view.component.ts")).toEqual([
      "padding: 5px 55px",
    ]);
  });

  it("does not match custom-property definitions", () => {
    expect(scanText("--row-h: calc(30px * var(--density))")).toEqual([]);
  });

  it("flags negative margins", () => {
    expect(scanText("margin-left:-8px")).toEqual(["margin-left: -8px"]);
  });
});
