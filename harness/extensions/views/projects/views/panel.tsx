// The Projects panel, on the left: each project of `config-ade.toml` with its saved agents under it, the agents
// with no project last. ↑/↓ moves, enter opens the agent in New agent (or folds a project), / filters by agent or
// project name, escape clears the filter. A view never opens a terminal: Start in New agent does.

import { notify } from "@getorrery/app";
import { cleanup, computed, Field, keymap, Muted, Notice, Row, Scroll, signal, View } from "@getorrery/app/ui";
import { enterOn, lines, openSaved, projects, savedAgents, toggleFold, type Line } from "./projects";

export default function Projects() {
  const filter = signal("");
  const typing = signal(false);
  const folded = signal<Set<string>>(new Set());
  const selected = signal(0);
  const problem = signal<{ why: string; fix: string } | undefined>(undefined);
  const rows = computed(() => lines(projects(), savedAgents(), filter(), folded()));
  const at = () => Math.min(selected(), Math.max(0, rows().length - 1));

  const enter = async () => {
    const e = enterOn(rows()[at()]);
    if (!e) return;
    if ("fold" in e) return folded.set(toggleFold(folded(), e.fold));
    if ("say" in e) return notify(e.say);
    const r = await openSaved(e.open);
    problem.set(r.ok ? undefined : r);
  };

  cleanup(
    keymap.bind(
      {
        up: () => selected.set(Math.max(0, at() - 1)),
        down: () => selected.set(Math.min(rows().length - 1, at() + 1)),
        enter: () => void enter(),
        "/": () => typing.set(true),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        typing.set(false);
        filter.set("");
      },
      { when: "always" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      {typing() || filter() ? (
        <Field
          value={filter()}
          onChange={({ value }: { value: string }) => {
            filter.set(value);
            selected.set(0);
          }}
          onSubmit={() => typing.set(false)}
          placeholder="Filter by agent or project"
          autoFocus={typing()}
        />
      ) : (
        <Muted>{" /  filter"}</Muted>
      )}
      <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>
      {problem() ? <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} /> : null}
      <Muted>enter open · / filter</Muted>
    </View>
  );

  function body() {
    if (projects().length === 0 && savedAgents().length === 0)
      return <Muted>No saved agents. Coming from the old ADE? Run: orrery ade import</Muted>;
    if (rows().length === 0) return <Muted>{`Nothing matches "${filter()}".`}</Muted>;
    return (
      <View style={{ flexDirection: "column" }}>
        {/* The row in an expression, so it redraws when the selection or its line changes. */}
        <Each of={rows()} key={(l: Line) => l.key}>
          {(l: () => Line, i: () => number) => <View>{row(l(), i() === at())}</View>}
        </Each>
      </View>
    );
  }

  function row(l: Line, sel: boolean) {
    if (l.kind === "project") {
      // Its agents' count, not its path: a side panel has no room for a path, and the agents' folders say it.
      const n = savedAgents().filter((a) => a.project === l.name).length;
      return <Row glyph={l.folded ? "▸" : "▾"} text={l.name} note={`${n} agent${n === 1 ? "" : "s"}`} selected={sel} />;
    }
    const a = l.agent;
    // The name and what it runs on, made to fit the panel's default width (32 columns): nsh does not cut a row's
    // text in a terminal, it wraps it over the next row. The branch is not shown: the name says it.
    // ↻: it resumes its session (New agent says so too).
    const end = a.missing ? "folder gone" : `${a.launcher}${a.session ? " ↻" : ""}`;
    const room = 24 - end.length;
    const name = a.name.length > room ? `${a.name.slice(0, room - 1)}…` : a.name;
    return <Row glyph="  ○" text={name} note={end} dim={a.missing} selected={sel} />;
  }
}
