// The Worktrees tab: the worktrees of the agent's repository, the main one first. ↑/↓ moves, enter opens New
// agent in the selected one, n makes a worktree for a new branch beside the main one and opens New agent there,
// r reads again. Starting the agent stays the person's act, in New agent.

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { cleanup, computed, effect, Input, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { createWorktree, loadWorktrees, newAgentIn, worktreeText, type Listed, type Problem } from "./worktrees";

export default function Worktrees() {
  const listed = signal<Listed | undefined>(undefined);
  const selected = signal(0);
  const naming = signal(false);
  const branch = signal("");
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const list = () => {
    const l = listed();
    return l?.ok ? l.worktrees : [];
  };

  const load = async () => {
    const c = cwd();
    if (!c) return;
    listed.set(await loadWorktrees(c));
    selected.set(Math.min(selected(), Math.max(0, list().length - 1)));
  };

  const create = async () => {
    const c = cwd();
    const main = list()[0];
    if (!c || !main || busy()) return;
    busy.set(true);
    const r = await createWorktree(c, main.path, branch().trim());
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    naming.set(false);
    notify(`Worktree made: ${r.path}`);
    void load();
  };

  effect(() => {
    cwd();
    void load();
  });
  cleanup(
    keymap.bind(
      {
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(list().length - 1, i + 1)),
        enter: async () => {
          const w = list()[selected()];
          if (!w || w.bare || w.prunable) return;
          const r = await newAgentIn(w.path);
          problem.set(r.ok ? undefined : r);
        },
        n: () => {
          if (!list().length) return;
          branch.set("");
          problem.set(undefined);
          naming.set(true);
        },
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => naming.set(false), { when: "always" }));

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function body() {
    if (!cwd()) return <Text>Open an agent to see its repository's worktrees.</Text>;
    const l = listed();
    if (!l) return <Text>Reading worktrees…</Text>;
    if (!l.ok)
      return (
        <View>
          <Text>{l.why}</Text>
          <Text>{l.fix}</Text>
        </View>
      );
    return (
      <View style={{ flexDirection: "column" }}>
        <Each of={l.worktrees} key={(w) => w.path}>
          {(w, i) => (
            <View style={{ flexDirection: "column" }}>
              <Text>{`${i() === selected() ? "›" : " "} ${worktreeText(w())}${i() === 0 ? " · main" : ""}`}</Text>
              <Text>{`    ${w().path}`}</Text>
            </View>
          )}
        </Each>
        {naming() ? (
          <View style={{ flexDirection: "column" }}>
            <Text>{busy() ? "Making the worktree…" : "New branch, in a worktree beside the main one:"}</Text>
            <Input value={branch()} onChange={({ value }: { value: string }) => branch.set(value)} onSubmit={create} placeholder="fix/login" autoFocus />
          </View>
        ) : null}
        {problem() ? <Text>{`✗ ${problem()!.why} ${problem()!.fix}`}</Text> : null}
        <Text>{naming() ? "enter make · escape cancel" : "↑↓ move · enter new agent here · n new worktree · r refresh"}</Text>
      </View>
    );
  }
}
