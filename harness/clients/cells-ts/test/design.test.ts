/**
 * Every element, in every state the design draws, at 80 and 40 columns, in
 * colour and in mono — against the design's own goldens, cell by cell. The
 * mirror of `harness/clients/cells/tests/design.rs`.
 *
 * `DESIGN_ONLY=footer,input` narrows the run; `DESIGN_SHOW=n` prints the
 * first n misses in full.
 */

import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { ELEMENTS, compose, golden, render, type ScreenView } from "../src/index";

const DIR = join(dirname(fileURLToPath(import.meta.url)), "../../conformance/design");

type J = any;

function load(p: string): J {
  return JSON.parse(readFileSync(p, "utf8"));
}

function merge(base: J, over: J): J {
  return { ...(base ?? {}), ...(over ?? {}) };
}

type Key = [string, string, string];

interface Miss {
  what: string;
  why: string;
  key: Key;
}

interface Deviation {
  element: string;
  state: string | null;
  render: string | null;
  used: boolean;
}

function covers(d: Deviation, [id, state, rend]: Key): boolean {
  if (d.element !== id) return false;
  if (d.state != null && d.state !== state) return false;
  if (d.render != null) {
    if (d.render.startsWith("*")) return rend.endsWith(d.render.slice(1));
    return d.render === rend;
  }
  return true;
}

function deviations(): Deviation[] {
  const ds = load(join(DIR, "deviations.json"));
  expect(Array.isArray(ds)).toBe(true);
  return ds.map((d: J) => {
    expect(typeof d.reason === "string" && d.reason.length > 20, `a deviation says why: ${JSON.stringify(d)}`).toBe(true);
    return {
      element: d.element,
      state: typeof d.state === "string" ? d.state : null,
      render: typeof d.render === "string" ? d.render : null,
      used: false,
    };
  });
}

function check(id: string, misses: Miss[], passed: { n: number }): void {
  const g = load(join(DIR, "golden", `${id}.json`));
  const pf = join(DIR, "props", `${id}.json`);
  if (!existsSync(pf)) {
    misses.push({ what: id, why: "no props fixture", key: [id, "", ""] });
    return;
  }
  const props = load(pf);
  for (const st of g.states) {
    if (st.na !== undefined) continue;
    const name: string = st.name;
    const over = props.states?.[name];
    if (over === undefined) {
      misses.push({ what: `${id} · ${name}`, why: "no props for this state", key: [id, name, ""] });
      continue;
    }
    const p = merge(props.base, over);
    for (const [key, want] of Object.entries(st.renders as Record<string, J[]>)) {
      const m = key.endsWith("m");
      const w = Number.parseInt(key.replace(/m$/, ""), 10);
      const what = `${id} · ${name} · ${w}${m ? " mono" : ""}`;
      const key3: Key = [id, name, key];
      let got: J[];
      try {
        got = golden.rows(render(id, structuredClone(p), w, m), w);
      } catch (e) {
        misses.push({ what, why: e instanceof Error ? (e.stack ?? e.message) : String(e), key: key3 });
        continue;
      }
      const d = m ? golden.diffMono(want, got) : golden.diff(want, got);
      if (d === null) passed.n += 1;
      else misses.push({ what, why: d, key: key3 });
    }
  }
}

function report(passed: number, misses: Miss[]): string {
  let msg = `${passed} renders match, ${misses.length} do not:\n`;
  for (const m of misses) msg += `  ✗ ${m.what} — ${m.why.split("\n")[0]}\n`;
  const show = Number.parseInt(process.env.DESIGN_SHOW ?? "3", 10);
  for (const m of misses.slice(0, show)) msg += `\n━━ ${m.what}\n${m.why}\n`;
  return msg;
}

describe("design goldens", () => {
  it("every element matches the design", () => {
    const only = process.env.DESIGN_ONLY?.split(",") ?? null;
    let misses: Miss[] = [];
    const passed = { n: 0 };
    for (const id of ELEMENTS) {
      if (only !== null && !only.includes(id)) continue;
      check(id, misses, passed);
    }
    const devs = deviations();
    misses = misses.filter((m) => {
      const d = devs.find((x) => covers(x, m.key));
      if (d === undefined) return true;
      d.used = true;
      return false;
    });
    if (only === null) {
      for (const d of devs.filter((x) => !x.used && !x.element.startsWith("screen:"))) {
        misses.push({
          what: `deviation ${d.element} ${d.state} ${d.render}`,
          why: "listed in deviations.json but the render now matches the sheet: remove it",
          key: ["", "", ""],
        });
      }
    }
    expect(misses.length, report(passed.n, misses)).toBe(0);
    expect(passed.n).toBeGreaterThan(0);
  });

  it("every screen matches the design", () => {
    const goldens = load(join(DIR, "golden/screens.json"));
    const props = load(join(DIR, "props/screens.json"));
    const devs = deviations();
    const misses: string[] = [];
    let passed = 0;
    for (const sc of goldens) {
      const id: string = sc.id;
      const p = props[id];
      if (p === undefined) {
        misses.push(`${id}: no props`);
        continue;
      }
      const view = p as ScreenView;
      for (const [key, want] of Object.entries(sc.renders as Record<string, J[]>)) {
        const m = key.endsWith("m");
        const w = Number.parseInt(key.replace(/m$/, ""), 10);
        const h: number = sc.height[String(w)];
        const got = golden.rows(compose(structuredClone(view), w, h, m), w);
        const key3: Key = [`screen:${id}`, "", key];
        const d = m ? golden.diffMono(want, got) : golden.diff(want, got);
        if (d === null) passed += 1;
        else if (devs.some((x) => covers(x, key3))) passed += 1;
        else misses.push(`${id} · ${key}: ${d}`);
      }
    }
    expect(misses.length, `${passed} screens match, ${misses.length} do not:\n${misses.join("\n\n")}`).toBe(0);
    expect(passed).toBeGreaterThan(0);
  });
});
