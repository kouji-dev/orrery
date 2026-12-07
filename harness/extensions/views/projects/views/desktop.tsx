// The Projects panel on the desktop (the board's rail): the filter, then each project's head (chevron, name, its
// agents' count, + New agent here, remove) with its saved agents under it, each a launcher's icon, its name and
// `launcher · branch` under it. The selected agent shows Resume, Run and Remove; Remove asks first. + by the filter
// (or a) adds a project: an existing folder, a clone of a URL, or a new git repository (f, c, n). Same rows and actions as the terminal's
// (`./projects`); the keys are the terminal's too.

import { focused, notify } from "@getorrery/app";
import { AgentIcon, Button, cleanup, computed, ds, Empty, Field, Icon, IconButton, keymap, Notice, palette, Scroll, SearchField, signal, Text, Toggle, View } from "@getorrery/app/ui";
import {
  actionsOn,
  ADD_KINDS,
  ADD_LABEL,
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
  NO_PROJECT,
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


/** No break at a space, a slash or a hyphen: nsh clips a line at its last break, so a path would wrap. */
export const oneLine = (s: string) => s.replace(/ /g, "\u00a0").replace(/([/\\_-])/g, "$1\u2060");
/** One line: a row of a fixed height that hides the rest (numberOfLines alone still wraps in a column). */
export const clip = (text: string, style: Record<string, unknown>, height = 18) => (
  <View style={{ flexDirection: "row", height, overflow: "hidden" }}>
    <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, ...style }}>{oneLine(text)}</Text>
  </View>
);

export default function DesktopProjects() {
  const filter = signal("");
  let input: any;
  const folded = signal<Set<string>>(new Set());
  const selected = signal(0);
  const asking = signal<string | undefined>(undefined);
  const problem = signal<{ why: string; fix: string } | undefined>(undefined);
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
    if (l.kind !== "agent") return;
    const r = await openAgent(l.agent.name, what === "run");
    problem.set(r.ok ? undefined : r);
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
  const startAdding = () => {
    if (busy()) return;
    problem.set(undefined);
    folder.set("");
    url.set("");
    name.set("");
    parent.set(parentDir(focused()?.cwd));
    adding.set("choose");
  };
  /** A key that picks a choice while they show, else does `other`. */
  const choice = (kind: AddKind, other?: () => void) => () => (adding() === "choose" ? adding.set(kind) : other?.());
  const here = async (path: string) => {
    const r = await newAgentHere(path);
    problem.set(r.ok ? undefined : r);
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
        n: choice("new", () => {
          const l = line();
          if (isAsking()) return asking.set(undefined);
          if (l?.kind === "project" && l.path) return void here(l.path);
          void act("run");
        }),
        f: choice("folder"),
        c: choice("clone"),
        a: startAdding,
        x: () => void act("remove"),
        y: () => (isAsking() ? void remove() : undefined),
      },
      { when: "notEditing" },
    ),
  );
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
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6, padding: 8, borderBottomWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <SearchField
            ref={(r: any) => (input = r)}
            value={filter()}
            onChange={({ value }: { value: string }) => {
              filter.set(value);
              select(rows().findIndex((l) => l.kind !== "project"));
            }}
            onSubmit={enter}
            placeholder="Filter agents and projects"
            accessibilityLabel="Filter by agent or project"
          />
        </View>
        <IconButton icon="plus" size={24} title="Add project (a)" active={adding() !== undefined} onPress={startAdding} />
      </View>
      {adding() !== undefined ? addForm() : null}
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
      {problem() ? (
        <View style={{ padding: 8 }}>
          <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} />
        </View>
      ) : null}
      <View style={{ flexDirection: "row", alignItems: "center", height: 24, paddingHorizontal: 10, borderTopWidth: 1, borderColor: ds.hair }}>
        <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{adding() !== undefined ? addHint(adding()!, busy()) : hintFor(line(), isAsking())}</Text>
      </View>
    </View>
  );

  function body() {
    if (projects().length === 0 && savedAgents().length === 0)
      return (
        <Empty
          icon="folder"
          text="No projects yet"
          body="Add a project to start agents in its folder; an agent you start is saved here. Coming from the old ADE? Run orrery ade import in a terminal."
          action={adding() === undefined ? <Button kind="primary" icon="plus" text="Add project" onPress={startAdding} /> : null}
        />
      );
    if (rows().length === 0) return <Empty icon="search" text={`Nothing matches “${filter()}”`} body="Press escape to clear the filter." />;
    return (
      <View style={{ flexDirection: "column", paddingBottom: 8 }}>
        <Each of={rows()} key={(l: Line) => l.key}>
          {(l: () => Line, i: () => number) => (
            <View style={{ flexDirection: "column" }}>
              {l().kind === "project" ? head(l() as Extract<Line, { kind: "project" }>, i()) : agent(l() as Extract<Line, { kind: "agent" }>, i())}
              {i() === at() ? actions(l()) : null}
            </View>
          )}
        </Each>
      </View>
    );
  }

  /** Add project, under the filter: its three ways (the old ADE's source switch), then the picked one's fields. */
  function addForm() {
    const kind = adding()!;
    const cwd = focused()?.cwd;
    const field = (label: string, value: string, set: (v: string) => void, placeholder: string, focus = false) => (
      <Field label={label} value={value} onChange={({ value }: { value: string }) => set(value)} onSubmit={() => void add()} submitBehavior="submit" placeholder={placeholder} autoFocus={focus} />
    );
    const into = kind === "clone" && repoName(url()) && parent().trim() ? joinDir(parent(), repoName(url())) : "";
    const ready = kind === "folder" ? !!folder().trim() : kind === "clone" ? !!url().trim() && !!parent().trim() : !!name().trim() && !!parent().trim();
    const verb = kind === "clone" ? (busy() ? "Cloning…" : "Clone") : kind === "new" ? (busy() ? "Creating…" : "Create") : busy() ? "Adding…" : "Add project";
    return (
      <View style={{ flexDirection: "column", gap: 8, padding: 10, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
        <Toggle
          options={ADD_KINDS.map((k) => ADD_LABEL[k])}
          value={kind === "choose" ? "" : ADD_LABEL[kind]}
          onChange={(o: string) => (busy() ? undefined : adding.set(ADD_KINDS.find((k) => ADD_LABEL[k] === o)!))}
        />
        {kind === "folder" ? field("Project folder", folder(), folder.set, "Its full path", true) : null}
        {kind === "folder" && cwd ? <Button kind="ghost" size="sm" icon="folder" text="Use this agent's folder" onPress={() => folder.set(cwd)} /> : null}
        {kind === "clone" ? field("Repository URL", url(), url.set, "https://github.com/org/repo.git", true) : null}
        {kind === "clone" || kind === "new" ? field(kind === "clone" ? "Clone into" : "In folder", parent(), parent.set, "The folder it goes in") : null}
        {into ? clip(`clones to → ${into}`, { fontFamily: ds.mono, fontSize: 11, color: palette.dd }, 16) : null}
        {kind === "new" ? field("Name", name(), name.set, "my-app", true) : null}
        {kind === "new" ? <Text style={{ fontSize: 12, color: palette.dd }}>A new folder with an empty git repository.</Text> : null}
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
          {kind !== "choose" ? <Button kind="primary" size="sm" text={verb} disabled={busy() || !ready} onPress={() => void add()} /> : null}
          <Button kind="ghost" size="sm" text="Cancel" disabled={busy()} onPress={() => adding.set(undefined)} />
        </View>
      </View>
    );
  }

  function press(l: Line, i: number) {
    if (i === at() && l.kind === "project") return folded.set(toggleFold(folded(), l.key));
    select(i);
  }

  /** A project's head (`.ad-grp`-like): chevron, name, its agents' count; + and remove on the right. */
  function head(l: Extract<Line, { kind: "project" }>, i: number) {
    const n = savedAgents().filter((a) => (l.key === NO_PROJECT ? !projects().some((p) => p.name === a.project) : a.project === l.name)).length;
    const sel = i === at();
    return (
      <View
        onPress={() => press(l, i)}
        hoverStyle={{ backgroundColor: palette.chip }}
        style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 6, marginTop: i ? 6 : 2, paddingLeft: 8, paddingRight: 4, backgroundColor: sel ? palette.sel : "transparent", cursor: "pointer" }}
      >
        <Icon name={l.folded ? "chevron-right" : "chevron-down"} size={12} color={palette.dd} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 14, fontWeight: "600", color: l.key === NO_PROJECT ? palette.d : palette.ink }}>{l.name}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{String(n)}</Text>
        <View style={{ flexGrow: 1 }} />
        {l.path ? <IconButton icon="plus" size={22} title={`New agent in ${l.path}`} onPress={() => void here(l.path!)} /> : null}
        {l.key !== NO_PROJECT ? (
          <IconButton
            icon="trash"
            size={22}
            title="Remove the project (its agents stay)"
            onPress={() => {
              select(i);
              void act("remove");
            }}
          />
        ) : null}
      </View>
    );
  }

  /** A saved agent: its launcher's icon, its name, `launcher · branch` under it; a gone folder is dim and says so. */
  function agent(l: Extract<Line, { kind: "agent" }>, i: number) {
    const a = l.agent;
    const icon = iconOf(a);
    const sel = i === at();
    const sub = a.missing ? "folder gone" : [a.launcher, a.branch].filter(Boolean).join(" · ");
    return (
      <View
        onPress={() => press(l, i)}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          alignItems: "center",
          height: 44,
          gap: 8,
          paddingLeft: 22,
          paddingRight: 10,
          borderLeftWidth: 2,
          borderLeftColor: sel ? palette.pri : "transparent",
          backgroundColor: sel ? palette.sel : "transparent",
          cursor: "pointer",
          opacity: a.missing ? 0.6 : 1,
        }}
      >
        <AgentIcon brand={a.launcher} label={a.launcher} dim={a.missing} glyph={icon.glyph} color={a.missing ? undefined : icon.color} />
        <View style={{ flexDirection: "column", flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          {clip(a.name, { fontSize: 14, fontWeight: sel ? "600" : "500", color: sel ? palette.ink : palette.d2 })}
          {clip(sub, { lineHeight: 16, fontFamily: ds.mono, fontSize: 11, color: a.missing ? palette.er : palette.dd }, 16)}
        </View>
        {a.session && !a.missing ? <Icon name="history" size={12} color={palette.dd} /> : null}
      </View>
    );
  }

  /** The selected row's actions, under it; or the question Remove asks. */
  function actions(l: Line) {
    const acts = actionsOn(l);
    // A project's one action, Remove, is its head's bin: only its question shows here.
    if (!acts.length || (l.kind === "project" && !isAsking())) return null;
    const pad = { flexDirection: "row" as const, alignItems: "center" as const, flexWrap: "wrap" as const, gap: 6, paddingLeft: l.kind === "project" ? 26 : 48, paddingRight: 10, paddingVertical: 6, backgroundColor: palette.sel };
    if (isAsking())
      return (
        <View style={pad}>
          <Text style={{ fontSize: 13, color: palette.ink }}>{l.kind === "project" ? "Remove the project? Its agents stay." : "Remove it? The folder stays."}</Text>
          <Button kind="danger" size="sm" text="Remove" onPress={() => void remove()} />
          <Button size="sm" text="Keep" onPress={() => asking.set(undefined)} />
        </View>
      );
    return (
      <View style={pad}>
        {acts.map((a, n) => (
          <Button kind={n === 0 && a !== "remove" ? "primary" : a === "remove" ? "ghost" : "secondary"} size="sm" icon={a === "remove" ? "trash" : a === "resume" ? "history" : "play"} text={LABEL[a]} onPress={() => void act(a)} />
        ))}
      </View>
    );
  }
}
