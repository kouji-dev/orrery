// The left rail (board: `design/ade/ade.dc.html`). Agent mode: every agent grouped by its project, open ones with
// their state, saved ones that are not open dimmed (a press opens them and goes on with their session), Spawn at
// the bottom. IDE mode: Agents (Running, Not running) on top, the view placed `pane.left` under it with its tabs.
// A row adds what `raildata.ts` keeps: the changed lines of an agent's folder on this computer and how long it runs.
import { cleanup, effect, signal, Scroll, Text, View } from "nsh";
import { Icon, Input, Tab, Tabs, ds, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { LOCAL, active, alive, base, current, say, statusWord, tabs, type SavedAgent, type Tab as AgentTab } from "app/state.js";
import { openSaved, type Answer } from "app/wiring.js";
import { renameAgent, renaming } from "app/panels.js";
import { GRIP, RAIL_HEAD, agentsH, body, leftView, leftViews, mode, railTab, railW, terminalSize } from "./shell.js";
import { Dot, LauncherIcon, NameField, renameDone, renameIn, copyPath, iconOf, launchers, loadLaunchers, loadSaved, popup, projectOf, projects, question, reveal, saved, sameFolder, shellActs, type Asked, type Project } from "./bits.js";
import { EVERY, changedLines, elapsed, matches, step, type Ran } from "./raildata.js";
import { agentMenu, closeAsks, projectMenu, savedMenu as savedItems } from "./menus.js";
import { DragTab, PaneMore, dropTint } from "./panes.js";

/** A refusal or an error said on the status line, with its fix. */
const tell = (r: Answer) => {
  if (r.ok) return;
  say(r.refused ? `✗ ${r.refused.why}: ${r.refused.fix}` : `✗ ${r.error ?? "it did not open"}`);
};
const open = (a: SavedAgent, fresh = false) => openSaved(a.name, fresh, terminalSize()).then(tell);
const remove = (kind: "agent" | "project", name: string, done: string) =>
  call("savedRemove", { kind, name }).then(
    () => {
      say(`✓ ${done}`);
      loadSaved();
    },
    (e) => say(`✗ ${explain(e)}`),
  );

// The menus (`menus.ts` says which items): drawn by the system, so they show over the views' windows.
/** The shell's `runAsked` (copy, reveal, New agent in a folder), given to the rail by `main.tsx`. */
let asked: Asked | undefined;
const newHere = (folder: string) => void asked?.("", "agent.new", [folder], () => undefined);
const asks = (t: AgentTab) => closeAsks(t.kind, t.status());

const savedMenu = (a: SavedAgent, e?: any) =>
  popup(
    savedItems({ missing: a.missing }),
    (id) => {
      if (id === "open") void open(a);
      else if (id === "fresh") void open(a, true);
      else if (id === "copy") copyPath(asked, a.folder);
      else if (id === "remove")
        question.set({
          title: `Remove ${a.name}?`,
          text: "It leaves the saved agents. Its folder and its session stay.",
          yes: "Remove",
          act: () => void remove("agent", a.name, `${a.name} removed from the saved agents; its folder and its session stay`),
        });
    },
    e,
  );

const agentMenuOf = (t: AgentTab, run: (command: string) => void, e?: any) =>
  popup(
    agentMenu({ asks: asks(t), local: t.machine === LOCAL }),
    (id) => {
      // The list may have changed while the menu was open: the tab is found again.
      const i = tabs().indexOf(t);
      if (id === "copy") return copyPath(asked, t.cwd);
      if (id === "reveal") return reveal(asked, t.cwd);
      if (id === "new-here") return newHere(t.cwd);
      if (i < 0) return;
      if (id === "rename") {
        renameIn.set("rail");
        return renaming.set(tabs()[i]);
      }
      active.set(i);
      // The dock's new terminal starts in the shown agent's folder; Close stops it, asking first when it works.
      if (id === "terminal") run("terminal-new");
      else if (id === "stop") run("close");
    },
    e,
  );

const projectMenuOf = (pr: Project, e?: any) =>
  popup(
    projectMenu(),
    (id) => {
      if (id === "new-here") newHere(pr.path);
      else if (id === "copy") copyPath(asked, pr.path);
      else if (id === "remove")
        question.set({
          title: `Remove ${pr.name}?`,
          text: "It leaves the saved projects. Its folder stays, and its agents stay with no project.",
          yes: "Remove",
          act: () => void remove("project", pr.name, `${pr.name} removed from the projects; its folder and its agents stay`),
        });
    },
    e,
  );

// ── What a row adds: changed lines, time running; the search, the archived fold, the walk ─────────────────────
// Kept here, not in a component: the rail is drawn again when the theme changes, and these stay.

/** Rises when a folder's changed lines arrive: the counts are drawn again. */
const linesIn = signal(0);
const lines = changedLines((folder) => call<Ran>("git", { folder, machine: LOCAL, args: ["diff", "--shortstat", "HEAD"] }), Date.now, () => linesIn.update((n) => n + 1));
/** Every 15 s, the folders of the agents on this computer (git is asked on this computer only). */
const poll = () => lines.want(tabs().filter((t) => t.kind !== "view" && t.machine === LOCAL).map((t) => t.cwd));
const now = signal(Date.now());
/** A tab with no start from its node (an older one, one opened here, another machine's): since the rail first saw it. */
const seen = new Map<string, number>();
const startOf = (t: AgentTab) => t.started ?? seen.get(t.id) ?? (seen.set(t.id, Date.now()), Date.now());

const query = signal("");
/** IDE mode's field, opened by its head's search button or `/`; Agent mode shows it always. */
const findOpen = signal(false);
let findField: any;
const focusFind = () => {
  findOpen.set(true);
  for (const ms of [0, 50]) setTimeout(() => findField?.focus?.(), ms);
};
/** The saved agents that are not running, shown under their projects (Agent mode); folded at first. */
// Shown by default: the agents a person saved (or brought from the old ADE) are theirs to see, not put away.
const archOpen = signal(true);
/** The row j / k walked to (`t:<tab id>` or `s:<saved name>`); enter opens it. */
const cursor = signal<string | null>(null);
const tabKey = (t: AgentTab) => `t:${t.id}`;

/** j / k walk the rows shown, enter opens the one walked to, `/` goes to the search: while a row has the focus. */
const walkKeys = (keys: () => string[], go: (key: string) => void) => (e: any) => {
  const m = e?.modifiers ?? {};
  if (m.control || m.alt || m.platform) return;
  const at = cursor() ?? (current() ? tabKey(current()!) : null);
  if (e.key === "j" || e.key === "k") cursor.set(step(keys(), at, e.key === "j" ? 1 : -1));
  else if (e.key === "Enter" && at && keys().includes(at)) go(at);
  else if (e.key === "/") focusFind();
};

/** `+256 −75`: the folder's changed lines against HEAD; nothing when clean, not a repository, or not here. */
function Changed(p: { tab: AgentTab }) {
  const c = () => (linesIn(), p.tab.kind !== "view" && p.tab.machine === LOCAL ? lines.get(p.tab.cwd) : null);
  return (
    <>
      {c() && (c()!.add || c()!.del) ? (
        <View style={{ flexDirection: "row", gap: 5, flexShrink: 0 }}>
          <Text style={{ fontFamily: ds.mono, fontSize: 12, lineHeight: 16, color: palette.ok }}>{`+${c()!.add}`}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 12, lineHeight: 16, color: palette.er }}>{`\u2212${c()!.del}`}</Text>
        </View>
      ) : null}
    </>
  );
}

/** `21m 24s`: how long a live agent has run. */
function Since(p: { tab: AgentTab }) {
  const from = startOf(p.tab);
  return <Text style={{ numberOfLines: 1, flexShrink: 0, fontFamily: ds.mono, fontSize: 12, color: palette.dd }}>{alive(p.tab.status()) ? elapsed(from, now()) : ""}</Text>;
}

/** The search over the list (`.sb-find`): filters agents and projects by name; esc empties it. */
function Find(p: { boxed?: boolean }) {
  return (
    <View
      onKeyDown={(e: any) => e?.key === "Escape" && (query.set(""), findOpen.set(false))}
      style={{ paddingHorizontal: 8, paddingTop: p.boxed ? 0 : 6, paddingBottom: 6, borderBottomWidth: p.boxed ? 0 : 1, borderColor: ds.hair, flexShrink: 0 }}
    >
      <View style={{ height: 29, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
        <Icon name="search" size={15} tone="dd" />
        <Input
          value={query()}
          placeholder="filter agents…"
          accessibilityLabel="Filter agents"
          ref={(r: any) => (findField = r)}
          onChange={({ value }: any) => {
            query.set(value);
            cursor.set(null);
          }}
          style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 17, fontFamily: ds.mono, fontSize: 13, color: palette.ink, placeholderColor: palette.dd, backgroundColor: "transparent", borderWidth: 0 }}
        />
      </View>
    </View>
  );
}

/** `.sb-foot`: the archived agents' fold. */
function Archived(p: { count: number }) {
  return (
    <View
      onPress={() => archOpen.update((v) => !v)}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 14, borderBottomWidth: 1, borderColor: ds.hair, cursor: "pointer", flexShrink: 0 }}
    >
      <Icon name="history" size={14} tone="d" />
      <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d2 }}>{archOpen() ? "Hide the agents not running" : p.count ? `${p.count} not running` : "No other saved agent"}</Text>
    </View>
  );
}

const savedIcon = (a: SavedAgent) => {
  const l = launchers().find((x) => x.id === a.launcher);
  return a.icon ?? (l?.glyph ? { glyph: l.glyph, color: l.color ?? undefined } : undefined);
};
/** No break at a slash or a space: the line is clipped, never wrapped (nsh clips at its last break). */
const oneLine = (s: string) => s.replace(/ /g, String.fromCharCode(0xa0)).replace(/\//g, "/" + String.fromCharCode(0x2060));
const where = (t: AgentTab) => (t.machine === LOCAL ? base(t.cwd) : `${t.machine} · ${base(t.cwd)}`);
/** The row's name typed in place while Rename is on it (its menu, or the palette's Rename the agent). */
const editing = (t: AgentTab) =>
  renaming()?.id === t.id && renameIn() === "rail" ? <NameField name={t.name} label="The agent's name" save={(name) => renameAgent(t, name)} done={renameDone} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 18 }} /> : undefined;

// ── Agent mode ──────────────────────────────────────────────────────────────────────────────────────────────

function GroupHead(p: { title: string; onMenu?: (e: any) => void }) {
  return (
    <View onContextMenu={p.onMenu} style={{ height: 23, flexDirection: "row", alignItems: "center", gap: 6, paddingTop: 4, paddingHorizontal: 12, backgroundColor: ds.bg, flexShrink: 0 }}>
      <Text style={{ numberOfLines: 1, fontSize: 12, fontWeight: "500", color: palette.d2 }}>
        {p.title}
      </Text>
      <View style={{ flexGrow: 1, height: 1, backgroundColor: ds.hair }} />
    </View>
  );
}

/** A row (`.rail-row`): its stripe, its dot, the name and the launcher's icon, a second line in mono. */
function Row(p: { on?: boolean; walked?: boolean; mark?: boolean; dim?: boolean; dot: any; name: string; edit?: any; icon?: { glyph: string; color?: string }; since?: any; sub: string; subTone?: string; counts?: any; onPress: () => void; onMenu?: (e: any) => void }) {
  return (
    <View
      onPress={p.onPress}
      onContextMenu={p.onMenu}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{
        height: 42,
        flexDirection: "row",
        alignItems: "center",
        gap: 6,
        // The board's stripe marks an agent that needs you; the shown one is set apart by its ground (--panel-3).
        paddingLeft: p.mark ? 5 : 7,
        paddingRight: 10,
        borderLeftWidth: p.mark ? 2 : 0,
        borderBottomWidth: 1,
        borderLeftColor: palette.er,
        borderBottomColor: ds.hair,
        backgroundColor: p.on ? palette.chip : p.walked ? palette.bar : undefined,
        cursor: "pointer",
        flexShrink: 0,
      }}
    >
      <View style={{ opacity: p.dim ? 0.55 : 1 }}>{p.dot}</View>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, opacity: p.dim ? 0.55 : 1 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 18, overflow: "hidden" }}>
          {p.edit ?? (
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontSize: 14, color: palette.ink }}>
              {p.name}
            </Text>
          )}
          {p.since}
          <LauncherIcon icon={p.icon} size={13} />
        </View>
        <View style={{ flexDirection: "row", height: 16, gap: 6, overflow: "hidden" }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, lineHeight: 16, fontFamily: ds.mono, fontSize: 12, color: p.subTone ?? palette.dd }}>
            {oneLine(p.sub)}
          </Text>
          {p.counts}
        </View>
      </View>
    </View>
  );
}

interface Group {
  title: string;
  project?: Project;
  open: { tab: AgentTab; index: number }[];
  closed: SavedAgent[];
}

const pressSaved = (a: SavedAgent) => (a.missing ? say(`✗ ${a.name}: its folder is gone (${a.folder}): make it again, or remove the agent (right-click)`) : void open(a));

function AgentList(p: { run: (command: string) => void }) {
  const closed = () => saved().filter((a) => !tabs().some((t) => t.kind !== "view" && sameFolder(t.cwd, a.folder)));
  const all = (): Group[] => {
    const byName = new Map<string, Group>();
    const named = (title: string) => byName.get(title) ?? (byName.set(title, { title, open: [], closed: [] }), byName.get(title)!);
    for (const pr of projects()) named(pr.name).project = pr;
    const none: Group = { title: "No project", open: [], closed: [] };
    const views: Group = { title: "Views", open: [], closed: [] };
    tabs().forEach((tab, index) => {
      if (tab.kind === "view") return views.open.push({ tab, index });
      const pr = projectOf(tab.cwd);
      (pr ? named(pr.name) : none).open.push({ tab, index });
    });
    for (const a of closed()) {
      const pr = a.project ?? projectOf(a.folder)?.name;
      (pr ? named(pr) : none).closed.push(a);
    }
    return [...byName.values(), none, views];
  };
  // A project's name found shows all its agents; else the agents whose name has it. Archived ones only unfolded.
  const groups = (): Group[] =>
    all()
      .map((g) => {
        const whole = !!query().trim() && matches(query(), g.title);
        return { ...g, open: g.open.filter((o) => whole || matches(query(), o.tab.name)), closed: archOpen() ? g.closed.filter((a) => whole || matches(query(), a.name)) : [] };
      })
      .filter((g) => g.open.length || g.closed.length);
  const keys = () => groups().flatMap((g) => [...g.open.map((o) => tabKey(o.tab)), ...g.closed.map((a) => `s:${a.name}`)]);
  const go = (key: string) => {
    if (key.startsWith("t:")) {
      const i = tabs().findIndex((t) => tabKey(t) === key);
      if (i >= 0) active.set(i);
    } else {
      const a = closed().find((x) => `s:${x.name}` === key);
      if (a) pressSaved(a);
    }
  };
  return (
    <>
    <Find />
    <Archived count={closed().length} />
    <View onKeyDown={walkKeys(keys, go)} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
    <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
      {groups().map((g) => (
        <View style={{ flexShrink: 0 }}>
          <GroupHead title={g.title} onMenu={g.project ? (e) => projectMenuOf(g.project!, e) : undefined} />
          {g.open.map(({ tab, index }) => (
            <Row
              on={active() === index}
              walked={cursor() === tabKey(tab)}
              mark={tab.kind !== "view" && tab.status() === "needs-you"}
              dot={tab.kind === "view" ? <Icon name="panel" size={14} tone="d" /> : <Dot status={tab.status()} />}
              name={tab.name}
              edit={editing(tab)}
              icon={tab.kind === "view" ? undefined : iconOf(tab)}
              since={tab.kind === "view" ? undefined : <Since tab={tab} />}
              // The model the launcher was started with, when the shell picked it; else the state and the folder.
              sub={tab.kind === "view" ? "view" : (tab.model ?? `${statusWord(tab.status())} · ${where(tab)}`)}
              counts={<Changed tab={tab} />}
              onPress={() => (cursor.set(null), active.set(index))}
              onMenu={tab.kind === "view" ? undefined : (e) => agentMenuOf(tab, p.run, e)}
            />
          ))}
          {g.closed.map((a) => (
            <Row
              dim
              walked={cursor() === `s:${a.name}`}
              dot={<Dot status="idle" />}
              name={a.name}
              icon={savedIcon(a)}
              sub={a.missing ? "folder gone" : `${a.launcher} · ${a.branch ?? base(a.folder)}`}
              subTone={a.missing ? palette.er : undefined}
              onPress={() => pressSaved(a)}
              onMenu={(e) => savedMenu(a, e)}
            />
          ))}
        </View>
      ))}
      {!tabs().length && !saved().length ? (
        <View style={{ padding: 14, gap: 4 }}>
          <Text style={{ color: palette.d2 }}>No agent yet</Text>
          <Text style={{ fontSize: 12.5, color: palette.d }}>Spawn one: it runs in the node and stays when this window closes.</Text>
        </View>
      ) : !query().trim() && !groups().length ? (
        <View style={{ padding: 14, gap: 4 }}>
          <Text style={{ color: palette.d2 }}>No agent running</Text>
          <Text style={{ fontSize: 12.5, color: palette.d }}>Open one of those not running, above, or spawn a new one.</Text>
        </View>
      ) : query().trim() && !groups().length ? (
        <View style={{ padding: 14, gap: 4 }}>
          <Text style={{ color: palette.d2 }}>{`No agent or project matches “${query().trim()}”`}</Text>
          <Text style={{ fontSize: 12.5, color: palette.d }}>{archOpen() ? "Press esc in the search to see them all." : "Press esc in the search, or show the agents not running."}</Text>
        </View>
      ) : null}
    </Scroll>
    </View>
    </>
  );
}

/** `.rail-hint`: the keys the rail takes while one of its rows has the focus. */
function Hint() {
  return (
    <View style={{ height: 20, flexDirection: "row", alignItems: "center", paddingHorizontal: 8, paddingBottom: 6, flexShrink: 0 }}>
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 10.5, color: palette.dd }}>j / k walk · enter open · / search</Text>
    </View>
  );
}

function Spawn(p: { run: (command: string) => void }) {
  return (
    <View style={{ paddingHorizontal: 8, paddingVertical: 6, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      <View
        onPress={() => p.run("new-agent")}
        hoverStyle={{ backgroundColor: ds.priHover }}
        style={{ height: 29, flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 7, borderRadius: 5, backgroundColor: palette.pri, cursor: "pointer" }}
      >
        <Icon name="plus" size={13} color={palette.onPri} />
        <Text style={{ fontSize: 13, fontWeight: "600", color: palette.onPri }}>Spawn</Text>
      </View>
    </View>
  );
}

// ── IDE mode ────────────────────────────────────────────────────────────────────────────────────────────────

function Section(p: { title: string; count: number; shown: () => boolean; toggle: () => void; children: any }) {
  return (
    <View style={{ flexShrink: 0 }}>
      <View onPress={p.toggle} hoverStyle={{ backgroundColor: palette.bar }} style={{ height: 31, marginHorizontal: 6, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, borderRadius: 8, cursor: "pointer" }}>
        <Icon name={p.shown() ? "chevron-down" : "chevron-right"} size={11} tone="dd" />
        <Text style={{ fontWeight: "600", color: palette.ink }}>{p.title}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.dd }}>{String(p.count)}</Text>
      </View>
      {p.shown() ? p.children : null}
    </View>
  );
}

function IdeRow(p: { on?: boolean; walked?: boolean; dim?: boolean; icon?: { glyph: string; color?: string }; dot?: any; name: string; edit?: any; since?: any; sub: string; counts?: any; onPress: () => void; onMenu?: (e: any) => void }) {
  return (
    <View
      onPress={p.onPress}
      onContextMenu={p.onMenu}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{ marginLeft: 14, marginRight: 8, paddingHorizontal: 10, paddingTop: 6, paddingBottom: 7, gap: 3, borderRadius: 8, borderWidth: 1, borderColor: p.on || p.walked ? ds.hair : "transparent", backgroundColor: p.on ? palette.chip : undefined, cursor: "pointer", flexShrink: 0 }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: 7, opacity: p.dim ? 0.55 : 1 }}>
        {p.dot ?? <LauncherIcon icon={p.icon} />}
        {p.edit ?? (
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontSize: 14, fontWeight: "500", color: palette.ink }}>
            {p.name}
          </Text>
        )}
        {p.since}
      </View>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 15, opacity: p.dim ? 0.55 : 1 }}>
        <Icon name="folder" size={11} tone="dd" />
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontSize: 12, color: palette.d }}>
          {p.sub}
        </Text>
        {p.counts}
      </View>
    </View>
  );
}

function IdeAgents(p: { run: (command: string) => void }) {
  const runningOpen = signal(true);
  const stoppedOpen = signal(true);
  const agents = () => tabs().map((tab, index) => ({ tab, index })).filter((x) => x.tab.kind !== "view");
  const running = () => agents().filter((x) => alive(x.tab.status()));
  const stopped = () => agents().filter((x) => !alive(x.tab.status()));
  const closed = () => saved().filter((a) => !agents().some((x) => sameFolder(x.tab.cwd, a.folder)));
  const sub = (cwd: string) => projectOf(cwd)?.name ?? base(cwd);
  const hit = (name: string, folder: string, project?: string) => matches(query(), name, project ?? projectOf(folder)?.name);
  const runningShown = () => running().filter((x) => hit(x.tab.name, x.tab.cwd));
  const stoppedShown = () => stopped().filter((x) => hit(x.tab.name, x.tab.cwd));
  const closedShown = () => closed().filter((a) => hit(a.name, a.folder, a.project));
  const keys = () => [...(runningOpen() ? runningShown() : []), ...(stoppedOpen() ? stoppedShown() : [])].map((x) => tabKey(x.tab)).concat(stoppedOpen() ? closedShown().map((a) => `s:${a.name}`) : []);
  const go = (key: string) => {
    const i = tabs().findIndex((t) => tabKey(t) === key);
    if (i >= 0) return active.set(i);
    const a = closed().find((x) => `s:${x.name}` === key);
    if (a) pressSaved(a);
  };
  return (
    <View style={{ height: agentsH(), flexDirection: "column", flexShrink: 0 }}>
      <View style={{ height: 35, flexDirection: "row", alignItems: "center", gap: 7, paddingLeft: 12, paddingRight: 8, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Icon name="agent" size={15} tone="ac" />
        <Text style={{ fontSize: 12, color: palette.d, letterSpacing: 1.44 }}>AGENTS</Text>
        <View style={{ height: 18, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 6, borderRadius: 9, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
          <View style={{ width: 6, height: 6, borderRadius: 3, backgroundColor: palette.lv }} />
          <Text style={{ fontFamily: ds.mono, fontSize: 10.5, color: palette.d2 }}>{`${running().length}/${agents().length + closed().length}`}</Text>
        </View>
        <View style={{ flexGrow: 1 }} />
        <View tooltip="Filter agents" accessibilityLabel="Search agents" onPress={() => (findOpen() ? (findOpen.set(false), query.set("")) : focusFind())} hoverStyle={{ backgroundColor: palette.bar }} style={{ width: 19, height: 19, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: findOpen() ? palette.chip : undefined, cursor: "pointer" }}>
          <Icon name="search" size={13} tone="d" />
        </View>
        <View tooltip="New agent" onPress={() => p.run("new-agent")} hoverStyle={{ backgroundColor: ds.priHover }} style={{ width: 22, height: 22, borderRadius: 5, backgroundColor: palette.pri, alignItems: "center", justifyContent: "center", cursor: "pointer" }}>
          <Icon name="plus" size={14} color={palette.onPri} />
        </View>
      </View>
      {findOpen() ? (
        <View style={{ paddingTop: 6, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Find boxed />
        </View>
      ) : null}
      <View onKeyDown={walkKeys(keys, go)} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        <View style={{ paddingVertical: 6, gap: 1 }}>
          <Section title="Running" count={running().length} shown={runningOpen} toggle={() => runningOpen.update((v) => !v)}>
            {runningShown().map(({ tab, index }) => (
              <IdeRow on={active() === index} walked={cursor() === tabKey(tab)} icon={iconOf(tab)} dot={iconOf(tab) ? undefined : <Dot status={tab.status()} size={7} />} name={tab.name} edit={editing(tab)} since={<Since tab={tab} />} sub={`${statusWord(tab.status())} · ${sub(tab.cwd)}`} counts={<Changed tab={tab} />} onPress={() => (cursor.set(null), active.set(index))} onMenu={(e) => agentMenuOf(tab, p.run, e)} />
            ))}
          </Section>
          <Section title="Not running" count={stopped().length + closed().length} shown={stoppedOpen} toggle={() => stoppedOpen.update((v) => !v)}>
            {stoppedShown().map(({ tab, index }) => (
              <IdeRow on={active() === index} walked={cursor() === tabKey(tab)} icon={iconOf(tab)} name={tab.name} edit={editing(tab)} sub={`exited · ${sub(tab.cwd)}`} counts={<Changed tab={tab} />} onPress={() => (cursor.set(null), active.set(index))} onMenu={(e) => agentMenuOf(tab, p.run, e)} />
            ))}
            {closedShown().map((a) => (
              <IdeRow dim walked={cursor() === `s:${a.name}`} icon={savedIcon(a)} name={a.name} sub={a.missing ? "folder gone" : (a.project ?? sub(a.folder))} onPress={() => pressSaved(a)} onMenu={(e) => savedMenu(a, e)} />
            ))}
          </Section>
        </View>
      </Scroll>
      </View>
    </View>
  );
}

/** The left view's tabs, over the block the host draws it in (`shell.ts` `viewBlocks`). */
function LeftView() {
  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      <View style={{ height: GRIP, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }} />
      <View style={{ height: RAIL_HEAD, flexDirection: "row", alignItems: "flex-end", paddingHorizontal: 6, flexShrink: 0, backgroundColor: dropTint("left") }}>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <Tabs>
            {leftViews().map((v) => (
              <DragTab region="left" view={v.key}>
                <Tab title={v.title} on={leftView()?.key === v.key} onPress={() => railTab.set(v.key)} />
              </DragTab>
            ))}
          </Tabs>
        </View>
        <View style={{ height: RAIL_HEAD, justifyContent: "center" }}>
          <PaneMore region="left" shown={() => leftView()?.key} row={() => leftViews().map((v) => v.key)} />
        </View>
      </View>
      <View style={{ flexGrow: 1 }} />
    </View>
  );
}

export function Rail(p: { run: (command: string) => void; ask?: Asked }) {
  asked = p.ask;
  shellActs.ask = p.ask;
  loadSaved();
  loadLaunchers();
  // The changed lines every 15 s (each folder no sooner: `raildata.ts`), the time running every second.
  let live = true;
  const again = (f: () => void, ms: number) => setTimeout(() => live && (f(), again(f, ms)), ms);
  poll();
  again(poll, EVERY);
  again(() => now.set(Date.now()), 1000);
  cleanup(() => (live = false));
  // A new or closed tab may be a saved agent's: the list is read again.
  let count = tabs().length;
  effect(() => {
    const n = tabs().length;
    if (n !== count) {
      count = n;
      loadSaved();
      poll();
    }
  });
  return (
    <View style={{ width: railW(), height: body().h, backgroundColor: ds.panel, borderRightWidth: 1, borderColor: ds.hair, flexDirection: "column", flexShrink: 0 }}>
      {mode() === "ide" ? (
        <>
          <IdeAgents run={p.run} />
          {leftView() ? <LeftView /> : null}
        </>
      ) : (
        <>
          <AgentList run={p.run} />
          <Spawn run={p.run} />
          <Hint />
        </>
      )}
    </View>
  );
}
