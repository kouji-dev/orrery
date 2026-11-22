// The Search tab: a text in every file of the agent's folder, ignoring case, with ripgrep or else git grep. Type
// and press enter; / types a new search, ↑/↓ moves through the matches, r runs the search again.

import { agents, focused, type Agent } from "@getorrery/app";
import { cleanup, computed, effect, Input, keymap, signal, Scroll, Text, View } from "@getorrery/app/ui";
import { MAX, search, type Found } from "./search";

export default function Search() {
  const query = signal("");
  const typing = signal(true);
  const found = signal<Found | "searching" | undefined>(undefined);
  const selected = signal(0);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const matches = () => {
    const f = found();
    return f && f !== "searching" && f.ok ? f.matches : [];
  };

  const go = async () => {
    const c = cwd();
    const q = query();
    if (!c || !q.trim()) return;
    typing.set(false);
    found.set("searching");
    selected.set(0);
    const f = await search(c, q);
    if (query() === q) found.set(f);
  };

  effect(() => {
    cwd();
    found.set(undefined); // a new folder: the old matches are not its
  });
  cleanup(
    keymap.bind(
      {
        "/": () => typing.set(true),
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(matches().length - 1, i + 1)),
        r: () => void go(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => typing.set(false), { when: "always" }));

  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      {typing() || !query() ? (
        <Input value={query()} onChange={({ value }: { value: string }) => query.set(value)} onSubmit={go} placeholder="Text to find" autoFocus />
      ) : (
        <Text>{`Find: ${query()}`}</Text>
      )}
      <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>
    </View>
  );

  function body() {
    if (!cwd()) return <Text>Open an agent to search its folder.</Text>;
    const f = found();
    if (!f) return <Text>Type a text and press enter.</Text>;
    if (f === "searching") return <Text>Searching…</Text>;
    if (!f.ok)
      return (
        <View>
          <Text>{f.why}</Text>
          <Text>{f.fix}</Text>
        </View>
      );
    if (f.matches.length === 0) return <Text>{`No match (${f.tool}).`}</Text>;
    return (
      <View style={{ flexDirection: "column" }}>
        <Text>{`${f.matches.length}${f.capped ? `+ (the first ${MAX})` : ""} matches · ${f.tool}`}</Text>
        <Each of={f.matches} key="index">
          {(m, i) => (
            <View style={{ flexDirection: "column" }}>
              <Text>{`${i() === selected() ? "›" : " "} ${m().path}:${m().line}`}</Text>
              <Text>{`    ${m().text}`}</Text>
            </View>
          )}
        </Each>
        <Text>/ new search · ↑↓ move · r again</Text>
      </View>
    );
  }
}
