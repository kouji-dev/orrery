// The Git graph tab: the agent's repository's local branches (the checked-out one marked *), then the last 200
// commits of every branch with git's own graph lines. It reads again when a branch or HEAD moves (`live`, as the
// desktop's); r reads at once.

import { desk, followed, GIT_REFS, live } from "@getorrery/app";
import { cleanup, computed, desktop, effect, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { branchText, loadGraph, rowText, type Graph } from "./graph";
import DesktopGitGraph from "./desktop";

export default function GitGraph() {
  if (desktop) return <DesktopGitGraph />;
  const graph = signal<Graph | undefined>(undefined);
  const cwd = computed(() => followed()?.cwd);
  const follow = live(cwd, (dir) => loadGraph(dir), (g) => graph.set(g), GIT_REFS);
  const load = follow.now;
  cleanup(follow.stop);
  effect(() => follow.sync(cwd(), desk.self.shown()));
  cleanup(keymap.bind("r", () => void load(), { when: "notEditing" }));

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function body() {
    if (!cwd()) return <Text>Open an agent to see its repository's history.</Text>;
    const g = graph();
    if (!g) return <Text>Reading the history…</Text>;
    if (!g.ok)
      return (
        <View>
          <Text>{g.why}</Text>
          <Text>{g.fix}</Text>
        </View>
      );
    return (
      <View style={{ flexDirection: "column" }}>
        <Text>{`Branches (${g.branches.length})`}</Text>
        <Each of={g.branches} key={(b) => b.name}>
          {(b) => <Text>{branchText(b())}</Text>}
        </Each>
        <Text> </Text>
        <Text>{g.rows.length ? "History" : "History: no commits yet."}</Text>
        <Each of={g.rows} key="index">
          {(r) => (
            <View style={{ flexDirection: "row", gap: 1 }}>
              <Text style={{ flexGrow: 1 }}>{rowText(r())}</Text>
              <Text>{r().commit?.age ?? ""}</Text>
            </View>
          )}
        </Each>
        <Text>r refresh</Text>
      </View>
    );
  }
}
