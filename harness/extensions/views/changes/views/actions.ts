// What an agent can ask of Changes with `orrery command run changes.<id>`: the view's own git functions behind
// described commands (`./actions-spec` holds the descriptors; `orrery.toml` repeats them). Registered by the panel's
// entry (`panel.tsx`), which the terminal and the desktop both load, so a call to a closed view loads that.

import { agents, command, focused, openTab, type Caller } from "@getorrery/app";
import { cleanup } from "@getorrery/app/ui";
import {
  branchProblem,
  commit,
  commitProblem,
  createBranch,
  discard,
  fetch,
  loadBranches,
  loadChanges,
  loadPatch,
  loadStashes,
  loadSync,
  look,
  pendingText,
  pull,
  push,
  stage,
  stageAll,
  stashApply,
  stashDrop,
  stashSave,
  switchTo,
  unstage,
  type Changes,
  type FileChange,
  type Pending,
} from "./changes";
import { preparePr } from "./pr";
import { SPECS } from "./actions-spec";

/** Refuse the call: what is wrong, then what to do, in one message the caller reads. */
function refuse(p: { why: string; fix: string }): never {
  throw new Error(`${p.why} ${p.fix}`);
}
const ok = (r: { ok: boolean; why?: string; fix?: string }) => {
  if (!r.ok) refuse(r as { why: string; fix: string });
};

/** The folder of the session that asked (its terminal id), else of the focused one. */
function dirOf(caller: Caller): string {
  const id = caller.session;
  const a = id ? agents().find((x) => x.id === id) : focused();
  if (!a) {
    refuse(id ? { why: `Session ${id} is not open in the app.`, fix: "Run it from a terminal of a session the window shows." } : { why: "No session is focused.", fix: "Focus a session in the app, then run it again." });
  }
  // `exec` runs on the focused agent's machine: a folder of another machine's session would be read on the wrong one.
  if (id && focused() && focused()!.machine !== a.machine) {
    refuse({ why: `Session ${id} runs on ${a.machine}, but git runs on the focused session's machine (${focused()!.machine}).`, fix: `Focus a session on ${a.machine}, then run it again.` });
  }
  return a.cwd;
}

async function changesOf(dir: string): Promise<{ changes: Changes; pending: Pending; upstream: string; ahead: number; behind: number }> {
  const s = await loadChanges(dir);
  if (!s.ok) refuse(s);
  const y = await loadSync(dir, s.changes.branch, s.changes.detached);
  return { changes: s.changes, pending: y.pending, upstream: y.upstream, ahead: y.ahead, behind: y.behind };
}

const noPending = (p: Pending) => {
  const t = pendingText(p);
  if (t) refuse(t);
};

/** The input's file list: non-empty strings. The app checks only that it is an array. */
function pathsOf(input: { files?: unknown }): string[] {
  const f = input.files;
  if (!Array.isArray(f) || f.length === 0 || f.some((x) => typeof x !== "string" || !x.trim())) {
    refuse({ why: "`files` must be a list of paths, none empty.", fix: "Pass the paths `changes.status` lists, as strings." });
  }
  return f as string[];
}

const slim = (c: FileChange) => ({ path: c.path, kind: c.kind, added: c.added ?? null, deleted: c.deleted ?? null });
const DIFF_CAP = 100_000;
/** `discard` starts no file after this: the app gives up on a call at 30 s, and a loop that went on would be told to nobody. */
const DISCARD_MS = 20_000;
const NO_TRASH = "An action discards only what the trash can take back, and only files of the session in front: focus this session in the app and run it again, close what holds the file open, or leave the file and tell the person.";

const handlers: Record<string, (input: any, dir: string) => unknown> = {
  async status(_i, dir) {
    const s = await changesOf(dir);
    const { changes } = s;
    return { branch: changes.branch, detached: !!changes.detached, upstream: s.upstream, ahead: s.ahead, behind: s.behind, pending: s.pending, staged: changes.staged.map(slim), unstaged: changes.unstaged.map(slim) };
  },
  async diff(i: { path: string; staged?: boolean }, dir) {
    const { changes } = await changesOf(dir);
    const u = changes.unstaged.find((c) => c.path === i.path);
    const s = changes.staged.find((c) => c.path === i.path);
    const staged = i.staged ?? !u;
    const c = staged ? s : u;
    if (!c) refuse({ why: `${i.path} has no ${staged ? "staged" : "unstaged"} change.`, fix: "Pass a path `changes.status` lists, and `staged` for the list it is in." });
    if (c.kind === "untracked") refuse({ why: `${i.path} is a new file git does not track yet: it has no diff.`, fix: "Read the file itself, or stage it first." });
    const r = await loadPatch(dir, c, staged);
    if (!r.ok) refuse(r);
    const text = [...r.patch.head, ...r.patch.hunks.flat()].join("\n");
    return { path: i.path, staged, binary: r.patch.binary, hunks: r.patch.hunks.length, truncated: text.length > DIFF_CAP, diff: text.slice(0, DIFF_CAP) };
  },
  async stage(i, dir) {
    const files = pathsOf(i);
    ok(await stage(dir, files));
    return { count: files.length };
  },
  async unstage(i, dir) {
    const files = pathsOf(i);
    ok(await unstage(dir, files));
    return { count: files.length };
  },
  async "stage-all"(_i, dir) {
    const { changes } = await changesOf(dir);
    if (!changes.unstaged.length) refuse({ why: "There is nothing unstaged.", fix: "Change a file first." });
    ok(await stageAll(dir));
    return { count: changes.unstaged.length };
  },
  async discard(i, dir) {
    const end = Date.now() + DISCARD_MS;
    const files = [...new Set(pathsOf(i))]; // twice in the list is once in the trash
    const { changes, pending } = await changesOf(dir);
    noPending(pending);
    const found = files.map((p) => {
      const c = changes.unstaged.find((x) => x.path === p);
      if (!c) refuse({ why: `${p} has no unstaged change.`, fix: "Only unstaged edits are discarded: unstage it first, or pass a path `changes.status` lists under unstaged." });
      return c;
    });
    const done: string[] = [];
    const sofar = () => (done.length ? `Discarded ${done.join(", ")}, then stopped. ` : "");
    const inTime = () => {
      if (Date.now() > end) refuse({ why: `${sofar() || "Nothing was discarded. "}${DISCARD_MS / 1000} s passed, and a call has 30.`, fix: "Run it again with fewer files, of those `changes.status` still lists." });
    };
    // Looked at all before the first runs: a refusal halfway would leave some thrown away.
    for (const c of found) {
      inTime();
      const l = await look(dir, c, { discard: true });
      if (!l.ok) refuse(l);
    }
    for (const c of found) {
      inTime();
      const r = await discard(dir, c);
      // The host's reason tells a person to delete for good instead: an agent is told what it may do.
      if (!r.ok) refuse(r.retry ? { why: `${sofar() || "Nothing was discarded. "}The trash did not take ${c.path}.`, fix: NO_TRASH } : { why: sofar() + r.why, fix: r.fix });
      done.push(c.path);
    }
    return { count: done.length };
  },
  async commit(i: { message: string }, dir) {
    const { changes, pending } = await changesOf(dir);
    const p = commitProblem(i.message, changes.staged.length, false, pending);
    if (p) refuse(p);
    ok(await commit(dir, i.message));
    return { branch: changes.branch, files: changes.staged.length };
  },
  async push(_i, dir) {
    const { changes, upstream } = await changesOf(dir);
    ok(await push(dir, changes.branch, { setUpstream: !changes.detached && !upstream, detached: changes.detached }));
    return { branch: changes.branch, upstream };
  },
  async pull(_i, dir) {
    const { changes } = await changesOf(dir);
    ok(await pull(dir));
    return { branch: changes.branch };
  },
  async fetch(_i, dir) {
    const { changes } = await changesOf(dir);
    ok(await fetch(dir));
    return { branch: changes.branch };
  },
  async branches(_i, dir) {
    const r = await loadBranches(dir);
    if (!r.ok) refuse(r);
    return { current: r.branches.find((b) => b.current)?.name ?? "", branches: r.branches };
  },
  async "switch-branch"(i: { name: string }, dir) {
    const { pending } = await changesOf(dir);
    noPending(pending);
    const r = await loadBranches(dir);
    if (!r.ok) refuse(r);
    // Only a listed name: anything else could be read by git as a flag or a revision.
    if (!r.branches.some((b) => b.name === i.name)) refuse({ why: `There is no branch ${i.name}.`, fix: "Pass a name `changes.branches` lists, or make one with `changes.create-branch`." });
    ok(await switchTo(dir, i.name));
    return { branch: i.name };
  },
  async "create-branch"(i: { name: string }, dir) {
    const { pending } = await changesOf(dir);
    noPending(pending);
    const r = await loadBranches(dir);
    if (!r.ok) refuse(r);
    const p = branchProblem(i.name, r.branches);
    if (p) refuse(p);
    ok(await createBranch(dir, i.name));
    return { branch: i.name.trim() };
  },
  async stashes(_i, dir) {
    const r = await loadStashes(dir);
    if (!r.ok) refuse(r);
    return { stashes: r.stashes };
  },
  async "stash-save"(i: { message?: string }, dir) {
    const { pending } = await changesOf(dir);
    noPending(pending);
    ok(await stashSave(dir, i.message ?? ""));
    const r = await loadStashes(dir);
    return { stashes: r.ok ? r.stashes.length : 0 };
  },
  async "stash-apply"(i: { ref: string }, dir) {
    await knownStash(dir, i.ref);
    ok(await stashApply(dir, i.ref));
    return { ref: i.ref };
  },
  async "stash-drop"(i: { ref: string }, dir) {
    await knownStash(dir, i.ref);
    ok(await stashDrop(dir, i.ref));
    return { ref: i.ref };
  },
  async "pull-request"(_i, dir) {
    const r = await preparePr(dir);
    if (!r.ok) refuse(r);
    return { branch: r.branch, base: r.base, upstream: r.upstream, unpushed: r.unpushed, ...(r.existing ? { number: r.existing.number, url: r.existing.url } : {}) };
  },
};

async function knownStash(dir: string, ref: string) {
  const r = await loadStashes(dir);
  if (!r.ok) refuse(r);
  if (!r.stashes.some((s) => s.ref === ref)) refuse({ why: `There is no stash ${ref}.`, fix: "Pass a ref `changes.stashes` lists, such as stash@{0}." });
}

/** Add every action; each removes itself when the view closes. */
export function registerActions() {
  for (const spec of SPECS) {
    const name = spec.id.replace(/^changes\./, "");
    cleanup(
      command(spec, async (input: Record<string, unknown>, caller: Caller) => {
        if (name === "show") {
          const r = await openTab("panel");
          if (!r.ok) refuse("refused" in r ? r.refused : { why: r.error, fix: "Open the app's window, then run it again." });
          return { opened: true };
        }
        return handlers[name](input, dirOf(caller));
      }),
    );
  }
}
