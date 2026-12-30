// The two steps of making a session that the New session dialog (`screens/new-agent.tsx`) and the action
// `orrery.session.create` (`session-actions.ts`) share: adding its worktree, and starting it once it is saved. Each
// keeps its own flow around them (the dialog saves a new folder, edits, closes between the save and the start; the
// action checks a caller's input, opens the tab behind and says who did it).
import { call, explain } from "app/orrery.js";
import { pickedArgs, modelsOf, effortsOf, type Launcher } from "app/panels.js";
import { LOCAL, say } from "app/state.js";
import { startSession } from "./lifecycle.js";
import { home, type Session } from "./sessions.js";
import { branchProblem, worktreeArgs, worktreeDir, worktreeFault, worktreeRefusal, type WorktreeFault } from "./spawn.js";

/** The host's git on a machine: `{ code, out, err }` when git ran (any exit code); a rejection when refused. */
export type Ran = { code: number; out: string; err: string };
export const git = (machine: string, folder: string, args: string[]) => call<Ran>("git", { folder, machine, args });

/** Why no worktree was added, beside the words: git's fault, or `none` when git could not be asked at all. */
export type NoWorktree = Error & { fault: WorktreeFault | "none" };
const failed = (words: string, fault: NoWorktree["fault"]): NoWorktree => Object.assign(new Error(words), { fault });

/**
 * Adds a worktree of `branch` to the repository at `top` on `machine` and answers its folder. `making`: the branch is
 * new, made from what is checked out; else it is checked out there. `where`: `[new-session] worktrees` (the dialog's:
 * both layers'; a caller's: the person's own, so a repository's file never says where). Rejects with the words the
 * dialog shows (a `NoWorktree`). Limit: git runs the repository's own hooks as it checks out, with no press.
 */
export async function addWorktree(o: { machine: string; top: string; branch: string; making: boolean; where?: string }): Promise<string> {
  const b = o.branch;
  if (o.making && branchProblem(b)) throw failed(branchProblem(b)!, "no-branch");
  if (!b) throw failed("Pick a branch, or type a new one.", "no-branch");
  const wt = worktreeDir(o.top, b, o.where, home());
  const x = await git(o.machine, o.top, worktreeArgs(wt, b, !o.making)).catch((e) => {
    throw failed(/handles no/.test(String(e?.message ?? e)) ? "This build cannot add a worktree yet: turn In a new worktree off to start in the directory as it is." : explain(e), "none");
  });
  if (x.code !== 0) throw failed(worktreeRefusal(x.err || x.out, wt, b), worktreeFault(x.err || x.out));
  return wt;
}

/**
 * Starts the saved session `s` with its launcher's picks (`l` null: a shell, no pick) and answers its tab's place. A
 * model or an effort the launcher does not list adds nothing. One that does not start is said, with why, and answers
 * -1: the session stays saved, with its Start.
 */
export function startSaved(s: Session, l: Launcher | null, pick: { model: string; effort: string }): Promise<number> {
  const machine = s.machine ?? LOCAL;
  const listed = (v: string, of: string[]) => (of.includes(v) ? v : undefined);
  return startSession(s, l ? { picked: pickedArgs(l, pick.model, pick.effort, machine), model: listed(pick.model, modelsOf(l, machine)), effort: listed(pick.effort, effortsOf(l, machine)) } : {}).catch((e) => {
    say(`✗ ${s.name} is saved but did not start: ${explain(e)}`);
    return -1;
  });
}
