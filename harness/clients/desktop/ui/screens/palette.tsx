// The command palette (board: `.o-palette`) and the keys' list. Entries are the app's (`listEntries`): the
// shell's commands, the views Layout mode hid, extensions' commands; `run` is the shell's.
import { cleanup, signal, Text, View } from "nsh";
import { Icon, Input, Kbd, Muted, Scroll, ds, focusRing, keyText, keymap, palette, fs } from "@getorrery/app/ui";
import { listEntries, type ListEntry } from "app/panels.js";
import { call, explain, params } from "app/orrery.js";
import { say, screen } from "app/state.js";
import { NO_LEADER, chordOf, chords } from "../keybind.js";
import { COMMANDS } from "../keys.js";
import { openFeedback } from "../feedback-dialog.js";
import { openMigration } from "./migrate.js";
import { openAs } from "../viewing.js";
import { openComments, openNextComment } from "../comments.js";

const shut = () => screen.set(null);
/** The app's entries in the desktop's words: its `new-agent` command opens New session (the id and its key stay). */
const desk = (e: ListEntry): ListEntry => (e.what === "new-agent" ? { ...e, title: "New session" } : e);
/** The desktop's own: the imports from the old Orrery ADE and from cmux (`screens/migrate.tsx`), any time. */
const IMPORT: ListEntry = { key: "", title: "Import from the old Orrery ADE…", what: "migrate", leader: false };
const IMPORT_CMUX: ListEntry = { key: "", title: "Import from cmux…", what: "migrate-cmux", leader: false };
/** The Send feedback dialog (the footer and Settings › About open the same). */
const FEEDBACK: ListEntry = { key: "", title: "Send feedback…", what: "feedback", leader: false };
/** The desktop's log file (`<home>/logs/desktop.log`), in the system's app for it. */
const LOG: ListEntry = { key: "", title: "Open the log file", what: "open-log", leader: false };
/** The file in front: Text and the viewers it can be shown in, one after the other (decision 0212). */
const OPEN_AS: ListEntry = { key: "", title: "Show the file in front another way", what: "open-as", leader: false };
/** The list of every session's comments, and the open one after the last shown (`comments.tsx`); no key of their own. */
const COMMENTS: ListEntry = { key: "", title: "Comments", what: "comments", leader: false };
const NEXT_COMMENT: ListEntry = { key: "", title: "Next open comment", what: "next-comment", leader: false };
const openLog = () =>
  call<{ path: string }>("openLog").then(
    (r) => say(`✓ Opened ${r.path}`),
    (e: unknown) => say(`✗ ${explain(e)}`),
  );
/** Back, Forward and Pin or unpin have no leader key: listed with their chord, when one is set. */
const HISTORY = () => NO_LEADER.map((what): ListEntry => ({ key: chords()[what] ?? "", title: COMMANDS.find(([c]) => c === what)![1], what, leader: false }));

/** The board's palette box, near the top of the window over a scrim; a press outside closes it. */
function Frame(p: { children?: any; foot: string }) {
  return (
    <View onPress={shut} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", paddingTop: 72, backgroundColor: ds.scrim }}>
      <View
        onPress={() => {}}
        style={{ width: 620, maxHeight: 460, flexDirection: "column", backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: 12, overflow: "hidden", boxShadow: ds.shadow }}
      >
        {p.children}
        <View style={{ height: 30, flexDirection: "row", alignItems: "center", paddingHorizontal: 14, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Text style={{ fontSize: 11, color: palette.d }}>{p.foot}</Text>
        </View>
      </View>
    </View>
  );
}

/** `ctrl+space` then the key, or an extension's name. */
function Hint(p: { e: ListEntry }) {
  if (!p.e.key) return null;
  if (!p.e.leader) return <Text style={{ numberOfLines: 1, fontSize: 11, color: palette.d }}>{keyText(p.e.key)}</Text>;
  return (
    <View style={{ flexDirection: "row", gap: 4, alignItems: "center", flexShrink: 0 }}>
      <Kbd k={params.leader} />
      <Kbd k={p.e.key} />
    </View>
  );
}

function Commands(props: { run: (what: string) => void }) {
  const p = { run: (what: string) => (what === "migrate" ? openMigration("old-ade") : what === "migrate-cmux" ? openMigration("cmux") : what === "feedback" ? openFeedback() : what === "comments" ? (shut(), openComments()) : what === "next-comment" ? (shut(), openNextComment()) : what === "open-log" ? (shut(), openLog()) : what === "open-as" ? (shut(), openAs()) : props.run(what)) };
  const q = signal("");
  const pick = signal(0);
  const shown = () => {
    const words = q().trim().toLowerCase();
    return [...listEntries("commands").map(desk), ...HISTORY(), COMMENTS, NEXT_COMMENT, OPEN_AS, IMPORT, IMPORT_CMUX, FEEDBACK, LOG].filter((e) => !words || `${e.title} ${e.key}`.toLowerCase().includes(words));
  };
  // Enter reaches this twice on some backends (the field's submit and the key binding): the first one runs.
  let ran = false;
  const run = () => {
    const e = shown()[pick()];
    if (!e || ran) return;
    ran = true;
    p.run(e.what);
  };
  // `always`: nsh's default `when` leaves non-character keys (arrows, enter, esc) to a focused field.
  cleanup(
    keymap.bind({
      up: () => pick.update((i) => Math.max(0, i - 1)),
      down: () => pick.update((i) => Math.min(shown().length - 1, i + 1)),
      enter: run,
      escape: shut,
    }, { when: "always" }),
  );
  return (
    <Frame foot="↑↓ move  ·  enter run  ·  esc close">
      <View style={{ height: 46, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Icon name="search" />
        <Input
          value={q()}
          autoFocus
          placeholder="Type a command"
          // The agent's terminal is a real control and keeps the keys: the field takes them, again once the
          // screen has settled. Enter keeps them here (a row that runs nothing leaves the field typing).
          ref={(r: any) => {
            for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
          }}
          submitBehavior="submit"
          // The focused field takes Enter as its submit: the key binding below never hears it there.
          onSubmit={run}
          onChange={({ value }: any) => {
            q.set(value);
            pick.set(0);
          }}
          style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 30, fontSize: fs.body, color: palette.ink, placeholderColor: palette.d, backgroundColor: "transparent", borderWidth: 0 }}
        />
      </View>
      <Scroll style={{ flexShrink: 1, paddingVertical: 6 }}>
        <Each of={shown()}>
          {(e: () => ListEntry, i: () => number) => {
            const on = () => pick() === i();
            return (
              <View focusVisibleStyle={focusRing()}
                onPress={() => p.run(e().what)}
                hoverStyle={{ backgroundColor: palette.chip }}
                style={{ height: 34, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, borderLeftWidth: 2, borderColor: on() ? palette.pri : "transparent", backgroundColor: on() ? palette.chip : "transparent", cursor: "pointer", flexShrink: 0 }}
              >
                <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontWeight: "500", color: palette.ink }}>{e().title}</Text>
                <Hint e={e()} />
              </View>
            );
          }}
        </Each>
        {shown().length ? null : <Muted style={{ padding: 14, fontSize: 13 }}>{`No command matches “${q().trim()}”. Esc closes; ? lists the keys.`}</Muted>}
      </Scroll>
    </Frame>
  );
}

/** The keys grouped by what they act on; read-only. */
const GROUP: Record<string, string> = {
  "new-agent": "Sessions", close: "Sessions", "": "Sessions",
  layout: "Views", views: "Views", "pane.next": "Views", "pane.prev": "Views", sidebar: "Views", mode: "Views",
  extensions: "Screens", machines: "Screens", commands: "Screens", keys: "Screens", quit: "Screens", goto: "Screens", settings: "Screens",
};

function Keys() {
  cleanup(keymap.bind({ escape: shut, enter: shut }, { when: "notEditing" }));
  // The leader's keys, then the commands only a direct chord runs (a preset or [keys.bind]).
  const all = [
    ...listEntries("keys").map(desk),
    ...COMMANDS.filter(([what]) => chords()[what] && !what.startsWith("tab-") && !what.endsWith("-tab") && !listEntries("keys").some((e) => e.what === what)).map(([what, title]) => ({ key: "", title, what, leader: false })),
  ];
  const groups = ["Sessions", "Views", "Screens"].map((g) => [g, all.filter((e) => (GROUP[e.what] ?? "Sessions") === g)] as const);
  return (
    <Frame foot="esc close">
      <View style={{ height: 46, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 14, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Text style={{ fontWeight: "600" }}>Keys</Text>
        <Kbd k={params.leader} />
        <Muted style={{ fontSize: 13 }}>{Object.keys(chords()).length ? "then one key, or the chord before it. Every other key goes to the terminal." : "then one key. Every other key goes to the terminal."}</Muted>
      </View>
      <Scroll style={{ flexShrink: 1, paddingVertical: 6 }}>
        {groups.map(([g, list]) => (
          <View style={{ flexShrink: 0 }}>
            <Text style={{ paddingHorizontal: 14, paddingTop: 8, paddingBottom: 4, fontSize: 11, fontWeight: "600", color: palette.d }}>{g}</Text>
            {list.map((e) => (
              <View style={{ height: 30, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 14, flexShrink: 0 }}>
                <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, color: palette.d2 }}>{e.title}</Text>
                {chordOf(e.what, e.key) ? <Kbd k={chordOf(e.what, e.key)!} /> : null}
                {e.key ? <Kbd k={e.key} /> : null}
              </View>
            ))}
          </View>
        ))}
      </Scroll>
    </Frame>
  );
}

export function Palette(p: { kind: "commands" | "keys"; run: (what: string) => void }) {
  return p.kind === "keys" ? <Keys /> : <Commands run={p.run} />;
}
