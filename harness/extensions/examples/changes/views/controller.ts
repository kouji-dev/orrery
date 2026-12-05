// What both drawings of the Changes panel share: the folder's changes and its branch against the remote, read
// again when the folder changes, and one git action at a time with its progress and its failure. The terminal's
// (`./panel`) and the desktop's (`./desktop`) only draw it and bind keys.

import { focused, notify, watch, type Unwatch } from "@getorrery/app";
import { cleanup, effect, signal } from "@getorrery/app/ui";
import { loadChanges, loadSync, push, type Changes, type Done, type Load, type Sync } from "./changes";

export type Problem = { why: string; fix: string };

export function controller(onRead?: (dir: string) => Promise<void>) {
  const state = signal<Load | undefined>(undefined);
  const sync = signal<Sync | undefined>(undefined);
  /** What runs now (`Pushing…`); "" when idle. One action at a time: a press meanwhile does nothing. */
  const busy = signal("");
  /** The last action's failure: git's words and the fix, until the next action or a close. */
  const problem = signal<Problem | undefined>(undefined);
  let reading = false;
  let again = false;

  const cwd = () => focused()?.cwd;
  const changes = (): Changes => {
    const s = state();
    return s?.ok ? s.changes : { staged: [], unstaged: [], branch: "" };
  };

  // One read at a time; changes that arrive meanwhile ask for one more read, not one each.
  async function refresh(dir = cwd()) {
    if (!dir) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    try {
      do {
        again = false;
        const s = await loadChanges(dir);
        state.set(s);
        sync.set(s.ok ? await loadSync(dir, s.changes.branch, s.changes.detached) : undefined);
        await onRead?.(dir);
      } while (again);
    } finally {
      reading = false;
    }
  }

  effect(() => {
    const dir = cwd();
    if (!dir) return;
    let unwatch: Unwatch | undefined;
    let gone = false;
    problem.set(undefined);
    void refresh(dir);
    void watch(dir, () => void refresh(dir)).then((r) => {
      if (!r.ok) return; // the panel still reads on r; the refusal shows on the next read if it is git's
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  /** Run one action: `label` shows while it runs, `done` is said when it worked; then the folder is read again. */
  async function run(label: string, fn: (dir: string) => Promise<Done>, done?: string): Promise<boolean> {
    const dir = cwd();
    if (!dir || busy()) return false;
    busy.set(label);
    problem.set(undefined);
    let r: Done;
    try {
      r = await fn(dir);
    } finally {
      busy.set("");
    }
    if (!r.ok) problem.set({ why: r.why, fix: r.fix });
    else if (done) notify(done);
    void refresh(dir);
    return r.ok;
  }

  const pending = () => sync()?.pending ?? "";
  /** Push would need `--set-upstream`: the branch tracks nothing yet. */
  const needsUpstream = () => !changes().detached && !!sync() && !sync()!.upstream;
  const pushNow = (setUpstream = false) => {
    const { branch, detached } = changes();
    return run("Pushing…", (dir) => push(dir, branch, { setUpstream, detached }), `Pushed ${branch}.`);
  };

  return { state, sync, busy, problem, cwd, changes, refresh, run, pending, needsUpstream, pushNow };
}
