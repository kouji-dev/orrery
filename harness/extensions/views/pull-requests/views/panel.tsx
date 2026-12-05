// The Pull requests tab: the open pull requests of the agent's repository with their checks and review, and one
// opened with its checks one by one (and their links), its reviewers and its description. ↑/↓ moves, enter opens,
// escape goes back, r reads again, f filters (all, mine, asking my review). c drafts a new one from the agent's
// branch (title and body from its commits, a base, draft or not; a branch not on GitHub is pushed first, after a
// yes). In one opened, o opens it on GitHub, k checks it out (asked first; refused over changes not committed).
// Merge is GitHub's.

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { Button, Check, cleanup, computed, desktop, effect, Field, keymap, Pick, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { checkoutPr, checksText, FILTER_LABEL, FILTERS, GLYPH, loadDetail, loadList, openOnGitHub, type Detail, type Filter, type List, type Pr, type Problem } from "./prs";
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
  const checkingOut = signal(false);
  const failed = signal<Problem | undefined>(undefined);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const form = composer(cwd, () => void load());
  const prs = () => {
    const l = list();
    return l?.ok ? l.prs : [];
  };
  const current = () => {
    const d = detail();
    return d && d !== "loading" && d.ok ? d.pr : undefined;
  };

  const load = async () => {
    const c = cwd();
    if (!c) return;
    list.set(await loadList(c, filter()));
    selected.set(Math.min(selected(), Math.max(0, prs().length - 1)));
  };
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
        k: () => (current() ? checkingOut.set(true) : undefined),
        // y / n answer the question asked: check out, or push.
        y: () => void (checkingOut() ? checkout() : form.asking() ? form.push().then(() => (form.info()?.upstream ? form.create() : undefined)) : undefined),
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
                <Button text="Not now" onPress={() => form.asking.set(false)} />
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
        <Text>{form.asking() ? "y push · n not now" : "escape cancel"}</Text>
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
          <Text>{checkingOut() ? `Check out #${pr.number} here? y check out · n keep` : "o open on GitHub · k check out · escape back · r refresh"}</Text>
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
