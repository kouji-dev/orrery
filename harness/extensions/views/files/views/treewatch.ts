// What the tree does with its folder's watch, apart from drawing: how often a change reads git status again, and
// which changes read none.

import { gitPath, type GitStatus } from "./files";

/** A change reads git status again at most once a second, however long the changes keep coming (a build). */
export const STATUS_EVERY = 1000;

/**
 * `poke()` on each change: `run` at once when the last run is `ms` old, else once when it is; pokes meanwhile are
 * that one run, so the last change is always read. `stop()` drops a run that waits.
 */
export function paced(run: () => void, ms = STATUS_EVERY) {
  let last = -Infinity;
  let timer: ReturnType<typeof setTimeout> | undefined;
  return {
    poke() {
      if (timer !== undefined) return;
      timer = setTimeout(() => {
        timer = undefined;
        last = Date.now();
        run();
      }, Math.max(0, last + ms - Date.now()));
    },
    stop() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
    },
  };
}

/** `path` is inside a folder the last status read shows as ignored: a change there changes no mark. */
export function inIgnoredFolder(path: string, root: string, s: GitStatus): boolean {
  const rel = gitPath(root, path).replace(/\/+$/, "");
  for (let j = rel.lastIndexOf("/"); j > 0; j = rel.lastIndexOf("/", j - 1)) if (s.ignored.has(rel.slice(0, j))) return true;
  return false;
}
