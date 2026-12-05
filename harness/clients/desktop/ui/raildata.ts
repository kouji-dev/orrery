// What the rail's rows add to an agent, with no drawing and no imports (node runs it as it is, `raildata.test.ts`):
// the changed lines of its folder (`git diff --shortstat HEAD`, asked at most every 15 s a folder, kept between
// asks), how long it has run, the search's match and the j / k walk.

/** Lines added and removed against HEAD. */
export interface Counts {
  add: number;
  del: number;
}

/** How often one folder's changed lines are asked again, in ms. */
export const EVERY = 15_000;

/** `git diff --shortstat` read: ` 3 files changed, 256 insertions(+), 75 deletions(-)`; empty output is no change. */
export function parseShortstat(out: string): Counts {
  const n = (word: string) => Number(new RegExp(`(\\d+) ${word}`).exec(out)?.[1] ?? 0);
  return { add: n("insertion"), del: n("deletion") };
}

/** `38s`, `21m 24s`, `3h 12m`, `2d 4h`: how long since `start` (ms). */
export function elapsed(start: number, now: number): string {
  const s = Math.floor(Math.max(0, now - start) / 1000);
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m ${s % 60}s`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
  return `${Math.floor(s / 86400)}d ${Math.floor((s % 86400) / 3600)}h`;
}

/** The search holds: empty, or any of the names has it (case aside). */
export const matches = (query: string, ...names: (string | undefined)[]) => {
  const q = query.trim().toLowerCase();
  return !q || names.some((n) => n?.toLowerCase().includes(q));
};

/** The row after (`by` 1) or before (-1) `at` among `keys`, staying at the ends; the first when `at` is not there. */
export function step(keys: string[], at: string | null, by: 1 | -1): string | null {
  if (!keys.length) return null;
  const i = at === null ? -1 : keys.indexOf(at);
  if (i < 0) return keys[by === 1 ? 0 : keys.length - 1];
  return keys[Math.max(0, Math.min(keys.length - 1, i + by))];
}

/** What `orrery.git` answers. */
export interface Ran {
  code: number;
  out: string;
}

/**
 * The changed lines of every folder asked for, each asked again no sooner than `EVERY` after its last answer and
 * never twice at once. A folder that is not a repository (git's exit code is not 0) or that git cannot read has
 * none (`null`). `changed` runs after each answer, so the rail draws again.
 */
export function changedLines(ask: (folder: string) => Promise<Ran>, now: () => number, changed: () => void) {
  const known = new Map<string, { at: number; counts: Counts | null; busy: boolean }>();
  return {
    /** Asks for the folders whose answer is due. */
    want(folders: string[]) {
      for (const f of new Set(folders)) {
        const k = known.get(f);
        if (k && (k.busy || now() - k.at < EVERY)) continue;
        known.set(f, { at: k?.at ?? 0, counts: k?.counts ?? null, busy: true });
        const done = (counts: Counts | null) => {
          known.set(f, { at: now(), counts, busy: false });
          changed();
        };
        ask(f).then(
          (r) => done(r?.code === 0 ? parseShortstat(r.out ?? "") : null),
          () => done(null),
        );
      }
    },
    /** The folder's last counts; null when none is known (yet, or not a repository). */
    get: (folder: string): Counts | null => known.get(folder)?.counts ?? null,
  };
}

export function selfCheck(): Promise<void> {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq(parseShortstat(" 3 files changed, 256 insertions(+), 75 deletions(-)\n"), { add: 256, del: 75 }, "both");
  eq(parseShortstat(" 1 file changed, 1 insertion(+)"), { add: 1, del: 0 }, "one insertion");
  eq(parseShortstat(" 1 file changed, 2 deletions(-)"), { add: 0, del: 2 }, "deletions only");
  eq(parseShortstat(""), { add: 0, del: 0 }, "clean");
  eq([elapsed(0, 38_000), elapsed(0, 1_284_000), elapsed(0, 11_520_000), elapsed(0, 187_200_000), elapsed(5, 0)], ["38s", "21m 24s", "3h 12m", "2d 4h", "0s"], "elapsed");
  eq([matches("", "a"), matches("API", "fix", "api-svc"), matches("zz", "a", undefined)], [true, true, false], "matches");
  eq([step(["a", "b", "c"], "a", 1), step(["a", "b", "c"], "c", 1), step(["a", "b"], "a", -1), step(["a", "b"], null, 1), step(["a", "b"], "x", -1), step([], "a", 1)], ["b", "c", "a", "a", "b", null], "step");

  // The poll: one ask per folder at once, none again before EVERY, then again; not a repository has none.
  let t = 0;
  const asked: string[] = [];
  const answers: Record<string, () => void> = {};
  let redrawn = 0;
  const lines = changedLines(
    (f) =>
      new Promise<Ran>((ok, no) => {
        asked.push(f);
        answers[f] = () => (f === "bad" ? no(new Error("x")) : ok(f === "plain" ? { code: 128, out: "" } : { code: 0, out: " 1 file changed, 4 insertions(+), 2 deletions(-)" }));
      }),
    () => t,
    () => redrawn++,
  );
  lines.want(["repo", "plain", "bad", "repo"]);
  lines.want(["repo"]);
  eq(asked, ["repo", "plain", "bad"], "once each, one at a time");
  Object.values(answers).forEach((a) => a());
  return Promise.resolve()
    .then(() => undefined)
    .then(() => {
      eq([lines.get("repo"), lines.get("plain"), lines.get("bad"), redrawn], [{ add: 4, del: 2 }, null, null, 3], "answers");
      t = EVERY - 1;
      lines.want(["repo"]);
      eq(asked.length, 3, "not before EVERY");
      t = EVERY;
      lines.want(["repo"]);
      eq(asked.slice(3), ["repo"], "again after EVERY");
      eq(lines.get("repo"), { add: 4, del: 2 }, "kept while asked again");
    });
}
