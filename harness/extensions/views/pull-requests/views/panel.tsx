// The Pull requests tab: the open pull requests of the agent's repository with their checks and review, and one
// opened with its checks one by one and its description. ↑/↓ moves, enter opens, escape goes back, r reads again.

import { agents, focused, type Agent } from "@getorrery/app";
import { cleanup, computed, effect, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { checksText, GLYPH, loadDetail, loadList, type Detail, type List, type Pr } from "./prs";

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
  const list = signal<List | undefined>(undefined);
  const detail = signal<Detail | "loading" | undefined>(undefined);
  const selected = signal(0);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const prs = () => {
    const l = list();
    return l?.ok ? l.prs : [];
  };

  const load = async () => {
    const c = cwd();
    if (!c) return;
    list.set(await loadList(c));
    selected.set(Math.min(selected(), Math.max(0, prs().length - 1)));
  };
  const open = async () => {
    const c = cwd();
    const pr = prs()[selected()];
    if (!c || !pr) return;
    detail.set("loading");
    detail.set(await loadDetail(c, pr.number));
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
        escape: () => detail.set(undefined),
        r: () => void (detail() ? open() : load()),
      },
      { when: "notEditing" },
    ),
  );

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function body() {
    if (!cwd()) return <Text>Open an agent to see its repository's pull requests.</Text>;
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
          <Text>{pr.url}</Text>
          <Text>{`Checks: ${checksText(pr.checks)}`}</Text>
          <Each of={pr.checks} key="index">
            {(c) => <Text>{`  ${GLYPH[c().state]} ${c().state} ${c().name}`}</Text>}
          </Each>
          <Text> </Text>
          <Text>{pr.body.trim() || "No description."}</Text>
          <Text>escape back · r refresh</Text>
        </View>
      );
    }
    const l = list();
    if (!l) return <Text>Reading pull requests…</Text>;
    if (!l.ok) return <Problem why={l.why} fix={l.fix} />;
    if (l.prs.length === 0) return <Text>No open pull requests in this repository.</Text>;
    return (
      <View style={{ flexDirection: "column", gap: 1 }}>
        <Each of={l.prs} key={(p) => p.number}>
          {(p, i) => <Row pr={p()} selected={i() === selected()} />}
        </Each>
        <Text>↑↓ move · enter open · r refresh</Text>
      </View>
    );
  }
}
