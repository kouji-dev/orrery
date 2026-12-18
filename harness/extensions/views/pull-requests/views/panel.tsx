// The Pull requests tab: the open pull requests of the agent's repository with their checks and review, and one
// opened with its checks one by one (and their links), its reviewers and its description. ↑/↓ moves, enter opens,
// escape goes back, r reads again, f filters (all, mine, asking my review). c drafts a new one from the agent's
// branch (title and body from its commits, a base, draft or not; a branch not on GitHub is pushed first, after a
// yes). In one opened, o opens it on GitHub, k checks it out: w in a new worktree (New agent opens there), y here
// (asked again while an agent runs in the folder; refused over changes not committed). Merge is GitHub's. The list
// reads again when a branch moves (`live`, as the desktop's); r reads at once.

import { desk, followed, GIT_REFS, live, notify } from "@getorrery/app";
import { Button, Check, cleanup, computed, desktop, effect, Field, keymap, Pick, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { agentsIn, checkoutPr, checkoutPrInWorktree, checksText, FILTER_LABEL, FILTERS, GLYPH, loadDetail, loadList, openOnGitHub, type Detail, type Filter, type List, type Pr, type Problem } from "./prs";
import { composer } from "./compose";
import DesktopPullRequests from "./desktop";

function Problem(p: { why: string; fix: string }) {
  return (
    <View>
      <Text>{p.why}</Text>
      <Text>{p.fix}</Text>
    </View>
  );
}

function Row(p: { pr: Pr; selected: boolean }) {
  const pr = p.pr;
  const tags = [pr.draft ? "draft" : "", pr.review].filter(Boolean).join(" · ");
  return (
    <View style={{ flexDirection: "column" }}>
      <Text>{`${p.selected ? "›" : " "} #${pr.number} ${pr.title}`}</Text>
      <Text>{`   ${checksText(pr.checks)} · ${pr.branch}${tags ? ` · ${tags}` : ""}`}</Text>
    </View>
  );
}

export default function PullRequests() {
  if (desktop) return <DesktopPullRequests />;
  const list = signal<List | undefined>(undefined);
  const detail = signal<Detail | "loading" | undefined>(undefined);
  const selected = signal(0);
  const filter = signal<Filter>("all");
  /** Check out's question: which way ("ask"), or "here" asked again over a running agent. */
  const checkingOut = signal<false | "ask" | "here">(false);
  const failed = signal<Problem | undefined>(undefined);
  const cwd = computed(() => followed()?.cwd);
  const form = composer(cwd, () => void load());
  const prs = () => {
    const l = list();
    return l?.ok ? l.prs : [];
  };
  const current = () => {
    const d = detail();
    return d && d !== "loading" && d.ok ? d.pr : undefined;
  };

  // `gh pr list` for the folder and the filter asked, again when a branch moves; an answer for another filter is dropped.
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
  const open = async () => {
    const c = cwd();
    const pr = prs()[selected()];
    if (!c || !pr) return;
    detail.set("loading");
    detail.set(await loadDetail(c, pr.number));
  };
  const web = async () => {
    const c = cwd();
    const pr = current();
    if (!c || !pr) return;
    const r = await openOnGitHub(c, pr.number);
    failed.set(r.ok ? undefined : r);
  };
  const checkout = async () => {
    const c = cwd();
    const pr = current();
    checkingOut.set(false);
    if (!c || !pr) return;
    const r = await checkoutPr(c, pr.number);
    failed.set(r.ok ? undefined : r);
    if (r.ok) notify(`#${pr.number} checked out`);
  };
  const here = () => {
    const c = cwd();
    if (checkingOut() === "ask" && c && agentsIn(c).length) checkingOut.set("here");
    else void checkout();
  };
  const inWorktree = async () => {
    const c = cwd();
    const pr = current();
    checkingOut.set(false);
    if (!c || !pr) return;
    const r = await checkoutPrInWorktree(c, pr.number, pr.branch);
    failed.set(r.ok ? undefined : r);
    if (r.ok) notify(`#${pr.number} checked out in ${r.path}`);
  };

  effect(() => {
    cwd();
    detail.set(undefined);
  });
  effect(() => follow.sync(cwd(), desk.self.shown()));
  cleanup(
    keymap.bind(
      {
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(prs().length - 1, i + 1)),
        enter: () => void (form.open() || detail() ? undefined : open()),
        r: () => void (detail() ? open() : load()),
        f: () => {
          if (detail() || form.open()) return;
          filter.set(FILTERS[(FILTERS.indexOf(filter()) + 1) % FILTERS.length]);
          list.set(undefined);
          void load();
        },
        c: () => void (form.open() ? undefined : form.start()),
        o: () => void web(),
        k: () => (current() ? checkingOut.set("ask") : undefined),
        w: () => void (checkingOut() === "ask" ? inWorktree() : undefined),
        // y / n answer the question asked: check out here, or push.
        y: () => void (checkingOut() ? here() : form.asking() ? form.push().then(() => (form.info()?.upstream ? form.create() : undefined)) : undefined),
        n: () => (checkingOut() ? checkingOut.set(false) : form.asking.set(false)),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        if (checkingOut()) return checkingOut.set(false);
        if (form.asking()) return form.asking.set(false);
        if (form.open()) return form.close();
        failed.set(undefined);
        detail.set(undefined);
      },
      { when: "always" },
    ),
  );

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  /** New pull request: the base, the commits, the fields; its question or its problem under them. */
  function compose() {
    const i = form.info();
    const n = form.ahead()?.length;
    return (
      <View style={{ flexDirection: "column" }}>
        <Text>{i ? `New pull request from ${i.branch}` : "New pull request"}</Text>
        {form.problem() ? <Problem why={`✗ ${form.problem()!.why}`} fix={form.problem()!.fix} /> : null}
        {!i ? (
          <Text>{form.busy() ? "Reading the branch…" : "escape back"}</Text>
        ) : (
          <View style={{ flexDirection: "column" }}>
            <View style={{ flexDirection: "row" }}>
              <Text>{"into "}</Text>
              <Pick options={i.bases} value={form.base()} onChange={(b) => void form.pick(b)} />
              <Text>{n === undefined ? " · reading commits…" : ` · ${n} commit${n === 1 ? "" : "s"} ahead`}</Text>
            </View>
            {!i.upstream ? <Text>{`${i.branch} is not on GitHub yet: Create pushes it first, after a yes.`}</Text> : null}
            <Field label="Title" value={form.title()} onChange={({ value }: { value: string }) => form.title.set(value)} placeholder="What it changes" autoFocus />
            <Field label="Description" value={form.body()} onChange={({ value }: { value: string }) => form.body.set(value)} multiline style={{ height: 4 }} />
            <Check checked={form.draft()} label="Create as a draft" onChange={(v) => form.draft.set(v)} />
            {form.asking() ? (
              <View style={{ flexDirection: "row" }}>
                <Text>{`Push ${i.branch} to origin first? `}</Text>
                <Button kind="primary" text="Push" onPress={() => void form.push().then(() => (form.info()?.upstream ? form.create() : undefined))} />
                <Text> </Text>
                <Button text="Cancel" onPress={() => form.asking.set(false)} />
              </View>
            ) : (
              <View style={{ flexDirection: "row" }}>
                <Button kind="primary" text={form.busy() ?? "Create"} disabled={!form.ready()} onPress={() => void form.create()} />
                <Text> </Text>
                <Button text="Cancel" onPress={form.close} />
              </View>
            )}
          </View>
        )}
        <Text>{form.asking() ? "y push · n or esc cancel" : "escape cancel"}</Text>
      </View>
    );
  }

  function body() {
    if (!cwd()) return <Text>Open an agent to see its repository's pull requests.</Text>;
    if (form.open()) return compose();
    const d = detail();
    if (d === "loading") return <Text>Reading the pull request…</Text>;
    if (d && !d.ok) return <Problem why={d.why} fix={`${d.fix} Escape goes back.`} />;
    if (d) {
      const pr = d.pr;
      return (
        <View style={{ flexDirection: "column" }}>
          <Text>{`#${pr.number} ${pr.title}`}</Text>
          <Text>{`${pr.state}${pr.draft ? " · draft" : ""} · ${pr.branch} → ${pr.base} · ${pr.author}`}</Text>
          <Text>{`+${pr.added} −${pr.deleted}${pr.review ? ` · ${pr.review}` : ""}`}</Text>
          {pr.reviewers.length ? <Text>{`Review asked of ${pr.reviewers.join(", ")}`}</Text> : null}
          <Text>{pr.url}</Text>
          <Text>{`Checks: ${checksText(pr.checks)}`}</Text>
          <Each of={pr.checks} key="index">
            {(c) => <Text>{`  ${GLYPH[c().state]} ${c().state} ${c().name}${c().url ? ` ${c().url}` : ""}`}</Text>}
          </Each>
          <Text> </Text>
          <Text>{pr.body.trim() || "No description."}</Text>
          {failed() ? <Text>{`✗ ${failed()!.why} ${failed()!.fix}`}</Text> : null}
          <Text>
            {checkingOut() === "here"
              ? `${agentsIn(cwd() ?? "").map((a) => a.name).join(", ")} works in this folder: its files change. y check out here anyway · n or esc cancel`
              : checkingOut()
                ? `Check out #${pr.number}: w in a new worktree · y here · n or esc cancel`
                : "o open on GitHub · k check out · escape back · r refresh"}
          </Text>
        </View>
      );
    }
    const l = list();
    const head = <Text>{`${FILTERS.map((f) => (f === filter() ? `[${FILTER_LABEL[f]}]` : FILTER_LABEL[f])).join(" ")}`}</Text>;
    if (!l) return <View style={{ flexDirection: "column" }}>{head}<Text>Reading pull requests…</Text></View>;
    if (!l.ok) return <Problem why={l.why} fix={l.fix} />;
    if (l.prs.length === 0)
      return (
        <View style={{ flexDirection: "column" }}>
          {head}
          <Text>{filter() === "mine" ? "No open pull requests of yours." : filter() === "review" ? "No review asked of you." : "No open pull requests in this repository."}</Text>
          <Text>c new pull request · f filter · r refresh</Text>
        </View>
      );
    return (
      <View style={{ flexDirection: "column", gap: 1 }}>
        {head}
        <Each of={l.prs} key={(p) => p.number}>
          {(p, i) => <Row pr={p()} selected={i() === selected()} />}
        </Each>
        <Text>↑↓ move · enter open · c new · f filter · r refresh</Text>
      </View>
    );
  }
}
