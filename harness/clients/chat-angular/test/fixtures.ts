/** The conformance scenarios, read from disk (test-only: the library never touches `node:`). */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { type Frame, SurfaceStore, conformance } from "@getorrery/client";
import type { AnimDef } from "@getorrery/protocol";
import { Component, input } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { KjChartComponent } from "@kouji-ui/components";
import { OrrerySurfaceComponent } from "../src/public-api";

const here = dirname(fileURLToPath(import.meta.url));
export const FIXTURES = join(here, "../../conformance");

export function scenario(name: string): conformance.Scenario {
  return conformance.parse(readFileSync(join(FIXTURES, `${name}.jsonl`), "utf8"), name);
}

export function frames(name: string): Frame[] {
  return conformance.framesOf(scenario(name));
}

/** A store fed the first `n` frames of a scenario (all of them when `n` is absent). */
export function storeAt(name: string, n?: number): SurfaceStore {
  const s = new SurfaceStore();
  for (const f of frames(name).slice(0, n)) s.apply(f);
  return s;
}

/** The host's real mark definition. */
export const MARK: AnimDef = JSON.parse(
  readFileSync(join(here, "../../../core/crates/orrery-client-host/assets/orrery.anim.json"), "utf8"),
) as AnimDef;

/** Let the chat's frame loop (it draws once per animation frame) and Angular's scheduler run. */
export async function settle(ms = 0): Promise<void> {
  for (let i = 0; i < 5; i += 1) await new Promise((r) => setTimeout(r, ms));
  await new Promise<void>((r) => (typeof requestAnimationFrame === "function" ? requestAnimationFrame(() => r()) : setTimeout(r, 16)));
  for (let i = 0; i < 2; i += 1) await new Promise((r) => setTimeout(r, ms));
}

/** kj-chart draws on a canvas through ECharts, which jsdom has not: a stand-in that keeps its inputs. */
@Component({ selector: "kj-chart", standalone: true, template: "", host: { role: "img", "[attr.aria-label]": "ariaLabel()" } })
class StubChart {
  readonly option = input<unknown>();
  readonly height = input<string | number>(280);
  readonly ariaLabel = input("");
  readonly caption = input("");
}

export function stubChart(): void {
  TestBed.overrideComponent(OrrerySurfaceComponent, { remove: { imports: [KjChartComponent] }, add: { imports: [StubChart] } });
}
