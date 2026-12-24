// Coming from the old ADE (decision 0159 §1): the first run asks once, before
// anything else, whether to bring over its projects and agents (design/ade-terminal:
// from-old-ade). The host runs `orrery ade import`; the answer is written there.
import { signal } from "nsh";
import { call } from "./orrery.js";
import { screen } from "./state.js";

/** What `orrery ade import --check --json` found: `{ found, projects, agents, skipped, migration }`. */
export const found = signal<any>(null);
export const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Asks the host once at start; shows the question when the old ADE's data is there and nothing was answered. */
export function checkMigration() {
  // A harness without `ade import` (or no handler) rejects: nothing to ask.
  Promise.resolve()
    .then(() => call<any>("migration", { op: "check" }))
    .then(
      (r) => {
        if (r?.found !== true || r?.migration) return;
        found.set(r);
        // The check runs the harness and answers late: Welcome or What's new, opened by themselves meanwhile, give way
        // (only Welcome held it, so the first start never asked and the second did).
        if ([null, "start", "welcome", "whats-new"].includes(screen())) screen.set("migrate");
      },
      () => {},
    );
}
