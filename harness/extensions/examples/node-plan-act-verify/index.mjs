// Shape the loop (decisions 0008 and 0078): the default flow is one turn per
// input; this one plans, acts step by step, then verifies.
//
// - plan:   the first turn gets a context section asking for a numbered plan,
//           and a `tool.before` gate refuses every tool until it is written.
// - act:    the driver answers each completed turn with "carry out step N",
//           up to `maxSteps` (6 by default).
// - verify: one last input asks the model to check its work against the plan;
//           after that the driver answers nothing and the run ends.
//
// Nothing returns "continue": core still runs every pass, checks policy on
// every call and stops the run at its budget.

import { defineExtension } from "@getorrery/ext";

const CAP = 6;

// The plan of each session's current run, by session id: no entry is the plan
// phase. In memory only: a restarted extension starts over at the plan phase.
const runs = new Map();
const keyOf = (host) => host?.at?.session ?? "local";
const capOf = (host) => {
  const n = Number(host?.config?.maxSteps);
  return Number.isInteger(n) && n > 0 ? n : CAP;
};

/** The numbered lines of a plan: `1. Read the file` or `2) Fix it`. */
export const stepsOf = (text) =>
  [...String(text).matchAll(/^\s*\d+[.)]\s+(.+)$/gm)].map((m) => m[1].trim());

export default defineExtension({
  contextSections: [
    {
      name: "plan-first",
      render: (host) =>
        runs.has(keyOf(host))
          ? null
          : `Plan first. Answer only with a short numbered plan, one step per line ` +
            `(\`1. ...\`), at most ${capOf(host)} steps. Call no tools yet: ` +
            `they are refused until the plan is written. You will be asked to carry out each step.`,
    },
  ],

  interceptors: {
    "tool.before": {
      name: "no-tools-while-planning",
      mode: "gate",
      agents: ["main"],
      run: (_payload, host) =>
        runs.has(keyOf(host))
          ? null
          : { deny: "plan-act-verify: no tools while planning. Answer with a numbered plan first; tools open at step 1." },
    },
  },

  driver: {
    name: "plan-act-verify",
    afterTask({ last, tasks }, host) {
      const key = keyOf(host);
      // The first task of a run is the plan: (re)start this session's state.
      if (tasks === 1) {
        const all = stepsOf(last);
        const steps = all.length ? all.slice(0, capOf(host)) : ["the task as asked"];
        runs.set(key, { steps, cut: Math.max(0, all.length - steps.length) });
        return `Carry out step 1 of ${steps.length}: ${steps[0]}`;
      }
      const run = runs.get(key);
      if (!run) return null;
      const done = tasks - 1; // steps finished so far
      if (done < run.steps.length) {
        return `Carry out step ${done + 1} of ${run.steps.length}: ${run.steps[done]}`;
      }
      if (done === run.steps.length) {
        const cut = run.cut ? ` The plan had ${run.cut} more step(s) past the cap; list them as not done.` : "";
        return (
          `Verify: check your work against the plan, step by step:\n` +
          run.steps.map((s, i) => `${i + 1}. ${s}`).join("\n") +
          `\nSay what is done and what is not. Start no new work.${cut}`
        );
      }
      // Verify answered: add nothing, and the run ends.
      runs.delete(key);
      return null;
    },
  },
});
