// Create pull request's state, shared by both drawings: what was read (branch, bases, upstream, commits ahead), the
// fields drafted from the commits, the push asked first, and creating. The calls are `./prs`'s.

import { notify } from "@getorrery/app";
import { signal } from "@getorrery/app/ui";
import { commitsAhead, createPr, draftFrom, nothingAhead, prepareCreate, pushBranch, type Commit, type CreateInfo, type Problem } from "./prs";

export type Composer = ReturnType<typeof composer>;

export function composer(cwd: () => string | undefined, created: (url: string) => void) {
  const open = signal(false);
  const info = signal<CreateInfo | undefined>(undefined);
  /** Why it cannot go on (gh, sign-in, branch, base); the form stays for what can be fixed in it. */
  const problem = signal<Problem | undefined>(undefined);
  /** undefined while the commits are read. */
  const ahead = signal<Commit[] | undefined>(undefined);
  const title = signal("");
  const body = signal("");
  const base = signal("");
  const draft = signal(false);
  /** Push is asked first: it is the only step here that changes GitHub before Create. */
  const asking = signal(false);
  /** What runs now, said on the button: `Reading…`, `Pushing…`, `Creating…`. */
  const busy = signal<string | undefined>(undefined);
  let drafted = { title: "", body: "" };

  const readAhead = async (c: string, b: string) => {
    ahead.set(undefined);
    const r = await commitsAhead(c, b);
    if (!r.ok) {
      ahead.set([]);
      return problem.set(r);
    }
    ahead.set(r.commits);
    problem.set(r.commits.length ? undefined : nothingAhead(info()?.branch ?? "The branch", b));
    // Re-draft only what the person has not edited.
    const next = draftFrom(info()?.branch ?? "", r.commits);
    if (title() === drafted.title) title.set(next.title);
    if (body() === drafted.body) body.set(next.body);
    drafted = next;
  };

  return {
    open,
    info,
    problem,
    ahead,
    title,
    body,
    base,
    draft,
    asking,
    busy,
    /** Open the form and read what it needs. */
    async start() {
      const c = cwd();
      if (!c) return;
      open.set(true);
      info.set(undefined);
      problem.set(undefined);
      asking.set(false);
      draft.set(false);
      title.set("");
      body.set("");
      drafted = { title: "", body: "" };
      busy.set("Reading…");
      const r = await prepareCreate(c);
      busy.set(undefined);
      if (!r.ok) return problem.set(r);
      info.set(r.info);
      base.set(r.info.base);
      await readAhead(c, r.info.base);
    },
    close() {
      open.set(false);
      asking.set(false);
    },
    async pick(b: string) {
      const c = cwd();
      if (!c || b === base()) return;
      base.set(b);
      await readAhead(c, b);
    },
    async push() {
      const c = cwd();
      const i = info();
      asking.set(false);
      if (!c || !i) return;
      busy.set("Pushing…");
      const r = await pushBranch(c, i.branch);
      busy.set(undefined);
      if (!r.ok) return problem.set(r);
      info.set({ ...i, upstream: true });
      notify(`${i.branch} is on GitHub now`);
    },
    async create() {
      const c = cwd();
      const i = info();
      if (!c || !i || busy()) return;
      // No upstream: ask to push first, then Create again.
      if (!i.upstream) return asking.set(true);
      busy.set("Creating…");
      const r = await createPr(c, { branch: i.branch, base: base(), title: title(), body: body(), draft: draft(), ahead: ahead()?.length ?? 0 });
      busy.set(undefined);
      if (!r.ok) return problem.set(r);
      open.set(false);
      notify(`Pull request created: ${r.url}`);
      created(r.url);
    },
    /** Create can run: read, a branch, commits ahead, a title. */
    ready: () => !!info() && !busy() && (ahead()?.length ?? 0) > 0 && !!title().trim(),
  };
}
