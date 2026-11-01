/**
 * The fixture runner, shared by every TypeScript client.
 *
 * Browser-safe: this half parses a scenario from its text and replays it.
 * Reading the fixtures from disk (`load`, `loadAll`, `fixturesDir`) is in
 * `@getorrery/client/node`; a browser bundles the files' text instead.
 *
 * `sdk-ts` runs these and so does Ink (plan 09c). The **same files** the Rust
 * SDK runs: a scenario only one language checks is a scenario that has stopped
 * being a contract.
 */

import { type Frame, frameOf } from "./events.js";
import { type StoreState, SurfaceStore } from "./store.js";

/** One line of a scenario. */
export type Step =
  | { kind: "event"; frame: Frame }
  /** A frame this build cannot even parse. It still consumes its `seq`. */
  | { kind: "unknown"; seq: number; what: string }
  | { kind: "expect"; state: StoreState };

/** One fixture file. */
export interface Scenario {
  name: string;
  path: string;
  steps: Step[];
}

/** Every event `type` this build understands. */
const KNOWN = new Set([
  "RUN_STARTED",
  "RUN_FINISHED",
  "RUN_ERROR",
  "STEP_STARTED",
  "STEP_FINISHED",
  "TEXT_MESSAGE_START",
  "TEXT_MESSAGE_CONTENT",
  "TEXT_MESSAGE_END",
  "TOOL_CALL_START",
  "TOOL_CALL_ARGS",
  "TOOL_CALL_END",
  "TOOL_CALL_RESULT",
  "REASONING_START",
  "REASONING_MESSAGE_START",
  "REASONING_MESSAGE_CONTENT",
  "REASONING_MESSAGE_END",
  "REASONING_END",
  "STATE_SNAPSHOT",
  "STATE_DELTA",
  "CUSTOM",
  "SUBAGENT_STARTED",
  "SUBAGENT_FINISHED",
  "SUBAGENT_ERROR",
]);

/** Parse one scenario from its text. Throws naming the file and the line. */
export function parse(text: string, name: string, path: string = `${name}.jsonl`): Scenario {
  const steps: Step[] = [];
  text.split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim();
    if (!line || line.startsWith("#")) return;
    let value: Record<string, unknown>;
    try {
      value = JSON.parse(line) as Record<string, unknown>;
    } catch (e) {
      throw new Error(`${path}:${index + 1}: ${(e as Error).message}`);
    }
    if ("ev" in value) {
      const ev = frameOf(value["ev"]) as (Frame & { type?: string }) | null;
      if (!ev) {
        throw new Error(`${path}:${index + 1}: an event with no seq`);
      }
      steps.push(
        KNOWN.has(ev.type ?? "")
          ? { kind: "event", frame: ev }
          : { kind: "unknown", seq: ev.seq, what: ev.type ?? "?" },
      );
    } else if ("expect" in value) {
      steps.push({ kind: "expect", state: value["expect"] as StoreState });
    } else {
      throw new Error(`${path}:${index + 1}: expected \`ev\` or \`expect\``);
    }
  });
  return { name, path, steps };
}

/** The frames of a scenario, in order: what a fixture-backed fake connection plays. */
export function framesOf(scenario: Scenario): Frame[] {
  return scenario.steps.flatMap((s) => (s.kind === "event" ? [s.frame] : []));
}

/**
 * How many scenarios there are — the whole set, exactly.
 *
 * The twin of `orrery_client::conformance::SCENARIO_COUNT`. Every client
 * asserts this number rather than a floor of its own; two floors is how
 * fixtures get deleted and only one suite notices.
 *
 * It counts the `*.jsonl` files in `clients/conformance` and nothing below it:
 * `conformance/streams/` holds `ModelEvent` scripts for the fixture provider,
 * not AG-UI scenarios for a renderer, and `loadAll` is deliberately not
 * recursive.
 */
export const SCENARIO_COUNT = 47;

/** Every checkpoint in a scenario, with the store as it stood at each. */
export function checkpoints(
  scenario: Scenario,
): Array<{ index: number; actual: StoreState; expected: StoreState }> {
  const store = new SurfaceStore();
  const out: Array<{ index: number; actual: StoreState; expected: StoreState }> = [];
  for (const step of scenario.steps) {
    if (step.kind === "event") store.apply(step.frame);
    else if (step.kind === "unknown") store.applyUnknown(step.seq, step.what);
    else {
      out.push({
        index: out.length + 1,
        actual: structuredClone(store.state()),
        expected: step.state,
      });
    }
  }
  return out;
}

/** Replay a scenario and hand back the store it produced. */
export function replay(scenario: Scenario): SurfaceStore {
  const store = new SurfaceStore();
  for (const step of scenario.steps) {
    if (step.kind === "event") store.apply(step.frame);
    else if (step.kind === "unknown") store.applyUnknown(step.seq, step.what);
  }
  return store;
}
