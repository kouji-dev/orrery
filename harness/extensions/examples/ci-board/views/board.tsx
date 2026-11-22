// The CI board, a view that opens as its own tab: the last 20 GitHub Actions runs of the agent's repository.
// r reads again. When gh is missing, signed out or refused, the board says so and what to do.

import { agents, focused } from "@getorrery/app";
import { cleanup, effect, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { age, loadRuns, type Board } from "./runs";

export default function CiBoard() {
  const board = signal<Board | undefined>(undefined);
  // A tab view is itself the focused tab while it is seen, so it keeps the agent focused last (else the first).
  let last: string | undefined;
  const cwd = () => (last = focused()?.cwd ?? last ?? agents()[0]?.cwd);
  const load = async () => board.set(await loadRuns(cwd()));

  effect(() => {
    cwd();
    void load();
  });
  cleanup(keymap.bind("r", () => void load(), { when: "notEditing" }));

  return (
    <Scroll style={{ flex: 1 }}>{body()}</Scroll>
  );

  // A JSX expression redraws when the signals it reads change.
  function body() {
        const b = board();
        if (!b) return <Text>Reading runs…</Text>;
        if (!b.ok)
          return (
            <View>
              <Text>{b.why}</Text>
              <Text>{b.fix}</Text>
            </View>
          );
        if (b.runs.length === 0) return <Text>No runs yet in this repository.</Text>;
        const now = Date.now();
        return (
          <View style={{ gap: 1 }}>
            <Each of={b.runs} key="index">
              {(r) => (
                <View style={{ flexDirection: "row", gap: 2 }}>
                  <Text>{`${r().glyph} ${r().state}`}</Text>
                  <Text style={{ flex: 1 }}>{r().name}</Text>
                  <Text>{r().branch}</Text>
                  <Text>{age(r().createdAt, now)}</Text>
                </View>
              )}
            </Each>
            <Text>r refresh</Text>
          </View>
        );
  }
}
