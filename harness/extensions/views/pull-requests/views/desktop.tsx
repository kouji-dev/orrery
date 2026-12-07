// The Pull requests tab on the desktop: the open pull requests of the agent's repository, each with its state,
// checks, review and reviewers; a press opens one with its branches, size, checks one by one and description.
// Back (escape) returns to the list. The list is filtered: all, mine, or asking my review (f). New pull request (c)
// drafts one from the agent's branch: title and body from its commits, a base, draft or not; a branch not on GitHub
// is pushed first, after a yes. An opened one goes to GitHub (o) or is checked out (k, asked first; refused over
// changes not committed). Merge is GitHub's. Same reads and keys as the terminal's (`./prs`, `./compose`).

import { agents, focused, notify, run, type Agent } from "@getorrery/app";
import { Badge, Button, Check, cleanup, computed, ds, effect, Empty, Field, Icon, IconButton, keymap, Loading, Modal, Notice, palette, Pick, Scroll, signal, Text, type Tint, Toggle, tone, View } from "@getorrery/app/ui";
import { checkoutPr, checksText, FILTER_LABEL, FILTERS, GLYPH, loadDetail, loadList, openOnGitHub, type CheckState, type Detail, type Filter, type List, type Pr, type PrDetail, type Problem } from "./prs";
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
  /** Check out's question, by the pull request's number. */
  const checkingOut = signal<number | undefined>(undefined);
  const failed = signal<Problem | undefined>(undefined);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const form = composer(cwd, () => void load());
  const prs = () => {
    const l = list();
    return l?.ok ? l.prs : [];
  };

  const load = async () => {
    const c = cwd();
    if (!c) return;
    list.set(await loadList(c, filter()));
    selected.set(Math.min(selected(), Math.max(0, prs().length - 1)));
  };
  const open = async (i = selected()) => {
    const c = cwd();
    const pr = prs()[i];
    if (!c || !pr) return;
    selected.set(i);
    detail.set("loading");
    detail.set(await loadDetail(c, pr.number));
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
    const n = checkingOut();
    checkingOut.set(undefined);
    if (!c || n === undefined) return;
    const r = await checkoutPr(c, n);
    failed.set(r.ok ? undefined : r);
    if (r.ok) notify(`#${n} checked out in ${c}`);
  };
  const copy = async (url: string) => {
    const r = await run("clipboard", [url]);
    notify(r.ok ? "Link copied" : `Not copied: ${url}`);
  };

  effect(() => {
    cwd();
    detail.set(undefined);
    void load();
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
          if (pr) checkingOut.set(pr.number);
        },
      },
      { when: "notEditing" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingLeft: detail() ? 4 : 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        {detail() ? <IconButton icon="arrow-left" size={24} title="Back to the list (escape)" onPress={() => detail.set(undefined)} /> : <Icon name="git-pull-request" size={14} color={palette.d} />}
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>
          {detail() ? "Pull request" : list()?.ok ? `Open pull requests · ${prs().length}` : "Pull requests"}
        </Text>
        {detail() ? null : <Button size="sm" icon="plus" text="New" onPress={() => void form.start()} />}
        <IconButton icon="refresh" size={24} title="Read again (r)" onPress={() => void (detail() ? open() : load())} />
      </View>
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
      {checkingOut() !== undefined ? (
        <Modal
          title={`Check out #${checkingOut()}`}
          width={420}
          onClose={() => checkingOut.set(undefined)}
          footer={[<Button kind="ghost" text="Keep" onPress={() => checkingOut.set(undefined)} />, <Button kind="primary" icon="branch" text="Check out" onPress={() => void checkout()} />]}
        >
          <Text style={{ fontSize: 14, color: palette.d2 }}>{`gh switches ${cwd()} to the pull request's branch. The agent working there sees the new files. A folder with changes not committed is refused.`}</Text>
        </Modal>
      ) : null}
    </View>
  );

  /** Create pull request: what was read, the fields, and Create; why it cannot, with what to do. */
  function createModal() {
    const i = form.info();
    const n = form.ahead()?.length;
    return (
      <Modal
        title={i ? `Pull request for ${i.branch}` : "New pull request"}
        width={560}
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
        width={420}
        onClose={() => form.asking.set(false)}
        footer={[<Button kind="ghost" text="Not now" onPress={() => form.asking.set(false)} />, <Button kind="primary" icon="push" text={form.busy() ?? "Push"} disabled={!!form.busy()} onPress={() => void form.push().then(() => (form.info()?.upstream ? form.create() : undefined))} />]}
      >
        <Text style={{ fontSize: 14, color: palette.d2 }}>{`${b} is not on GitHub yet. Push it to origin and track it (git push --set-upstream origin ${b}), then create the pull request?`}</Text>
      </Modal>
    );
  }

  function problem(why: string, fix: string, again: () => void) {
    return <Empty icon="warning" text={why} body={fix} action={<Button text="Read again" icon="refresh" onPress={again} />} />;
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
            <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 12, color: palette.dd }}>{`#${pr.number}`}</Text>
          </View>
          <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 }}>
            {pr.draft ? <Badge text="draft" tint="d" /> : null}
            <Badge text={checksText(pr.checks)} tint={checksTint(pr)} />
            {pr.review ? <Badge text={pr.review} tint={reviewTint(pr.review)} /> : null}
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{`${pr.branch} · ${pr.author}`}</Text>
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
            <Text style={{ fontWeight: "400", color: palette.dd }}>{`  #${pr.number}`}</Text>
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
          {pr.url ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{pr.url}</Text> : null}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
            <Button size="sm" icon="external" text="Open on GitHub" onPress={() => void web(pr.number)} />
            <Button size="sm" kind="ghost" icon="branch" text="Check out" onPress={() => checkingOut.set(pr.number)} />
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
              <Text style={{ fontSize: 12, color: palette.dd }}>{c.state}</Text>
              {c.url ? <IconButton icon="link" size={22} title={`Copy the link: ${c.url}`} onPress={() => void copy(c.url!)} /> : null}
            </View>
          ))}
        </View>
        <View style={{ flexDirection: "column", gap: 6 }}>
          <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d }}>Description</Text>
          <View style={{ padding: 12, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
            <Text style={{ fontSize: 13, color: pr.body.trim() ? palette.d2 : palette.dd }}>{pr.body.trim() || "No description."}</Text>
          </View>
        </View>
      </View>
    );
  }
}
