// Go to (the old ADE's Search Everywhere): a session, a folder, a view, a command or a file, by part of its name
// (a session by its line, folder or directory too, a folder by its description). The palette's box (board: `.o-palette`); the logic is `../goto.ts`.
import { cleanup, computed, List, signal, Text, View } from "nsh";
import { Icon, Input, cutMiddle, ds, keymap, palette, fs } from "@getorrery/app/ui";
import { listEntries } from "app/panels.js";
import { call, explain, params, post } from "app/orrery.js";
import { showInPane, showView } from "app/layout.js";
import { type Answer } from "app/wiring.js";
import { LOCAL, active, alive, base, current, extCommands, hiddenViews, say, screen, tabs, views, viewsHidden, type ViewInfo } from "app/state.js";
import { belowOpen, railOpen, railTab, setMode, sideOpen } from "../shell.js";
import { loadSessions, machineAway, openSession } from "../bits.js";
import { short } from "../raildata.js";
import { folderLine, home, sessions, sessionsIn, shownFolders } from "../sessions.js";
import { sessionsWord } from "../menus.js";
import { accountOf, lineWith } from "../session-menu.js";
import { PREFIXES, awayWord, first, parse, inFolder, folderItem, isHead, move, remember, search, segments, sessionItem, sessionItems, stateWord, type Item, type Kind, type Row } from "../goto.js";
import { StateMark } from "app/catalog/state-mark.js";
import { runOf } from "../spawn.js";
import { placeOf, showFolder } from "../tabs.js";

const shut = () => screen.set(null);
/** What was picked here, newest first: it leads an empty query. Lasts while the app runs. */
let recent: string[] = [];

const ICON: Record<Kind, string> = { session: "terminal", view: "panel", command: "bolt", file: "file", folder: "folder" };
const HEAD_H = 26;
const ROW_H = 34;

const tell = (r: Answer) => {
  if (r.ok) return;
  say(r.refused ? `✗ ${r.refused.why}: ${r.refused.fix}` : `✗ ${r.error ?? "it did not open"}`);
};

/** The files of a folder, as the host lists them (`orrery.files`), or why there are none. */
type Files = { state: "loading" } | { state: "ready"; paths: string[]; capped: boolean } | { state: "none"; why: string };

/** Where a view lives, shown: the rail, a pane, or (a tab, a popup) the shell's `openView`. */
function showViewAt(v: ViewInfo, open?: (key: string) => Answer) {
  if (hiddenViews().includes(v.key)) showView(v.key);
  // A pane is drawn beside an agent's tab only.
  const onAgent = () => {
    if (current()?.kind !== "view") return;
    const i = tabs().findIndex((t) => t.kind !== "view");
    if (i >= 0) active.set(i);
  };
  if (v.place === "pane.left") {
    setMode("ide");
    railOpen.set(true);
    railTab.set(v.key);
  } else if (v.place === "pane.right") {
    onAgent();
    showInPane("right", v.key);
    sideOpen.set(true);
  } else if (v.place === "below") {
    onAgent();
    showInPane("below", v.key);
    belowOpen.set(true);
  } else if (v.place !== "footer") {
    if (open) tell(open(v.key));
    else say(`✗ ${v.title} opens from its pane's tab or the rail for now.`);
  }
}

/** `open-file <path> [folder] [line]`, as a view's `run("open-file")` reaches the Files extension. */
// shortcut: the same checks as wiring.ts `runAsked`'s open-file; call it once Wired exposes it.
export function openFile(path: string, folder: string, line?: number) {
  const opener = extCommands().find((c) => c.name === "open-file");
  if (!opener) return say("✗ No extension here opens files: install Files (Add-ons), then open the file again.");
  if (viewsHidden() || hiddenViews().includes(opener.key))
    return say(`✗ ${opener.ext} is closed, and it is what opens files: show the views again (ctrl+space g), then open the file.`);
  post("viewCommand", { key: opener.key, name: "open-file", args: [path, folder, ...(line ? [String(line)] : [])] });
}

/** A name with its matched letters in the accent. */
function Matched(p: { text: string; hits: number[] }) {
  return (
    <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontWeight: "500", color: palette.ink }}>
      {segments(p.text, p.hits).map((s) => (s.on ? <Text style={{ color: palette.ac, fontWeight: "700" }}>{s.text}</Text> : s.text))}
    </Text>
  );
}

export function GoTo(p: { run: (command: string) => void; open?: (key: string) => Answer }) {
  const q = signal("");
  const pick = signal(-1);
  loadSessions();

  // The focused agent's folder, else the workspace; asked once while the screen is open.
  const t = current();
  const agentTab = t && t.kind !== "view";
  const folder = agentTab ? t.cwd : params.cwd;
  const machine = agentTab ? t.machine : LOCAL;
  const files = signal<Files>({ state: "loading" });
  call<{ paths?: string[]; capped?: boolean }>("files", { folder, machine }).then(
    (r) => files.set({ state: "ready", paths: r?.paths ?? [], capped: !!r?.capped }),
    (e) => files.set({ state: "none", why: explain(e) }),
  );

  const fileItems = computed<Item[]>(() => {
    const f = files();
    return f.state === "ready" ? f.paths.map((path) => ({ kind: "file" as const, id: `file:${path}`, title: path })) : [];
  });
  const items = computed<Item[]>(() => [
    ...sessionItems(sessions(), tabs(), (t) => alive(t.status()), (s, t) => {
      const live = t && alive(t.status());
      const state = live ? runOf(t.status()) : "stopped";
      return sessionItem(s, short(s.dir, home()), state, lineWith(s.name, s, t, state), accountOf(s, t, state), machineAway(live ? t.machine : s.machine)?.name);
    }),
    ...views()
      .filter((v) => v.kind !== "json")
      .map((v) => ({ kind: "view" as const, id: `view:${v.key}`, title: v.title, sub: v.ext })),
    ...listEntries("commands").map((e) => ({ kind: "command" as const, id: `cmd:${e.what}`, title: e.title, sub: e.leader ? `${params.leader} ${e.key}` : e.key })),
    ...fileItems(),
    ...shownFolders().map((f) => folderItem(f, f.view ? "folder · extension" : folderLine(f.name), sessionsIn(f.name).length ? sessionsWord(sessionsIn(f.name).length) : "")),
  ]);
  const rows = computed<Row[]>(() => search(items(), q(), recent));
  // The pick follows the rows: the first one, unless it still points at a row.
  const sel = () => {
    const at = pick();
    return at >= 0 && at < rows().length && !isHead(rows()[at]) ? at : first(rows());
  };

  // Enter reaches this twice on some backends (the field's submit and the key binding): the first one goes.
  let went = false;
  const go = (r: Row | undefined) => {
    if (!r || isHead(r) || went) return;
    went = true;
    const { item } = r;
    recent = remember(recent, item.id);
    const id = item.id.slice(item.id.indexOf(":") + 1);
    shut();
    switch (item.kind) {
      case "session":
        return openSession(id);
      case "view": {
        const v = views().find((x) => x.key === id);
        return v ? showViewAt(v, p.open) : say(`✗ No view ${id}: is its extension installed?`);
      }
      case "command":
        return p.run(id);
      case "file":
        return openFile(inFolder(folder, id), folder);
      // A folder: shown, as a press on it in the sidebar (UX A26); New session in it is its strip's or its menu's.
      case "folder":
        return showFolder(id);
    }
  };

  // The list scrolls only when the pick leaves what is shown.
  let list: any;
  let shown = { lo: 0, hi: -1 };
  // The list goes while nothing matches: its old ref may be gone.
  const scroll = (o: { index: number; viewPosition?: number }) => {
    try {
      list?.scrollToIndex?.(o);
    } catch {}
  };
  const step = (by: 1 | -1) => {
    const at = move(rows(), sel(), by);
    pick.set(at);
    if (at < shown.lo) scroll({ index: isHead(rows()[at - 1]) ? at - 1 : at, viewPosition: 0 });
    else if (at > shown.hi) scroll({ index: at, viewPosition: 1 });
  };
  // `always`: nsh's default `when` leaves non-character keys (arrows, enter) to a focused field.
  cleanup(
    keymap.bind({
      up: () => step(-1),
      down: () => step(1),
      "ctrl+p": () => step(-1),
      "ctrl+n": () => step(1),
      enter: () => go(rows()[sel()]),
    }, { when: "always" }),
  );
  cleanup(keymap.bind({ escape: shut }, { when: "always" }));

  const height = () => Math.min(380, rows().reduce((h, r) => h + (isHead(r) ? HEAD_H : ROW_H), 12));
  const filesLine = () => {
    const f = files();
    if (!parse(q()).text || parse(q()).only) return null;
    if (f.state === "loading") return `Reading the files of ${base(folder)}…`;
    if (f.state === "none") return `Files are not listed here yet (${f.why}). Open them from the Files view.`;
    if (f.capped) return `Only the first ${f.paths.length.toLocaleString()} files of ${base(folder)} are searched.`;
    return null;
  };

  return (
    <View onPress={shut} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", paddingTop: 72, backgroundColor: ds.scrim }}>
      <View
        onPress={() => {}}
        style={{ width: 640, maxHeight: 520, flexDirection: "column", backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: 12, overflow: "hidden", boxShadow: ds.shadow }}
      >
        <View style={{ height: 46, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Icon name="search" />
          <Input
            value={q()}
            autoFocus
            placeholder="Go to a session, a folder, a view, a command or a file"
            // The agent's terminal is a real control and keeps the keys: the field takes them, again once the
            // screen has settled. Enter keeps them here (a row that runs nothing leaves the field typing).
            ref={(r: any) => {
              for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
            }}
            submitBehavior="submit"
            // The focused field takes Enter as its submit: the key binding below never hears it there.
            onSubmit={() => go(rows()[sel()])}
            onChange={({ value }: any) => {
              q.set(value);
              pick.set(-1);
              scroll({ index: 0 });
            }}
            style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 30, fontSize: fs.body, color: palette.ink, placeholderColor: palette.d, backgroundColor: "transparent", borderWidth: 0 }}
          />
        </View>
        {rows().length ? (
          <List
            ref={(r: any) => (list = r)}
            each={rows()}
            keyExtractor={(r: Row) => (isHead(r) ? `head:${r.kind}` : r.item.id)}
            onViewableItemsChange={(info: { viewableItems: { index: number }[] }) => {
              const at = info.viewableItems.map((v) => v.index);
              shown = at.length ? { lo: Math.min(...at), hi: Math.max(...at) } : { lo: 0, hi: -1 };
            }}
            style={{ height: height(), flexShrink: 0, paddingVertical: 6 }}
          >
            {(r: () => Row, i: () => number) => {
              const on = () => sel() === i();
              const hit = () => r() as { item: Item; hits: number[] };
              // Cells are recycled across heads and rows: the choice is made in the JSX, so it follows the cell.
              return (
                <View style={{ flexShrink: 0 }}>
                  {isHead(r()) ? (
                    <Text style={{ height: HEAD_H, paddingHorizontal: 14, paddingTop: 9, fontSize: fs.tag, fontWeight: "600", color: palette.d }}>{(r() as { head: string }).head}</Text>
                  ) : (
                    <View
                      onPress={() => go(r())}
                      onMouseEnter={() => pick.set(i())}
                      style={{ height: ROW_H, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, borderLeftWidth: 2, borderColor: on() ? palette.pri : "transparent", backgroundColor: on() ? palette.chip : "transparent", cursor: "pointer" }}
                    >
                      <Icon name={(hit().item.kind === "folder" && placeOf(hit().item.title)?.icon) || ICON[hit().item.kind]} size={14} tone={on() ? "ac" : "d"} />
                      <Matched text={hit().item.title} hits={hit().hits} />
                      <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d }}>{hit().item.sub ?? ""}</Text>
                      {hit().item.away ? <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 12, color: palette.at }}>{awayWord(cutMiddle(hit().item.away!, 24))}</Text> : null}
                      {/* A session's state: the window's one mark and its word (UX A26). */}
                      {hit().item.state ? <StateMark state={() => hit().item.state} /> : null}
                      {hit().item.state ? <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 12, color: palette.d }}>{stateWord(hit().item.state!)}</Text> : null}
                    </View>
                  )}
                </View>
              );
            }}
          </List>
        ) : (
          <Text style={{ padding: 14, fontSize: 13, color: palette.d }}>{`Nothing matches “${q().trim()}”`}</Text>
        )}
        {filesLine() ? <Text style={{ numberOfLines: 1, paddingHorizontal: 14, paddingBottom: 8, fontSize: 12, color: palette.d }}>{filesLine()}</Text> : null}
        <View style={{ height: 30, flexDirection: "row", alignItems: "center", paddingHorizontal: 14, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Text style={{ numberOfLines: 1, fontSize: fs.tag, color: palette.d }}>{PREFIXES}</Text>
        </View>
      </View>
    </View>
  );
}
