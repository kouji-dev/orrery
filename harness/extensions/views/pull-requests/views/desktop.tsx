// The Pull requests tab on the desktop: the open pull requests of the agent's repository, each with its state,
// checks, review and reviewers; a press opens one with its branches, size, checks one by one and description.
// Back (escape) returns to the list. The list is filtered: all, mine, or asking my review (f). New pull request (c)
// drafts one from the agent's branch: title and body from its commits, a base, draft or not; a branch not on GitHub
// is pushed first, after a yes. An opened one goes to GitHub (o) or is checked out (k): in a new worktree beside the
// main one by default, with New agent there; "here" switches the session's own folder, asked again while an agent
// runs in it, and is refused over changes not committed. Merge is GitHub's. The list reads again when a branch moves, and every 30 s while a check
// runs and the view is shown. A check's link opens its page beside the session. Same reads and keys as the
// terminal's (`./prs`, `./compose`).

import { desk, followed, GIT_REFS, live, notify, sessionLabel } from "@getorrery/app";
import { Badge, Button, Check, cleanup, computed, ds, effect, Empty, Field, focusRing, Icon, IconButton, keymap, Loading, Markdown, Modal, Muted, Notice, palette, Pick, Scroll, signal, Text, type Tint, Toggle, tone, View, ViewBar } from "@getorrery/app/ui";
import { agentsIn, CHECK_POLL_MS, checkoutPr, checkoutPrInWorktree, checksText, FILTER_LABEL, FILTERS, GLYPH, loadDetail, loadList, openCheck, openOnGitHub, pending, type CheckState, type Detail, type Filter, type List, type Pr, type PrDetail, type Problem } from "./prs";
import { composer } from "./compose";


const CHECK_TINT: Record<CheckState, Tint> = { pass: "ok", fail: "er", pending: "at", skipped: "d" };
/** The checks' sum as one badge's tint: failing, running, passed, or none. */
const checksTint = (pr: Pr): Tint => (pr.checks.some((c) => c.state === "fail") ? "er" : pr.checks.some((c) => c.state === "pending") ? "at" : pr.checks.some((c) => c.state === "pass") ? "ok" : "d");
const reviewTint = (r: string): Tint => (r === "approved" ? "ok" : r === "changes requested" ? "er" : "d");
const stateTint = (s: string): Tint => (s === "merged" ? "ac" : s === "closed" ? "er" : "ok");

export default function DesktopPullRequests() {
  const list = signal<List | undefined>(undefined);
  const detail = signal<Detail | "loading" | undefined>(undefined);
  const selected = signal(0);
  const filter = signal<Filter>("all");
  /** Check out's question: the pull request, and `here` once "Check out here" asks again over a running agent. */
  const checkingOut = signal<{ n: number; branch: string; here?: boolean } | undefined>(undefined);
  const failed = signal<Problem | undefined>(undefined);
  const cwd = computed(() => followed()?.cwd);
  const form = composer(cwd, () => void load());
  const prs = () => {
    const l = list();
    return l?.ok ? l.prs : [];
  };

  // `gh pr list` for the folder and the filter asked, again when a branch moves (a push, a checkout); an answer for
  // another folder or filter is dropped.
  const follow = live(
    cwd,
    async (dir) => {
      const f = filter();
      return { f, l: await loadList(dir, f) };
    },
    ({ f, l }) => {
      if (f !== filter()) return;
      list.set(l);
      selected.set(Math.min(selected(), Math.max(0, prs().length - 1)));
    },
    GIT_REFS,
  );
  const load = follow.now;
  cleanup(follow.stop);
  /** Opens the pull request at `i`; `quiet` reads it again in place (no loading state), and only while it is still open. */
  const open = async (i = selected(), quiet = false) => {
    const c = cwd();
    const pr = prs()[i];
    if (!c || !pr) return;
    selected.set(i);
    if (!quiet) detail.set("loading");
    const d = await loadDetail(c, pr.number);
    if (!quiet || current()?.number === pr.number) detail.set(d);
  };

  const setFilter = (f: Filter) => {
    if (f === filter()) return;
    filter.set(f);
    list.set(undefined);
    void load();
  };
  const current = () => {
    const d = detail();
    return d && d !== "loading" && d.ok ? d.pr : undefined;
  };
  const web = async (n: number) => {
    const c = cwd();
    if (!c) return;
    const r = await openOnGitHub(c, n);
    failed.set(r.ok ? undefined : r);
  };
  const checkout = async () => {
    const c = cwd();
    const n = checkingOut()?.n;
    checkingOut.set(undefined);
    if (!c || n === undefined) return;
    const r = await checkoutPr(c, n);
    failed.set(r.ok ? undefined : r);
    if (r.ok) notify(`#${n} checked out in ${c}`);
  };
  /** "Check out here": asked again while an agent runs in the folder, else at once. */
  const here = () => {
    const q = checkingOut();
    const c = cwd();
    if (!q || !c) return;
    if (!q.here && agentsIn(c).length) checkingOut.set({ ...q, here: true });
    else void checkout();
  };
  const inWorktree = async () => {
    const c = cwd();
    const q = checkingOut();
    checkingOut.set(undefined);
    if (!c || !q) return;
    const r = await checkoutPrInWorktree(c, q.n, q.branch);
    failed.set(r.ok ? undefined : r);
    if (r.ok) notify(r.agent ? `#${q.n} checked out in ${r.path}: start its agent in New session.` : `#${q.n} checked out in ${r.path}.`);
  };
  const check = async (url: string) => {
    const r = await openCheck(url);
    if (typeof r === "object") failed.set(r);
    else if (r === "copied") notify("The check's page did not open: its address is on the clipboard.");
  };

  effect(() => {
    cwd();
    detail.set(undefined);
  });
  // Read and watched only while shown: hidden, nothing runs, and the view reads once when it is shown again.
  effect(() => follow.sync(cwd(), desk.self.shown()));
  // Checks have no event this side hears: read again while one runs and the view is shown, the open one or the list.
  effect(() => {
    const open1 = current();
    if (!desk.self.shown() || !(open1 ? pending([open1]) : !detail() && pending(prs()))) return;
    const t = setTimeout(() => void (open1 ? open(selected(), true) : load()), CHECK_POLL_MS);
    cleanup(() => clearTimeout(t));
  });
  cleanup(
    keymap.bind(
      {
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(prs().length - 1, i + 1)),
        enter: () => void open(),
        escape: () => {
          if (form.open() || checkingOut() !== undefined) return;
          failed.set(undefined);
          detail.set(undefined);
        },
        r: () => void (detail() ? open() : load()),
        f: () => setFilter(FILTERS[(FILTERS.indexOf(filter()) + 1) % FILTERS.length]),
        c: () => void form.start(),
        o: () => {
          const pr = current();
          if (pr) void web(pr.number);
        },
        k: () => {
          const pr = current();
          if (pr) checkingOut.set({ n: pr.number, branch: pr.branch });
        },
      },
      { when: "notEditing" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <ViewBar style={{ paddingLeft: detail() ? 4 : 12 }}>
        {detail() ? <IconButton icon="arrow-left" size="sm" title="Back to the list (escape)" onPress={() => detail.set(undefined)} /> : <Icon name="git-pull-request" size={14} color={palette.d} />}
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>
          {detail() ? "Pull request" : list()?.ok ? `Open pull requests · ${prs().length}` : "Pull requests"}
        </Text>
        <Muted numberOfLines={1} style={{ flexShrink: 1000, minWidth: 0, fontSize: 12 }}>{sessionLabel()}</Muted>
        {detail() ? null : <Button size="sm" icon="plus" text="New" onPress={() => void form.start()} />}
        <IconButton icon="refresh" size="sm" title="Read again (r)" onPress={() => void (detail() ? open() : load())} />
      </ViewBar>
      {detail() ? null : (
        <View style={{ flexDirection: "row", flexWrap: "wrap", paddingHorizontal: 10, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Toggle options={FILTERS.map((f) => FILTER_LABEL[f])} value={FILTER_LABEL[filter()]} onChange={(v) => setFilter(FILTERS.find((f) => FILTER_LABEL[f] === v) ?? "all")} />
        </View>
      )}
      {failed() ? (
        <View style={{ padding: 8 }}>
          <Notice kind="er" text={`${failed()!.why} ${failed()!.fix}`} />
        </View>
      ) : null}
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
      {form.open() ? (form.asking() ? pushModal() : createModal()) : null}
      {checkingOut() ? checkoutModal() : null}
    </View>
  );

  /** Check out: in a new worktree (the default), or here; "here" over a running agent asks once more, naming it. */
  function checkoutModal() {
    const q = checkingOut()!;
    const close = () => checkingOut.set(undefined);
    const who = agentsIn(cwd() ?? "").map((a) => a.name).join(", ");
    if (q.here)
      return (
        <Modal
          title={`Check out #${q.n} here?`}
          size="sm"
          onClose={close}
          footer={[<Button kind="ghost" text="Cancel" onPress={close} />, <Button kind="danger" icon="branch" text="Check out here" onPress={() => void checkout()} />]}
        >
          <Notice kind="at" text={`${who} works in ${cwd()}: its files become #${q.n}'s while it runs. A folder with changes not committed is refused.`} />
        </Modal>
      );
    return (
      <Modal
        title={`Check out #${q.n}`}
        size="sm"
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button kind="ghost" text="Check out here" onPress={here} />,
          <Button kind="primary" icon="branch" text="Check out in a new worktree" onPress={() => void inWorktree()} />,
        ]}
      >
        <Text style={{ fontSize: 14, color: palette.d2 }}>{`A new worktree beside the main checkout gets ${q.branch || `#${q.n}`}, and New session opens there: ${cwd()} stays as it is. Check out here switches this folder instead.`}</Text>
      </Modal>
    );
  }

  /** Create pull request: what was read, the fields, and Create; why it cannot, with what to do. */
  function createModal() {
    const i = form.info();
    const n = form.ahead()?.length;
    return (
      <Modal
        title={i ? `Pull request for ${i.branch}` : "New pull request"}
        size="md"
        onClose={form.close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={form.close} />,
          <Button kind="primary" icon="git-pull-request" text={form.busy() ?? (i && !i.upstream ? "Push and create…" : "Create pull request")} disabled={!form.ready()} onPress={() => void form.create()} />,
        ]}
      >
        {form.problem() ? <Notice kind="er" text={`${form.problem()!.why} ${form.problem()!.fix}`} /> : null}
        {!i ? (form.busy() ? <Loading text="Reading the branch…" rows={3} /> : null) : (
          <View style={{ flexDirection: "column", gap: 12 }}>
            <View style={{ flexDirection: "row", alignItems: "flex-end", flexWrap: "wrap", gap: 10 }}>
              <View style={{ flexDirection: "column", gap: 6 }}>
                <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.4, color: palette.d }}>INTO</Text>
                <Pick options={i.bases} value={form.base()} onChange={(b) => void form.pick(b)} width={22} />
              </View>
              <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d, paddingBottom: 6 }}>
                {n === undefined ? "reading commits…" : `← ${i.branch} · ${n} commit${n === 1 ? "" : "s"}`}
              </Text>
            </View>
            {!i.upstream ? <Notice kind="at" text={`${i.branch} is not on GitHub yet: Create pushes it first, after you say yes.`} /> : null}
            <Field label="Title" value={form.title()} onChange={({ value }: { value: string }) => form.title.set(value)} placeholder="What it changes" />
            <Field label="Description" value={form.body()} onChange={({ value }: { value: string }) => form.body.set(value)} multiline style={{ height: 120 }} placeholder="Why, and how to check it" />
            <Check checked={form.draft()} label="Create as a draft" onChange={(v) => form.draft.set(v)} />
          </View>
        )}
      </Modal>
    );
  }

  function pushModal() {
    const b = form.info()?.branch ?? "";
    return (
      <Modal
        title={`Push ${b}`}
        size="sm"
        onClose={() => form.asking.set(false)}
        footer={[<Button kind="ghost" text="Cancel" onPress={() => form.asking.set(false)} />, <Button kind="primary" icon="push" text={form.busy() ?? "Push"} disabled={!!form.busy()} onPress={() => void form.push().then(() => (form.info()?.upstream ? form.create() : undefined))} />]}
      >
        <Text style={{ fontSize: 14, color: palette.d2 }}>{`${b} is not on GitHub yet. Push it to origin and track it (git push --set-upstream origin ${b}), then create the pull request?`}</Text>
      </Modal>
    );
  }

  function problem(why: string, fix: string, again: () => void) {
    return <Empty tone="error" text={why} body={fix} action={<Button text="Try again" icon="refresh" onPress={again} />} />;
  }

  function body() {
    if (!cwd()) return <Empty icon="git-pull-request" text="No session open" body="Open a session in a clone of a GitHub repository to see its pull requests." />;
    const d = detail();
    if (d === "loading") return <View style={{ padding: 12 }}><Loading text="Reading the pull request…" rows={4} /></View>;
    if (d && !d.ok) return problem(d.why, `${d.fix} Escape goes back.`, () => void open());
    if (d) return full(d.pr);
    const l = list();
    if (!l) return <View style={{ padding: 12 }}><Loading text="Reading pull requests…" rows={4} /></View>;
    if (!l.ok) return problem(l.why, l.fix, () => void load());
    if (!l.prs.length)
      return (
        <Empty
          icon="git-pull-request"
          text={filter() === "mine" ? "No open pull requests of yours" : filter() === "review" ? "No review asked of you" : "No open pull requests"}
          body="Pull requests opened on GitHub for this repository show here. Press r to read again."
          action={<Button kind="primary" icon="plus" text="New pull request" onPress={() => void form.start()} />}
        />
      );
    return (
      <View style={{ flexDirection: "column" }}>
        <Each of={l.prs} key={(p: Pr) => p.number}>
          {(p: () => Pr, i: () => number) => row(p(), i())}
        </Each>
      </View>
    );
  }

  function row(pr: Pr, i: number) {
    const sel = i === selected();
    return (
      <View
        onPress={() => void open(i)}
        focusVisibleStyle={focusRing()}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          gap: 10,
          paddingVertical: 8,
          paddingLeft: 10,
          paddingRight: 12,
          borderLeftWidth: 2,
          borderLeftColor: sel ? palette.pri : "transparent",
          borderBottomWidth: 1,
          borderBottomColor: ds.hair,
          backgroundColor: sel ? palette.sel : "transparent",
          cursor: "pointer",
        }}
      >
        <View style={{ paddingTop: 2 }}>
          <Icon name="git-pull-request" size={14} color={pr.draft ? palette.dd : palette.ok} />
        </View>
        <View style={{ flexDirection: "column", flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 4 }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 20, overflow: "hidden" }}>
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 14, fontWeight: "500", color: sel ? palette.ink : palette.d2 }}>
              {pr.title.replace(/ /g, " ")}
            </Text>
            <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`#${pr.number}`}</Text>
          </View>
          <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 }}>
            {pr.draft ? <Badge text="draft" tint="d" /> : null}
            <Badge text={checksText(pr.checks)} tint={checksTint(pr)} />
            {pr.review ? <Badge text={pr.review} tint={reviewTint(pr.review)} /> : null}
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{`${pr.branch} · ${pr.author}`}</Text>
          </View>
          {pr.reviewers.length ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{`Review asked of ${pr.reviewers.join(", ")}`}</Text> : null}
        </View>
      </View>
    );
  }

  function full(pr: PrDetail) {
    return (
      <View style={{ flexDirection: "column", gap: 14, padding: 16 }}>
        <View style={{ flexDirection: "column", gap: 8 }}>
          <Text style={{ fontSize: 18, fontWeight: "600", color: palette.ink }}>
            {pr.title}
            <Text style={{ fontWeight: "400", color: palette.d }}>{`  #${pr.number}`}</Text>
          </Text>
          <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 }}>
            <Badge text={pr.state || "open"} tint={stateTint(pr.state)} />
            {pr.draft ? <Badge text="draft" tint="d" /> : null}
            {pr.review ? <Badge text={pr.review} tint={reviewTint(pr.review)} /> : null}
            <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`${pr.branch} → ${pr.base}`}</Text>
            <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ok }}>{`+${pr.added}`}</Text>
            <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.er }}>{`−${pr.deleted}`}</Text>
            <Text style={{ fontSize: 12, color: palette.d }}>{`by ${pr.author}`}</Text>
          </View>
          {pr.reviewers.length ? <Text style={{ fontSize: 12, color: palette.d }}>{`Review asked of ${pr.reviewers.join(", ")}`}</Text> : null}
          {pr.url ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{pr.url}</Text> : null}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
            <Button size="sm" icon="external" text="Open on GitHub" onPress={() => void web(pr.number)} />
            <Button size="sm" kind="ghost" icon="branch" text="Check out…" onPress={() => checkingOut.set({ n: pr.number, branch: pr.branch })} />
          </View>
        </View>
        <View style={{ flexDirection: "column", borderWidth: 1, borderColor: ds.hair, borderRadius: 8, overflow: "hidden" }}>
          <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 8, paddingHorizontal: 12, backgroundColor: palette.bar, borderBottomWidth: pr.checks.length ? 1 : 0, borderColor: ds.hair }}>
            <Text style={{ flexGrow: 1, fontSize: 12, fontWeight: "600", color: palette.d }}>Checks</Text>
            <Badge text={checksText(pr.checks)} tint={checksTint(pr)} />
          </View>
          {pr.checks.map((c) => (
            <View style={{ flexDirection: "row", alignItems: "center", height: 26, gap: 8, paddingHorizontal: 12 }}>
              <Text style={{ width: 14, textAlign: "center", color: tone(CHECK_TINT[c.state]) }}>{GLYPH[c.state]}</Text>
              <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, color: palette.d2 }}>{c.name}</Text>
              <Text style={{ fontSize: 12, color: palette.d }}>{c.state}</Text>
              {c.url ? <IconButton icon="external" size="sm" title={`Open its page: ${c.url}`} onPress={() => void check(c.url!)} /> : null}
            </View>
          ))}
        </View>
        <View style={{ flexDirection: "column", gap: 6 }}>
          <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d }}>Description</Text>
          <View style={{ padding: 12, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
            {pr.body.trim() ? <Markdown markdown={pr.body} selectable /> : <Text style={{ fontSize: 13, color: palette.d }}>No description.</Text>}
          </View>
        </View>
      </View>
    );
  }
}
