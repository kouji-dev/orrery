// The Projects panel, on the left: each project of `config-ade.toml` with its saved agents under it, the agents
// with no project last. An agent's row starts with its CLI's icon (its launcher's glyph, in its brand's colour).
// The selected row shows what it can do on the row under it: Resume (enter) opens the agent's tab and goes on with
// its session, Run (n, or enter with no session) opens it with a new session in the same folder, Remove (x) takes
// it out of the list after a yes. A click on a row selects it. The first row is the filter, an input: click it (or
// press /) and type an agent's or a project's name; ↑/↓ move while typing, escape clears it. On a project, n opens
// New agent in its folder. a adds a project three ways (f, c, n): an existing folder (typed, or the focused agent's),
// a clone (a URL and the folder it goes in) or a new git repository (a folder and a name).
//
// Limits:
// - Clone and New run git on this computer and cannot be stopped from here: the form waits until git ends.
// - git never asks for a password here: a repository that needs one is signed in to through a credential helper.
// - New refuses a folder already there, even an empty one; Clone takes an empty one (git's rule).
// - Resume and Run open on this computer, in the agent's saved folder: another machine or folder is New agent's.
// - An agent already open is opened again in a second tab: the panel does not know which tab is which agent.
// - Remove changes config-ade.toml only: the folder, the CLI's own session and an open tab are not touched; there
//   is no undo (the entry is written again by hand, or by `orrery ade import` for one the old ADE had).
// - The icon is one character: a terminal draws no picture. A launcher that is not installed shows the first
//   letter of its id.
// - A row has no mark for "has a session": Resume is offered when it has one.

import { focused, notify } from "@getorrery/app";
import { Button, CH, cleanup, computed, desktop, Field, keymap, Muted, Notice, Row, Scroll, signal, Text, Toggle, View } from "@getorrery/app/ui";
import {
  actionsOn,
  ADD_KINDS,
  ADD_SHORT,
  addHint,
  addProject,
  cloneProject,
  joinDir,
  newProject,
  parentDir,
  repoName,
  type AddKind,
  enterOn,
  hintFor,
  iconOf,
  LABEL,
  lines,
  newAgentHere,
  openAgent,
  projects,
  removedText,
  removeSaved,
  savedAgents,
  toggleFold,
  type Action,
  type Line,
} from "./projects";
import DesktopProjects from "./desktop";

export default function Projects() {
  if (desktop) return <DesktopProjects />;
  const filter = signal("");
  // The filter's input, to give it the keys on `/`.
  let input: any;
  const folded = signal<Set<string>>(new Set());
  const selected = signal(0);
  /** The row Remove asks about, by its key. */
  const asking = signal<string | undefined>(undefined);
  const problem = signal<{ why: string; fix: string } | undefined>(undefined);
  /** Add project, while open: the three choices, or the one picked. */
  const adding = signal<AddKind | "choose" | undefined>(undefined);
  const folder = signal("");
  const url = signal("");
  const parent = signal("");
  const name = signal("");
  const busy = signal(false);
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
    if (what === "here" && l.kind === "project" && l.path) {
      const r = await newAgentHere(l.path);
      return problem.set(r.ok ? undefined : r);
    }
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

  const startAdding = () => {
    problem.set(undefined);
    folder.set("");
    url.set("");
    name.set("");
    parent.set(parentDir(focused()?.cwd));
    adding.set("choose");
  };
  const add = async () => {
    const kind = adding();
    if (busy() || !kind || kind === "choose") return;
    busy.set(true);
    problem.set(undefined);
    const r = await (kind === "clone" ? cloneProject(url(), parent()) : kind === "new" ? newProject(parent(), name()) : addProject(folder()));
    busy.set(false);
    if (!r.ok) return problem.set(r);
    adding.set(undefined);
    notify(`✓ ${r.name} added to your projects`);
  };
  /** A key that picks a choice while they show, else does `other`. */
  const choice = (kind: AddKind, other?: () => void) => () => (adding() === "choose" ? adding.set(kind) : other?.());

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
        n: choice("new", () => (isAsking() ? asking.set(undefined) : void act(line()?.kind === "project" ? "here" : "run"))),
        f: choice("folder"),
        c: choice("clone"),
        a: () => (busy() ? undefined : startAdding()),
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
          // git cannot be stopped from here: the form stays until it ends.
          if (busy()) return;
          if (adding() !== undefined) return adding.set(undefined);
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
      {adding() !== undefined ? addLine() : null}
      <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>
      {problem() ? <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} /> : null}
      <Muted numberOfLines={1}>{` ${adding() !== undefined ? addHint(adding()!, busy()) : hintFor(line(), isAsking())}`}</Muted>
    </View>
  );

  /** Add project: its three ways as tabs, then the picked one's fields. */
  function addLine() {
    const kind = adding()!;
    return (
      <View style={{ flexDirection: "column" }}>
        <Toggle
          options={ADD_KINDS.map((k) => ADD_SHORT[k])}
          value={kind === "choose" ? "" : ADD_SHORT[kind]}
          onChange={(o: string) => (busy() ? undefined : adding.set(ADD_KINDS.find((k) => ADD_SHORT[k] === o)!))}
        />
        {kind === "choose" ? null : kind === "folder" ? folderFields() : kind === "clone" ? cloneFields() : newFields()}
      </View>
    );
  }

  function folderFields() {
    const here = focused()?.cwd;
    return (
      <View style={{ flexDirection: "column" }}>
        <Field label="Its folder" value={folder()} onChange={({ value }: { value: string }) => folder.set(value)} onSubmit={() => void add()} placeholder="its full path" autoFocus />
        <View style={{ flexDirection: "row", height: CH }}>
          <Text> </Text>
          <Button kind="primary" text={busy() ? "Adding…" : "Add"} onPress={() => void add()} />
          <Text> </Text>
          {here ? <Button text="This agent's folder" onPress={() => folder.set(here)} /> : null}
        </View>
      </View>
    );
  }

  function cloneFields() {
    const into = repoName(url()) && parent().trim() ? joinDir(parent(), repoName(url())) : "";
    return (
      <View style={{ flexDirection: "column" }}>
        <Field label="Repository URL" value={url()} onChange={({ value }: { value: string }) => url.set(value)} onSubmit={() => void add()} placeholder="https://github.com/org/repo.git" autoFocus />
        <Field label="Clone into" value={parent()} onChange={({ value }: { value: string }) => parent.set(value)} onSubmit={() => void add()} placeholder="the folder it goes in" />
        {into ? <Muted numberOfLines={1}>{` → ${into}`}</Muted> : null}
        <View style={{ flexDirection: "row", height: CH }}>
          <Text> </Text>
          <Button kind="primary" text={busy() ? "Cloning…" : "Clone"} onPress={() => void add()} />
        </View>
      </View>
    );
  }

  function newFields() {
    return (
      <View style={{ flexDirection: "column" }}>
        <Field label="In folder" value={parent()} onChange={({ value }: { value: string }) => parent.set(value)} onSubmit={() => void add()} placeholder="the folder it goes in" />
        <Field label="Name" value={name()} onChange={({ value }: { value: string }) => name.set(value)} onSubmit={() => void add()} placeholder="my-app" autoFocus />
        <View style={{ flexDirection: "row", height: CH }}>
          <Text> </Text>
          <Button kind="primary" text={busy() ? "Creating…" : "Create"} onPress={() => void add()} />
        </View>
      </View>
    );
  }

  function body() {
    if (projects().length === 0 && savedAgents().length === 0)
      return <Muted>No projects yet. Press a to add one. Coming from the old ADE? Run: orrery ade import</Muted>;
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
