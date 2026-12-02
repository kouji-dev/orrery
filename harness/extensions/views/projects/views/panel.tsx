// The Projects panel, on the left: each project of `config-ade.toml` with its saved agents under it, the agents
// with no project last. An agent's row starts with its CLI's icon (its launcher's glyph, in its brand's colour).
// The selected row shows what it can do on the row under it: Resume (enter) opens the agent's tab and goes on with
// its session, Run (n, or enter with no session) opens it with a new session in the same folder, Remove (x) takes
// it out of the list after a yes. A click on a row selects it. The first row is the filter, an input: click it (or
// press /) and type an agent's or a project's name; ↑/↓ move while typing, escape clears it.
//
// Limits:
// - Resume and Run open on this computer, in the agent's saved folder: another machine or folder is New agent's.
// - An agent already open is opened again in a second tab: the panel does not know which tab is which agent.
// - Remove changes config-ade.toml only: the folder, the CLI's own session and an open tab are not touched; there
//   is no undo (the entry is written again by hand, or by `orrery ade import` for one the old ADE had).
// - The icon is one character: a terminal draws no picture. A launcher that is not installed shows the first
//   letter of its id.
// - A row has no mark for "has a session": Resume is offered when it has one.

import { notify } from "@getorrery/app";
import { Button, CH, cleanup, computed, Field, keymap, Muted, Notice, Row, Scroll, signal, Text, View } from "@getorrery/app/ui";
import {
  actionsOn,
  enterOn,
  hintFor,
  iconOf,
  LABEL,
  lines,
  openAgent,
  projects,
  removedText,
  removeSaved,
  savedAgents,
  toggleFold,
  type Action,
  type Line,
} from "./projects";

export default function Projects() {
  const filter = signal("");
  // The filter's input, to give it the keys on `/`.
  let input: any;
  const folded = signal<Set<string>>(new Set());
  const selected = signal(0);
  /** The row Remove asks about, by its key. */
  const asking = signal<string | undefined>(undefined);
  const problem = signal<{ why: string; fix: string } | undefined>(undefined);
  const rows = computed(() => lines(projects(), savedAgents(), filter(), folded()));
  const at = () => Math.min(selected(), Math.max(0, rows().length - 1));
  const line = () => rows()[at()];
  const isAsking = () => asking() !== undefined && asking() === line()?.key;

  const select = (i: number) => {
    asking.set(undefined);
    selected.set(Math.max(0, Math.min(rows().length - 1, i)));
  };

  const act = async (what: Action) => {
    const l = line();
    if (!l || !actionsOn(l).includes(what)) return;
    if (what === "remove") return asking.set(l.key);
    if (l.kind !== "agent") return;
    const r = await openAgent(l.agent.name, what === "run");
    problem.set(r.ok ? undefined : r);
    // Asked to resume, opened fresh: its launcher has no way to resume.
    if (r.ok && what === "resume" && r.resumed === false) notify(`${l.agent.name} opened fresh: ${l.agent.launcher} cannot resume a session`);
  };

  const remove = async () => {
    const l = line();
    asking.set(undefined);
    if (!l) return;
    const r = await removeSaved(l.kind === "project" ? "project" : "agent", l.kind === "project" ? l.name : l.agent.name);
    problem.set(r.ok ? undefined : r);
    if (r.ok) notify(removedText(l));
  };

  const enter = () => {
    if (isAsking()) return;
    const e = enterOn(line());
    if (!e) return;
    if ("fold" in e) return folded.set(toggleFold(folded(), e.fold));
    if ("say" in e) return notify(e.say);
    void act(e.act);
  };

  cleanup(
    keymap.bind(
      {
        enter,
        "/": () => input?.focus?.(),
        // n: a new session; while Remove asks, no.
        n: () => (isAsking() ? asking.set(undefined) : void act("run")),
        x: () => void act("remove"),
        y: () => (isAsking() ? void remove() : undefined),
      },
      { when: "notEditing" },
    ),
  );
  // While typing in the filter too: one line has no use for ↑ and ↓, and the list is what they move.
  cleanup(
    keymap.bind(
      {
        up: () => select(at() - 1),
        down: () => select(at() + 1),
        escape: () => {
          if (isAsking()) return asking.set(undefined);
          filter.set("");
          select(0);
        },
      },
      { when: "always" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      {/* Always an input: a text that only looked like one took no click, and `/` alone is a key some keyboards
          send with shift. Enter acts on what is selected, so a name typed and enter is enough. */}
      <View style={{ flexDirection: "row" }}>
        {/* As the board: the key, muted, then the field. */}
        <Muted>{" / "}</Muted>
        <View style={{ flexGrow: 1, flexShrink: 1 }}>
          <Field
            ref={(r: any) => (input = r)}
            value={filter()}
            onChange={({ value }: { value: string }) => {
              filter.set(value);
              // The first agent that matches, not its project's row: enter then opens it.
              select(rows().findIndex((l) => l.kind !== "project"));
            }}
            onSubmit={enter}
            placeholder="filter"
            accessibilityLabel="Filter by agent or project"
          />
        </View>
      </View>
      <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>
      {problem() ? <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} /> : null}
      <Muted numberOfLines={1}>{` ${hintFor(line(), isAsking())}`}</Muted>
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
          {(l: () => Line, i: () => number) => (
            <View>
              {row(l(), i(), i() === at())}
              {i() === at() ? actions(l()) : null}
            </View>
          )}
        </Each>
      </View>
    );
  }

  /** A click selects the row; on the selected project it folds, as enter does. */
  function press(l: Line, i: number, sel: boolean) {
    if (sel && l.kind === "project") return folded.set(toggleFold(folded(), l.key));
    select(i);
  }

  function row(l: Line, i: number, sel: boolean) {
    if (l.kind === "project") {
      // Its agents' count, not its path: a side panel has no room for a path, and the agents' folders say it.
      const n = savedAgents().filter((a) => a.project === l.name).length;
      return (
        <Row glyph={l.folded ? "▸" : "▾"} text={l.name} note={`${n} agent${n === 1 ? "" : "s"}`} selected={sel} onPress={() => press(l, i, sel)} />
      );
    }
    const a = l.agent;
    const icon = iconOf(a);
    // The icon and the name, made to fit the panel's default width (32 columns): nsh does not cut a row's text
    // in a terminal, it wraps it over the next row.
    const room = (a.missing ? 14 : 26) - 1;
    const name = a.name.length > room ? `${a.name.slice(0, room - 1)}…` : a.name;
    return (
      <Row
        glyph={`  ${icon.glyph}`}
        glyphColor={a.missing ? undefined : icon.color}
        glyphTone={a.missing ? "dd" : "ink"}
        quiet
        bold={sel}
        text={name}
        note={a.missing ? "folder gone" : undefined}
        dim={a.missing}
        selected={sel}
        onPress={() => press(l, i, sel)}
      />
    );
  }

  /** The selected row's actions, on the row under it; or the question Remove asks. */
  function actions(l: Line) {
    const acts = actionsOn(l);
    if (!acts.length) return null;
    const indent = l.kind === "project" ? "   " : "     ";
    if (isAsking())
      return (
        // The question and its two answers fit the panel's default width (28 cells).
        <View style={{ flexDirection: "row", height: CH }}>
          <Text>{"  Remove it? "}</Text>
          <Button kind="danger" text="Remove" onPress={() => void remove()} />
          <Text> </Text>
          <Button text="Keep" onPress={() => asking.set(undefined)} />
        </View>
      );
    return (
      <View style={{ flexDirection: "row", height: CH }}>
        <Text>{indent}</Text>
        {acts.map((a, n) => [n ? <Text> </Text> : null, <Button kind={n === 0 && a !== "remove" ? "primary" : "secondary"} text={LABEL[a]} onPress={() => void act(a)} />])}
      </View>
    );
  }
}
