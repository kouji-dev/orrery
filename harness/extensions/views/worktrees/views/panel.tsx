// The Worktrees tab: the worktrees of the agent's repository, the main one first. ↑/↓ moves, enter opens New
// agent in the selected one, n makes a worktree for a new branch (from a base picked) beside the main one and opens
// New agent there, l locks or unlocks the selected one, p prunes the ones whose folder is gone (asked first), r
// reads at once. The list reads again when a branch or a worktree changes (`live`, as the desktop's). Starting the
// agent stays the person's act, in New agent.

import { desk, followed, GIT_REFS, live, notify } from "@getorrery/app";
import { cleanup, computed, desktop, effect, Input, keymap, Pick, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { createWorktree, loadBranches, loadWorktrees, newAgentIn, pruneWorktrees, setLocked, worktreeText, type Listed, type Problem } from "./worktrees";
import DesktopWorktrees from "./desktop";
import { registerActions } from "./actions";

export default function Worktrees() {
  registerActions(); // before the desktop branch: an agent's commands are the same in both drawings
  if (desktop) return <DesktopWorktrees />;
  const listed = signal<Listed | undefined>(undefined);
  const selected = signal(0);
  const naming = signal(false);
  const branch = signal("");
  const base = signal("");
  const bases = signal<string[]>([]);
  const pruning = signal(false);
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  const cwd = computed(() => followed()?.cwd);
  const list = () => {
    const l = listed();
    return l?.ok ? l.worktrees : [];
  };

  // Read for the folder followed, again when a branch, HEAD or a worktree changes; nothing while hidden.
  const follow = live(
    cwd,
    loadWorktrees,
    (l) => {
      listed.set(l);
      selected.set(Math.min(selected(), Math.max(0, list().length - 1)));
    },
    GIT_REFS,
  );
  const load = follow.now;
  cleanup(follow.stop);

  const create = async () => {
    const c = cwd();
    const main = list()[0];
    if (!c || !main || busy()) return;
    busy.set(true);
    const r = await createWorktree(c, main.path, branch().trim(), base() || undefined);
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    naming.set(false);
    notify(`Worktree made: ${r.path}`);
    void load();
  };
  const startNaming = async () => {
    const c = cwd();
    if (!c || !list().length) return;
    branch.set("");
    problem.set(undefined);
    naming.set(true);
    const bs = await loadBranches(c);
    bases.set(bs);
    base.set(bs.includes(list()[0].branch) ? list()[0].branch : (bs[0] ?? ""));
  };
  const lock = async () => {
    const c = cwd();
    const w = list()[selected()];
    // git never locks the main worktree.
    if (!c || !w || selected() === 0 || w.bare) return;
    const r = await setLocked(c, w.path, !w.locked);
    problem.set(r.ok ? undefined : r);
    if (r.ok) void load();
  };
  const prune = async () => {
    const c = cwd();
    pruning.set(false);
    if (!c) return;
    const r = await pruneWorktrees(c);
    problem.set(r.ok ? undefined : r);
    if (r.ok) {
      notify("Worktrees whose folder was gone are forgotten. Their branches stay.");
      void load();
    }
  };

  effect(() => follow.sync(cwd(), desk.self.shown()));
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
        n: () => (pruning() ? pruning.set(false) : void startNaming()),
        l: () => void lock(),
        p: () => (list().some((w) => w.prunable) ? pruning.set(true) : notify("No worktree's folder is gone: nothing to prune.")),
        y: () => (pruning() ? void prune() : undefined),
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        naming.set(false);
        pruning.set(false);
      },
      { when: "always" },
    ),
  );

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function hint() {
    if (naming()) return "enter make · escape cancel";
    if (pruning()) return "Forget the worktrees whose folder is gone? y prune · n keep";
    const w = list()[selected()];
    const lk = selected() > 0 && w && !w.bare ? (w.locked ? " · l unlock" : " · l lock") : "";
    const pr = list().some((x) => x.prunable) ? " · p prune" : "";
    return `↑↓ move · enter new agent here · n new worktree${lk}${pr} · r refresh`;
  }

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
            {bases().length ? (
              <View style={{ flexDirection: "row" }}>
                <Text>{"from "}</Text>
                <Pick options={bases()} value={base()} onChange={(v) => base.set(v)} />
              </View>
            ) : (
              <Text>from the agent's current commit</Text>
            )}
          </View>
        ) : null}
        {problem() ? <Text>{`✗ ${problem()!.why} ${problem()!.fix}`}</Text> : null}
        <Text>{hint()}</Text>
      </View>
    );
  }
}
