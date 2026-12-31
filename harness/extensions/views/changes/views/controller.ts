// What both drawings of the Changes panel share: the folder's changes and its branch against the remote, read
// again when the folder changes, and one git action at a time with its progress and its failure. The terminal's
// (`./panel`) and the desktop's (`./desktop`) only draw it and bind keys.

import { desk, exec, focused, notify, settings, watch, type PaneStatus, type Unwatch } from "@getorrery/app";
import { cleanup, computed, desktop, effect, saveSetting, signal } from "@getorrery/app/ui";
import { layoutOf, listOf, loadChanges, look, mergedChanges, loadSync, push, QUIET, type Changes, type DiffLayout, type Done, type FileChange, type ListForm, type Load, type Problem, type Question, type Sync, type Tried } from "./changes";

/** A switch kept in `[extensions.changes] <key>`: the setting until the person picks, which shows at once and saves it (a refusal is said, the pick still holds for the run). */
function remembered<T extends string>(key: string, read: (s: Readonly<Record<string, unknown>>) => T, word: (v: T) => string) {
  const picked = signal<T | undefined>(undefined);
  const form = (): T => picked() ?? read(settings());
  const pick = (v: T) => {
    if (v === form()) return;
    picked.set(v);
    void saveSetting(key, v).then((r) => {
      if (!r.ok) notify(`${word(v)} holds until Changes closes, but was not saved: ${r.why}`);
    });
  };
  return { form, pick };
}

/** Tree or Flat: `[extensions.changes] list`, on the list's switch. */
export const listForm = () => remembered<ListForm>("list", listOf, (v) => (v === "flat" ? "Flat" : "Tree"));
/** Unified or Side by side: `[extensions.changes] diff`, on the diff's switch. */
export const diffLayout = () => remembered<DiffLayout>("diff", layoutOf, (v) => (v === "split" ? "Side by side" : "Unified"));

/**
 * The change a file handed over names (the Files tree passes its absolute path; git's are from the repository's
 * top): the longest path it ends with, unstaged before staged. Slashes and case are not told apart.
 */
export function handedChange(c: Changes, path: string): { staged: boolean; path: string } | undefined {
  const norm = (x: string) => x.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  const want = norm(path);
  const hits = (list: FileChange[], staged: boolean) =>
    list.filter((x) => want === norm(x.path) || want.endsWith("/" + norm(x.path))).map((x) => ({ staged, path: x.path }));
  const all = [...hits(c.unstaged, false), ...hits(c.staged, true)];
  return all.sort((a, b) => b.path.length - a.path.length)[0];
}

/** How long the watch gathers changes before one read: a save shows within about this, a build is one read a window. */
export const SETTLE_MS = 1000;
/** git's own files that change what the panel shows; the rest of `.git` (objects, logs, locks, FETCH_HEAD) does not. */
const GIT_SHOWN = /\/\.git\/(index|HEAD|packed-refs|MERGE_HEAD|REBASE_HEAD|CHERRY_PICK_HEAD|refs\/.*)$/;
const parent = (p: string) => p.slice(0, p.lastIndexOf("/"));

/**
 * The watch's changes, gathered for `SETTLE_MS`, then `read` once if any could show: a file in a folder git ignores
 * (a build's output, `node_modules`) and git's own data are dropped. Which folders are ignored is asked of git
 * (`check-ignore`, one run per window for the folders not seen yet) and kept until a `.gitignore` changes.
 */
export function settle(dir: string, read: () => void) {
  // The folder itself is never ignored (and git refuses to be asked about a repository's top).
  const top = dir.replace(/\\/g, "/").replace(/\/+$/, "");
  const ignored = new Map<string, boolean>([[top, false]]);
  let paths = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopped = false;
  async function fire() {
    const seen = paths;
    paths = new Set();
    timer = undefined;
    let show = false;
    const ask = new Set<string>();
    for (const p of seen) {
      // The watched folder itself: the node lost changes (a build outran the watch), so anything may have changed.
      if (p.replace(/\/+$/, "").toLowerCase() === top.toLowerCase()) show = true;
      else if (p.includes("/.git/")) show ||= GIT_SHOWN.test(p);
      else if (/(^|\/)\.gitignore$/.test(p)) {
        ignored.clear();
        ignored.set(top, false);
        show = true;
      }
      else if (ignored.get(parent(p)) === false) show = true;
      else if (!ignored.has(parent(p))) ask.add(parent(p));
    }
    if (!show && ask.size) {
      // shortcut: past 64 new folders in one window the panel just reads; a cache this big is a fresh checkout.
      if (ask.size > 64) show = true;
      else {
        // Names one a line, as they are: `-z` wants them on stdin, and a view's `exec` has none.
        const r = await exec("git", [QUIET, "-c", "core.quotePath=false", "check-ignore", "--", ...ask], { cwd: dir });
        // Exit 0: some named back; 1: none; anything else (not a repository): read and let the read say why.
        const named = r.ok && (r.value.code === 0 || r.value.code === 1) ? new Set(r.value.stdout.split("\n")) : undefined;
        for (const d of ask) {
          if (named) ignored.set(d, named.has(d));
          if (!named?.has(d)) show = true;
        }
      }
    }
    if (show && !stopped) read();
  }
  return {
    add(path: string) {
      paths.add(path.replace(/\\/g, "/"));
      timer ??= setTimeout(() => void fire(), SETTLE_MS);
    },
    stop() {
      stopped = true;
      if (timer) clearTimeout(timer);
      timer = undefined;
    },
  };
}

export function controller(onRead?: (dir: string) => Promise<void>) {
  const state = signal<Load | undefined>(undefined);
  const sync = signal<Sync | undefined>(undefined);
  /** What runs now (`Pushing…`); "" when idle. One action at a time: a press meanwhile does nothing. */
  const busy = signal("");
  /** The last action's failure: git's words and the fix, until the next action or a close. */
  const problem = signal<Problem | undefined>(undefined);
  let again = false;
  let lastState = "";
  let lastSync = "";
  /** A read of git runs (Refresh shows its ring, a second press does nothing). */
  const reading = signal(false);
  let lastStatus = "";
  /** The button's state in the pane strip (`desk.self.status`), sent only when it changed. The desktop only. */
  const tell = (st: PaneStatus) => {
    const k = JSON.stringify(st);
    if (!desktop || k === lastStatus) return;
    lastStatus = k;
    void desk.self.status(st);
  };

  // A computed, so the app's state pushed again (any tab's status) wakes nothing unless the folder itself changed:
  // read bare, every push re-ran the watch effect, a new watch and a full read each time.
  const cwd = computed(() => focused()?.cwd);
  const changes = (): Changes => {
    const s = state();
    return s?.ok ? s.changes : { staged: [], unstaged: [], branch: "" };
  };

  // One read at a time; changes that arrive meanwhile ask for one more read, not one each, and a caller waits for
  // the read in flight (the folder it asked for is read by that loop). A read is of the folder shown when it ends:
  // one that outlives a folder change writes nothing, and the new folder is read next.
  let inflight: Promise<void> | undefined;
  function refresh(): Promise<void> {
    if (inflight) {
      again = true;
      return inflight;
    }
    reading.set(true);
    tell({ loading: true });
    return (inflight = read().finally(() => {
      inflight = undefined;
      reading.set(false);
      const s = state();
      // Every changed file once, as the dialog counts them; a read that failed says why (git missing, not a repository).
      tell(s?.ok ? { count: mergedChanges(s.changes.staged, s.changes.unstaged).length } : s ? { failed: [...s.why].slice(0, 200).join("") } : null); // the host takes 200 at most
    }));
  }
  async function read() {
    do {
      again = false;
      const dir = cwd();
      if (!dir) return;
      const s = await loadChanges(dir);
      const y = s.ok ? await loadSync(dir, s.changes.branch, s.changes.detached) : undefined;
      if (dir !== cwd()) {
        again = true; // the folder changed while git ran: this answer is the old folder's
        continue;
      }
      const [sk, yk] = [JSON.stringify(s), JSON.stringify(y) ?? ""];
      if (sk !== lastState) state.set(s);
      if (yk !== lastSync) sync.set(y);
      [lastState, lastSync] = [sk, yk];
      await onRead?.(dir);
    } while (again);
  }

  effect(() => {
    const dir = cwd();
    // The last folder's changes are not this folder's: the list is empty until this folder's first read.
    state.set(undefined);
    sync.set(undefined);
    [lastState, lastSync] = ["", ""];
    if (!dir) return;
    let unwatch: Unwatch | undefined;
    let gone = false;
    problem.set(undefined);
    const wake = settle(dir, () => void refresh());
    // Watched only once git read it: a shell in the home folder is no repository, and watching all of it woke this
    // every second for reads that could only fail (most of a core, measured). `r` still reads a folder not watched.
    void refresh().then(() => {
      if (gone || !state()?.ok) return;
      void watch(dir, wake.add).then((r) => {
        if (!r.ok) return; // the panel still reads on r; the refusal shows on the next read if it is git's
        if (gone) r.value();
        else unwatch = r.value;
      });
    });
    cleanup(() => {
      gone = true;
      wake.stop();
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
    void refresh();
    return r.ok;
  }

  /**
   * A delete or a discard, as Files does it: what cannot run is refused before the question, and a trash that could not
   * take the file brings the question again, to do it for good. It acts in the folder it asked about.
   */
  async function ask(
    c: FileChange,
    how: {
      look?: { discard: boolean; head: boolean };
      question: (there: boolean, failed?: Problem) => Question;
      act: (dir: string, forGood: boolean) => Promise<Tried>;
      label: string;
      done: (trashed: boolean) => string;
    },
    show: (q: Question & { run: () => void }) => void,
  ): Promise<void> {
    const dir = cwd();
    if (!dir || busy()) return;
    const seen = await look(dir, c, how.look);
    if (cwd() !== dir) return;
    if (!seen.ok) return problem.set(seen);
    const put = (failed?: Problem) =>
      show({
        ...how.question(seen.there, failed),
        run: () => {
          let untaken: Problem | undefined;
          const act = async () => {
            const r = await how.act(dir, !!failed);
            if (!r.ok && r.retry) untaken = r;
            return r;
          };
          void run(how.label, act, how.done(seen.there && !failed)).then(() => {
            if (!untaken || cwd() !== dir) return;
            problem.set(undefined);
            put(untaken);
          });
        },
      });
    put();
  }

  const pending = () => sync()?.pending ?? "";
  /** Push would need `--set-upstream`: the branch tracks nothing yet. */
  const needsUpstream = () => !changes().detached && !!sync() && !sync()!.upstream;
  const pushNow = (setUpstream = false) => {
    const { branch, detached } = changes();
    return run("Pushing…", (dir) => push(dir, branch, { setUpstream, detached }), `Pushed ${branch}.`);
  };

  /** What to draw until the next read: an action's expected result (`moved`), shown before git answers. */
  const show = (c: Changes) => {
    state.set({ ok: true, changes: c });
    // The next read is compared with this, not the last one git gave: a failed action is put right.
    lastState = "";
  };

  return { state, sync, busy, problem, cwd, changes, refresh, reading, run, ask, pending, needsUpstream, pushNow, show };
}
