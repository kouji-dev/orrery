// The left rail (board `proposal-folder-tabs` in `design/desktop/desktop.dc.html`, decision 0179): the folders in their
// groups (decision 0223, `pins.ts`), one line each; a press brings a folder in front, its sessions are tabs in the strip (`strip.tsx`). Icons only: one plate per
// folder. A session's state is `lifecycle.ts`'s. Every change goes through the store (`sessions.ts`); where a drag
// lands is `raildata.ts`'s.
import { cleanup, computed, effect, signal, untracked, Scroll, Text, View } from "nsh";
import { Button, Icon, IconButton, Input, Tip, ds, focusRing, keymap, palette, tip, fs, radius } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { say, screen, tabs } from "app/state.js";
import { StateMark } from "app/catalog/state-mark.js";
import { RAIL_HEAD, RAIL_ICONS, TOP, body, followRail, motion, narrow, overlay, railDraw, railFullW, railIcons as icons, railOpen, railShownW, railW, settleRail } from "./shell.js";
import { NameField, loadLaunchers, loadSessions, markOf, popup, sessionsFailed, shellActs, type Asked } from "./bits.js";
import { dropFolder, keep, sameDrop, step, type Drop, type Spot } from "./raildata.js";
import { groupsOf, rankOf } from "./pins.js";
import { agentOffer, describeWith } from "./describe.js";
import { writerOf } from "./lines.js";
import { caretMenu, folderMenu, placeMenu, sessionsWord, type Entry } from "./menus.js";
import { act, draft, drawnFolders, folderLine, folderOf, folders, foldersGrouped, load, loaded, moveFolder, moveSession, removeFolder, removeSession, saveFolder, saveSession, sessionFolders, sessions, sessionsIn, shownFolders, type Session } from "./sessions.js";
import { offerUndo, stateOf } from "./lifecycle.js";
import { askExts, deletePlace, inPlace, kindOf, liveTabs, pinFolder, placeOf, sessionFront, showFolder, shownFolder } from "./tabs.js";
import { strongest } from "./spawn.js";
import { agentTitle, typeLine, writeAgain } from "./session-menu.js";
import { Sections, describing, rowH } from "./sidebar.js";
import { GROUP_HEAD } from "./sidebardata.js";
import { followWorking, turn } from "./strip.js";

const fail = (e: unknown) => say(`✗ ${explain(e)}`);
/** New session and New session here open the one dialog (the screen keeps its old name). */
const dialog = (d: { folder?: string }) => {
  draft.set(d);
  screen.set("new-agent");
};

// ── The rail's own state: kept here, not in a component (the rail is drawn again when the theme changes) ─────────

const query = signal("");
/** The filter shows in the header's place. */
const filtering = signal(false);
/** The list's box: a drag gives it the keys (Esc), and so does the filter when it leaves. */
let listField: any;
/** The filter, opened on what was typed (a letter, or nothing for `/` and its button). */
function startFilter(typed: string) {
  query.set(typed);
  cursor.set(null);
  filtering.set(true);
}
/** Esc or ✕: the filter clears and leaves; the list has the keys again. */
function stopFilter(focus = true) {
  query.set("");
  filtering.set(false);
  if (focus) setTimeout(() => listField?.focus?.(), 0);
}
/** The folder j / k walked to. */
const cursor = signal<string | null>(null);
/** The folder whose name is being typed in place. */
const renaming = signal<string | null>(null);
/** New folder's field, last in the list. */
const adding = signal(false);

/** The groups shown (the filter keeps a folder whose name or one of its sessions' names has it). */
const groups = computed(() => groupsOf(keep(shownFolders(), sessions(), icons() ? "" : query(), folderOf), foldersGrouped()));
/** The folders shown, in order. */
const lists = computed(() => groups().flatMap((g) => g.folders.map((f) => f.name)));
/** What the list draws, top to bottom: a group's name (`head`, with how many folders it has) and its rows. One keyed list, so only the rows in view are made. */
interface Drawn {
  name: string;
  head?: true;
  n: number;
}
const entries = computed((): Drawn[] => {
  const out = groups().flatMap((g): Drawn[] => [...(g.name ? [{ name: g.name, head: true as const, n: g.folders.length }] : []), ...g.folders.map((f) => ({ name: f.name, n: 0 }))]);
  // New folder's field is under Others, also when it is the first there.
  return adding() && foldersGrouped() && !groups().some((g) => g.name === "Others") ? [...out, { name: "Others", head: true, n: 0 }] : out;
});
const entryKey = (e: Drawn) => (e.head ? `\n${e.name}` : e.name);

/** Saves a name typed in place: null once saved, or the host's words (said, and the field stays). */
function rename(was: string, typed: string): Promise<string | null> {
  const name = typed.trim();
  if (!name || name === was) return Promise.resolve(null);
  return saveFolder(name, was).then(
    () => {
      cursor.set(name);
      return null;
    },
    (e) => {
      const why = explain(e);
      say(`✗ ${why}`);
      return why;
    },
  );
}

function deleteFolder(name: string) {
  const row = rowNamed(name);
  if (row?.view)
    return void deletePlace(name).then((undo) => void (undo && offerUndo(`Deleted folder ${name} · its page closed`, () => void undo().then(() => say(`✓ ${name} is back, with its page`), fail))), fail);
  const at = folders().findIndex((f) => f.name === name);
  const line = descriptionOf(name);
  const after = folders()[at + 1]?.name ?? null;
  const moved = sessionsIn(name).map((s) => s.name);
  removeFolder(name).then(() => {
    // Undo puts the folder back where it was, its description, its no to its agent's lines, its accounts, and its sessions in their order.
    const undo = () =>
      saveFolder(name, undefined, line || undefined, row?.ask, row?.account)
        .then(() => (after ? moveFolder(name, after) : null))
        .then(() => moved.reduce<Promise<unknown>>((p, s) => p.then(() => moveSession(s, name, null)), Promise.resolve()))
        .then(() => say(`✓ ${name} is back, with its sessions`), fail);
    offerUndo(`Deleted folder ${name} · ${sessionsWord(moved.length)} moved to home`, undo);
  }, fail);
}

/** `Web page` in a sentence: `web page`; an acronym stays. */
const inWords = (title: string) => title.replace(/^\p{Lu}(?=\p{Ll})/u, (c) => c.toLowerCase());
/** Add-ons' Loaded switch for the extension that fills `view`: at once with Undo, but its open panes and unsaved items ask first. */
function turnOff(view: string) {
  const ext = view.split(":")[0];
  const title = extTitle(view);
  const set = (enabled: boolean) => call("extEnabled", { id: ext, enabled });
  const off = () => void set(false).then(() => void offerUndo(`${title} is off · Add-ons turns it on again`, () => void set(true).then(() => say(`✓ ${title} is on again`), fail), "Undo", "Dismiss · it stays off"), fail);
  const beside = liveTabs().filter((t) => !inPlace(t)).flatMap((t) => t.panes.filter((x) => x.kind?.startsWith(`${ext}:`)));
  const kinds = new Set(beside.map((x) => kindOf(x.kind)?.title ?? "Pane"));
  const what = kinds.size === 1 ? inWords([...kinds][0]) : "pane";
  const one = beside.length === 1;
  const more = beside.length ? `${beside.length} ${what}${one ? "" : "s"} beside your sessions close${one ? "s" : ""} too.` : "";
  askExts([ext], { title: `Turn off ${title}?`, yes: "Turn off", more, last: "Add-ons turns it on again." }, off);
}

const rowNamed = (name: string) => folders().find((f) => f.name === name);
/** The extension's name, as Add-ons has it. */
const extTitle = (view: string) => kindOf(view)?.extTitle ?? view.split(":")[0];
/** A place's icon, its extension's; undefined: a folder of sessions. */
export const placeIcon = (name: string): string | undefined => {
  const p = placeOf(name);
  return p ? (p.icon ?? "panel") : undefined;
};
/** Tracked: a row, a plate's tooltip and the menu follow a pin. */
const isPinned = (name: string) => !!rowNamed(name)?.pinned;

const descriptionOf = (name: string) => rowNamed(name)?.description ?? "";
/** A place says whose it is in one line. */
const placeTip = (name: string) => [`${name} · extension${isPinned(name) ? " · pinned" : ""}`, descriptionOf(name)].filter(Boolean).join("\n");
/** A folder's tooltip: its name, its line, `more`, and who wrote the line when an agent did. */
const folderTip = (name: string, more = "") => {
  const f = rowNamed(name);
  return f?.view ? placeTip(name) : [name, folderLine(name), more, writerOf({ own: f?.description, written: f?.written, writtenBy: agentTitle(f?.writtenBy) }, folderLine(name))].filter(Boolean).join("\n");
};
/** The top bar's small tab shows no name and no count: its tooltip has them. */
export const smallTip = (name: string) => (placeIcon(name) ? placeTip(name) : `${name} · ${sessionsWord(sessionsIn(name).length)} · pinned`);

/** What is typed in a folder's row (a name, a description) needs that row on screen: false, with how to get it, when no full row is drawn. */
function rowShown(name: string, what: string, then: string): boolean {
  if (narrow() || icons()) {
    say(`✗ ${name} is ${what} in its row: ${narrow() ? "widen the window" : "show the full sidebar (the bar's Sidebar button)"}, then ${then}.`);
    return false;
  }
  if (!lists().includes(name)) stopFilter(false);
  return true;
}
/** One field at a time. */
function renameHere(name: string) {
  describing.set(null);
  renaming.set(name);
}
const renameFrom = (name: string) => rowShown(name, "renamed", "press F2 on it") && renameHere(name);
function describeFrom(name: string) {
  if (!rowShown(name, "described", "pick Description… again")) return;
  renaming.set(null);
  describing.set(name);
}

/** The key a duplicate is by, as the import keys them (`sessions.rs` `plan`): the same folder and launcher, and the same account: another one's conversations are not in it. Shells have none. */
const dupKey = (s: Session) => (s.run && s.dir ? `${s.run}\n${s.account ?? ""}\n${s.dir.replace(/\\/g, "/").replace(/\/+$/, "")}` : null);

/**
 * Removes the sessions in `name` that repeat an earlier one's key, the later ones; Undo saves them back. A duplicate with
 * a tab open stays: its tab's own menu closes it first (closing ends its terminal, which Undo cannot bring back).
 */
function removeDuplicates(name: string) {
  const seen = new Set<string>();
  const dups: Session[] = [];
  let kept = 0;
  for (const s of rowsOf(name)) {
    const k = dupKey(s);
    if (k === null) continue;
    if (!seen.has(k)) seen.add(k);
    else if (tabs().some((t) => t.kind !== "view" && t.name === s.name)) kept++;
    else dups.push(s);
  }
  if (!dups.length) return say(kept ? `✗ ${sessionsWord(kept)} in ${name} repeat another but have a tab open: close the tab, then try again` : `✓ ${name} has no duplicate sessions`);
  const undo = () =>
    dups.reduce<Promise<unknown>>((p, s) => p.then(() => saveSession(s)), Promise.resolve()).then(() => say(`✓ ${sessionsWord(dups.length)} back in ${name}`), fail);
  dups.reduce<Promise<unknown>>((p, s) => p.then(() => removeSession(s.name)), Promise.resolve()).then(
    () => offerUndo(`Removed ${sessionsWord(dups.length)} that repeat another in ${name}${kept ? ` · ${sessionsWord(kept)} with a tab open kept` : ""}`, undo),
    fail,
  );
}

// The menu (`menus.ts` says which items): the kit's drawn menu, at the pointer (`bits.tsx`'s `popup`); the top bar's folder tabs use it too.
export function folderMenuOf(name: string, e?: any) {
  const f = rowNamed(name);
  const view = f?.view;
  const offer = agentOffer();
  popup(
    view
      ? placeMenu({ title: extTitle(view), only: folders().filter((x) => x.view === view).length === 1, pinned: f.pinned, workspace: f.workspace })
      : folderMenu(name, { pinned: f?.pinned, workspace: f?.workspace, agent: offer && { ...offer, off: f?.ask === false, own: !!f?.description } }),
    (id) => {
      if (id === "new-here") dialog({ folder: name });
      else if (id === "rename") renameFrom(name);
      else if (id === "describe") describeFrom(name);
      else if (id === "write") void describeWith(() => writeAgain(name));
      else if (id === "lines") void call("setting", { key: ["folders", name, "ask"], value: String(f?.ask === false) }).then(load).catch(fail);
      else if (id === "turn-off") turnOff(view!);
      else if (id === "pin") void pinFolder(name, true);
      else if (id === "unpin") void pinFolder(name, false);
      else if (id === "dedupe") removeDuplicates(name);
      else if (id === "delete") deleteFolder(name);
    },
    e,
  );
}
const caret = (e?: any) =>
  popup(caretMenu(), (id) => (id === "folder" ? adding.set(true) : act.quick ? act.quick() : say("✗ This window cannot start a shell yet: reopen the window, then try again.")), e, { w: 24, h: 24 });

// ── Drag: pointer-based (HTML5 drag never fires here); the rows are measured when one starts ──────────────────────

/** Every folder row a drag can land on, by name: its view, measured when a drag starts. */
const spots = new Map<string, any>();
const spot = (name: string) => (r: any) => (r ? spots.set(name, r) : spots.delete(name));
let measured: Spot[] = [];
/** The last measuring asked for: a release waits for it (a short drag can end before the rows are measured). */
let measuring: Promise<void> = Promise.resolve();
const measure = () =>
  Promise.all(
    shownFolders().map((f) =>
      Promise.resolve(spots.get(f.name)?.measure?.()).then(
        (m: any) => (m?.pagePosition ? { name: f.name, y: m.pagePosition.y, h: m.bounds?.size?.height ?? 0, rank: rankOf(f) } : null),
        () => null,
      ),
    ),
  ).then((l) => void (measured = l.filter((x): x is Spot => !!x && x.h > 0)));

const dragged = signal<string | null>(null);
const pointer = signal({ x: 0, y: 0 });
// Every row reads it: a move over the same half of the same row wakes none.
const target = signal<Drop | undefined>(undefined, { equals: sameDrop });
const pointOf = (e: any) => ({ x: Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), y: Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0) });

/** What a release here would do; undefined when it lands nowhere (past the rail's edge, on itself, in a group that is not its own). */
const landing = (name: string, at: { x: number; y: number }) => (at.x >= 0 && at.x < railW() ? dropFolder(measured, at.y, name) : undefined);
function aim() {
  const d = dragged();
  if (d) target.set(landing(d, pointer()));
}

/** Wraps a row that drags past 6 points; under that it stays a press. Esc or a release on nothing moves nothing. */
function Draggable(p: { name: string; children: any }) {
  let close: (() => void) | null = null;
  let unbind: (() => void) | null = null;
  const end = (drop: boolean) => {
    const d = dragged();
    const at = pointer();
    dragged.set(null);
    target.set(undefined);
    close?.();
    unbind?.();
    close = unbind = null;
    if (!drop || !d) return;
    // Where it lands is read once the rows are measured, never from what the moves saw before that.
    void measuring.then(() => {
      const to = landing(d, at);
      if (to?.pinned !== undefined) void pinFolder(d, to.pinned, to);
      else if (to) moveFolder(d, to.before).catch(fail);
    });
  };
  return (
    <View
      onMoveShouldSetResponder={(_e: any, g: any) => Math.hypot(g?.dx ?? 0, g?.dy ?? 0) > 6}
      onResponderTerminationRequest={() => false}
      onResponderGrant={(e: any) => {
        pointer.set(pointOf(e));
        dragged.set(p.name);
        // The views leave the screen while it drags: the pointer stays over the shell's own points.
        close = overlay();
        unbind = keymap.bind({ escape: () => end(false) }, { when: "always" });
        listField?.focus?.();
        measuring = measure();
        void measuring.then(aim);
        // True: the scroll view around keeps out of the drag.
        return true;
      }}
      onResponderMove={(e: any) => {
        pointer.set(pointOf(e));
        aim();
      }}
      onResponderRelease={() => end(true)}
      onResponderTerminate={() => end(false)}
      style={{ flexShrink: 0, opacity: dragged() === p.name ? 0.45 : 1 }}
    >
      {p.children}
    </View>
  );
}

/** What follows the pointer: the folder's name, and what a release here does. */
function Ghost() {
  return (
    <View
      style={{
        position: "fixed",
        left: dragged() ? pointer().x + 12 : -8192,
        top: pointer().y + 8,
        height: 26,
        flexDirection: "row",
        alignItems: "center",
        gap: 7,
        paddingHorizontal: 9,
        borderRadius: radius.sm,
        borderWidth: 1,
        borderColor: ds.hair2,
        backgroundColor: ds.elev,
        boxShadow: ds.shadow,
      }}
    >
      <Icon name={placeIcon(dragged() ?? "") ?? "folder"} size={12} tone="d" />
      <Text style={{ numberOfLines: 1, fontSize: fs.meta, fontWeight: "500", color: palette.ink }}>{dragged() ?? ""}</Text>
      <Text style={{ numberOfLines: 1, fontSize: fs.badge, color: palette.ac }}>{!target() ? "" : target()!.pinned === undefined ? "move here" : target()!.pinned ? "pin here" : "unpin here"}</Text>
    </View>
  );
}

/** The insertion line above or under the row a drag is over. */
const Line = (p: { name: string }) => (
  <View style={{ position: "absolute", left: 6, right: 6, ...(target()?.below ? { bottom: -1 } : { top: -1 }), height: 2, borderRadius: radius.pill, backgroundColor: target()?.over === p.name ? palette.pri : "transparent" }} />
);

/** A group's name over its rows: read by a screen reader with its count, never pressed or walked to. */
const GroupHead = (p: { name: string; n: () => number }) => (
  <View accessibilityLabel={[p.name, p.n() && `${p.n()} folder${p.n() === 1 ? "" : "s"}`].filter(Boolean).join(", ")} style={{ height: GROUP_HEAD, paddingHorizontal: 14, paddingBottom: 4, justifyContent: "flex-end", flexShrink: 0 }}>
    <Text style={{ numberOfLines: 1, fontSize: fs.tag, fontWeight: "600", color: palette.d }}>{p.name}</Text>
  </View>
);

// ── The rows (board `.ss-fold` in `data-layout="folders"`: one line of 28, two of 44 once a folder is described) ──

/** The row under the pointer: its ⋯ shows. */
const hovered = signal<string | null>(null);
const hoverOn = (key: string) => ({ onMouseEnter: () => hovered.set(key), onMouseLeave: () => hovered() === key && hovered.set(null) });
const rowsOf = sessionsIn;
/** The number at a row's end: its sessions, or what a place's page says of itself (its badge). */
const numberOf = (name: string) => (placeIcon(name) ? (placeOf(name)?.page?.badge ?? "") : String(rowsOf(name).length));
/** A row's second line: a folder's line; a place's description, else its extension when the name is another. */
function underName(name: string): string {
  const view = rowNamed(name)?.view;
  return view ? descriptionOf(name) || (extTitle(view) === name ? "" : extTitle(view)) : folderLine(name);
}
/** A folder in words for a screen reader, all of it: its line, its number, its pin and who waits in it are drawn small or as shapes. */
function folderSays(name: string): string {
  const rows = rowsOf(name);
  const need = rows.filter((s) => stateOf(s.name) === "needs-you").length;
  return [`Folder ${name}`, underName(name), rows.length ? sessionsWord(rows.length) : placeIcon(name) && numberOf(name), isPinned(name) && "pinned", need && `${need} need${need === 1 ? "s" : ""} you`].filter(Boolean).join(", ");
}

/** A state's mark at the plate's corner (board `.ss-fdot`): the window's one mark (`StateMark`), turning while a
 *  session works (still under reduced motion). Its label says the state without colour. */
const Mark = (p: { run: () => ReturnType<typeof markOf>; at: number }) => <StateMark state={p.run} at={p.at} angle={() => (motion() ? turn() : null)} />;

/** The folder's plate (board `.ss-finit`): its initial (a place, its extension's icon and no state), and its sessions' strongest state at its corner. The top bar's small pinned tab draws it too. */
export function Plate(p: { name: string; at: number }) {
  const run = () => strongest(rowsOf(p.name).map((s) => markOf(s.name)));
  return (
    <View style={{ width: 20, height: 18, alignItems: "center", justifyContent: "center", borderWidth: 1, borderTopWidth: 3, borderColor: ds.hair2, borderRadius: radius.xs, backgroundColor: palette.chip, flexShrink: 0 }}>
      {placeIcon(p.name) ? <Icon name={placeIcon(p.name)!} size={11} tone="d" /> : <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, fontWeight: "600", color: palette.d2 }}>{p.name.slice(0, 1).toUpperCase()}</Text>}
      <Mark run={run} at={p.at} />
    </View>
  );
}

/** The ⋯ that opens a row's menu: over the row's right end, 24 square, on the row's own fill so the name ends under it. */
const More = (p: { label: string; bg: () => string | undefined; onPress: (e?: any) => void }) => (
  <View style={{ position: "absolute", right: 1, top: 1, borderRadius: radius.sm, backgroundColor: p.bg() }}>
    <IconButton icon="more" size="sm" title={p.label} label={p.label} onPress={p.onPress} />
  </View>
);

/** A press brings the folder in front and gives the rail the keys; a double press renames it. */
function pressFolder(name: string, e: any, last: { at: number }) {
  const now = Date.now();
  const twice = Number(e?.clicks ?? 1) >= 2 || now - last.at < 400;
  last.at = now;
  cursor.set(name);
  // The rail has the keys now: j / k walk on from here, a letter filters.
  listField?.focus?.();
  if (twice) renameHere(name);
  else showFolder(name);
}

/** A folder's row: plate, name, session count, and under them its line in a list of two-line rows; the one in front is tinted; its ⋯ shows under the pointer. */
function FolderRow(p: { name: string }) {
  const editing = () => renaming() === p.name;
  const tall = () => rowH() > 28;
  const shown = () => shownFolder() === p.name;
  const bg = () => (shown() ? palette.sel : undefined);
  const last = { at: 0 };
  return (
    <View ref={spot(p.name)} style={{ flexShrink: 0 }}>
      <Line name={p.name} />
      <View
        accessibilityLabel={folderSays(p.name)}
        // The only place of its line in a one-line row; the whole of it where the row cuts it.
        tooltip={tip(folderTip(p.name))}
        accessibilityState={{ selected: shown() }}
        onPress={(e: any) => pressFolder(p.name, e, last)}
        onContextMenu={(e: any) => folderMenuOf(p.name, e)}
        {...hoverOn(p.name)}
        hoverStyle={{ backgroundColor: shown() ? palette.sel : palette.bar }}
        focusVisibleStyle={focusRing()}
        style={{
          height: rowH(),
          marginHorizontal: 6,
          paddingLeft: 8,
          paddingRight: 8,
          flexDirection: "row",
          alignItems: "center",
          gap: 10,
          borderRadius: radius.sm,
          backgroundColor: bg(),
          // The keyboard cursor is the focus ring (UX C22); hover alone stays a fill.
          ...(cursor() === p.name ? focusRing() : {}),
          cursor: "pointer",
        }}
      >
        <Plate name={p.name} at={-5} />
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <View style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 10 }}>
            <View style={{ flexDirection: "row", alignItems: "center", flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
              {editing() ? (
                <NameField name={p.name} label="The folder's name" save={(v) => rename(p.name, v)} done={() => renaming.set(null)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, fontSize: fs.meta }} />
              ) : (
                <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.meta, fontWeight: shown() ? "500" : "400", color: shown() ? palette.ink : palette.d2 }}>{p.name}</Text>
              )}
            </View>
            {/* A pinned place: the others say it by their group. */}
            {!editing() && placeIcon(p.name) && isPinned(p.name) ? <Icon name="pin" size={12} tone="d" /> : null}
            {editing() || !numberOf(p.name) ? null : <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: palette.d, flexShrink: 0 }}>{numberOf(p.name)}</Text>}
          </View>
          {describing() === p.name ? (
            <NameField name={descriptionOf(p.name)} label="The folder's description" save={(v) => typeLine({ folder: p.name }, descriptionOf(p.name), v)} done={() => describing.set(null)} style={{ height: 18, marginVertical: -1 }} />
          ) : tall() && underName(p.name) ? (
            <Text style={{ numberOfLines: 1, lineHeight: 16, fontSize: fs.badge, color: palette.d }}>{underName(p.name)}</Text>
          ) : null}
        </View>
        {!editing() && hovered() === p.name ? <More label={`Folder ${p.name}`} bg={() => bg() ?? palette.bar} onPress={(e) => folderMenuOf(p.name, e)} /> : null}
      </View>
    </View>
  );
}

/** New folder: last, its name typed in place; Enter saves it. */
function NewFolder() {
  const save = (typed: string): Promise<string | null> => {
    const name = typed.trim();
    if (!name) return Promise.resolve(null);
    return saveFolder(name).then(
      () => null,
      (e) => {
        const why = explain(e);
        say(`✗ ${why}`);
        return why;
      },
    );
  };
  return (
    <View style={{ height: rowH(), marginHorizontal: 6, paddingLeft: 8, paddingRight: 8, flexDirection: "row", alignItems: "center", gap: 10, flexShrink: 0 }}>
      <Icon name="folder" size={14} tone="dd" />
      <NameField name="" label="The new folder's name" save={save} done={() => adding.set(false)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, fontSize: fs.meta }} />
    </View>
  );
}

// ── Icons only (board `compact-rail`): one plate per folder, 48 wide ──────────────────────────────────────────

function IconFolder(p: { name: string }) {
  const shown = () => shownFolder() === p.name;
  return (
    <Tip text={folderTip(p.name, [rowsOf(p.name).length && sessionsWord(rowsOf(p.name).length), isPinned(p.name) && "pinned"].filter(Boolean).join(" · "))}>
      <View
        accessibilityLabel={folderSays(p.name)}
        accessibilityState={{ selected: shown() }}
        onPress={() => (cursor.set(p.name), showFolder(p.name))}
        onContextMenu={(e: any) => folderMenuOf(p.name, e)}
        hoverStyle={{ backgroundColor: shown() ? palette.sel : palette.bar }}
        focusVisibleStyle={focusRing()}
        style={{ width: 36, height: 28, marginHorizontal: 6, marginTop: 4, alignItems: "center", justifyContent: "center", borderRadius: radius.sm, backgroundColor: shown() ? palette.sel : undefined, ...(cursor() === p.name ? focusRing() : {}), cursor: "pointer", flexShrink: 0 }}
      >
        <Plate name={p.name} at={-6} />
      </View>
    </Tip>
  );
}

function IconList() {
  return (
    <View focusable ref={(r: any) => (listField = r)} onKeyDown={walk} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        <View style={{ paddingVertical: 4, flexShrink: 0 }}>
          {/* Between two groups, a line in place of the second one's name. */}
          <Each of={entries().slice(entries()[0]?.head ? 1 : 0)} key={entryKey}>
            {(e: () => Drawn) => {
              const { name, head } = untracked(e);
              return head ? <View style={{ height: 1, width: 20, marginLeft: 14, marginTop: 6, marginBottom: 2, backgroundColor: ds.hair2, flexShrink: 0 }} /> : <IconFolder name={name} />;
            }}
          </Each>
        </View>
      </Scroll>
    </View>
  );
}

/** What the list says when it has nothing to show: none yet, none read, or none matching the filter. */
function Nothing() {
  const lines = (): string[] | null => {
    if (sessionsFailed()) return ["The folders could not be read", sessionsFailed()!];
    if (!loaded() || adding()) return null;
    if (!sessionFolders().length) return ["No folders yet"];
    if (query().trim() && !lists().length) return [`No folder or session matches “${query().trim()}”`];
    return null;
  };
  return (
    <View style={{ flexShrink: 0 }}>
      {lines() ? (
        <View style={{ paddingHorizontal: 14, paddingVertical: 10, gap: 4 }}>
          <Text style={{ color: palette.d2 }}>{lines()![0]}</Text>
          {lines()![1] ? <Text style={{ fontSize: fs.badge, color: palette.d }}>{lines()![1]}</Text> : null}
        </View>
      ) : null}
    </View>
  );
}

/**
 * While the rail has the keys: j / k (or the arrows) walk the folders shown, Enter brings one in front, `/` or
 * another letter starts the filter (the full rail).
 */
function walk(event: any) {
  const e = event?.nativeEvent ?? event;
  const m = e?.modifiers ?? {};
  if (m.control || m.alt || m.platform || renaming() || describing() || adding()) return;
  const at = cursor() ?? shownFolder();
  const k = String(e?.key ?? "");
  const by = k === "j" || k === "ArrowDown" ? 1 : k === "k" || k === "ArrowUp" ? -1 : 0;
  if (by) cursor.set(step(lists(), at, by));
  else if (!icons() && (k === "/" || /^[a-z0-9]$/i.test(k))) startFilter(k === "/" ? "" : k);
  else if (k === "Enter" && at && lists().includes(at)) showFolder(at);
}

function List() {
  return (
    <View focusable ref={(r: any) => (listField = r)} onKeyDown={walk} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        <View style={{ paddingTop: 4, paddingBottom: 8, flexShrink: 0 }}>
          <View style={{ flexShrink: 0 }}>
            <Each of={entries()} key={entryKey}>
              {(e: () => Drawn) => {
                const { name, head } = untracked(e);
                if (head) return <GroupHead name={name} n={() => e().n} />;
                return (
                  <Draggable name={name}>
                    <FolderRow name={name} />
                  </Draggable>
                );
              }}
            </Each>
          </View>
          <View style={{ flexShrink: 0 }}>{adding() ? <NewFolder /> : null}</View>
          <Nothing />
        </View>
      </Scroll>
    </View>
  );
}

/** `+` (New session, in the folder of sessions in front) and its caret (Shell in ~, New folder): the header's right end, in both forms of it. */
function Start(p: { caret: boolean }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 2, flexShrink: 0 }}>
      <IconButton icon="plus" size="sm" kind="primary" title="New session…" label="New session" onPress={() => dialog({ folder: sessionFront() ?? undefined })} />
      {p.caret ? <IconButton icon="chevron-down" size="sm" title="More: Shell in ~, New folder" label="More ways to start" onPress={caret} /> : null}
    </View>
  );
}

/** The header (`.ss-hdr`, 28): Folders and their count, the filter's button, `+` and its caret; or the filter. */
function Head() {
  // Made once: beside the parts that change with the filter, it would be made again each time they do.
  const start = <Start caret />;
  return (
    <View style={{ height: RAIL_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: filtering() ? 8 : 12, paddingRight: 4, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
      {filtering() ? (
        <Filter />
      ) : (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <Icon name="folder" size={14} tone="ac" />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.badge, color: palette.d, letterSpacing: 1.44 }}>FOLDERS</Text>
          <View style={{ height: 18, minWidth: 18, alignItems: "center", justifyContent: "center", paddingHorizontal: 6, borderRadius: radius.pill, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: palette.d2 }}>{String(drawnFolders().length)}</Text>
          </View>
          <View style={{ flexGrow: 1 }} />
          <IconButton icon="search" size="sm" title="Filter folders and sessions · /" label="Filter sessions" onPress={() => startFilter("")} />
        </View>
      )}
      {start}
    </View>
  );
}

/** The filter in the header's place (`.ss-q`): folders by name or by their sessions' names; its count of folders; Esc clears it and leaves. */
function Filter() {
  cleanup(keymap.bind({ escape: () => stopFilter() }, { when: "always" }));
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
      <Icon name="search" size={12} tone="d" />
      <Input
        value={query()}
        autoFocus
        placeholder="Filter folders and sessions"
        accessibilityLabel="Filter sessions"
        ref={(r: any) => [0, 50].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
        onChange={({ value }: any) => {
          query.set(value);
          cursor.set(null);
        }}
        style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, paddingHorizontal: 6, fontSize: fs.meta, color: palette.ink, placeholderColor: palette.d, backgroundColor: ds.bg, borderWidth: 1, borderColor: ds.ind, borderRadius: radius.xs }}
      />
      <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: palette.d, flexShrink: 0 }}>{String(lists().length)}</Text>
      <IconButton icon="close" size="sm" title="Clear the filter · Esc" label="Clear the filter" onPress={() => stopFilter()} />
    </View>
  );
}

/** F2: renames the folder pressed or walked to last. Only while no terminal or field has the keys (a program keeps its F2). */
function renameSelected() {
  if (renaming() || describing() || adding() || icons()) return;
  const at = cursor();
  if (at && lists().includes(at)) renaming.set(at);
}

// ── `[layout] rail`: read once at start, written when the rail's form changes ────────────────────────────────────

let modeRead = false;
/** The form last read or written; null until `orrery.about` answered. */
let modeSaved: boolean | null = null;
function readMode() {
  if (modeRead) return;
  modeRead = true;
  call<{ layout?: { rail?: string } }>("about").then(
    (a) => {
      if (a?.layout?.rail === "icons") railOpen.set(false);
      // The file's form is where the window starts: shown at once, never moved into.
      settleRail();
      modeSaved = untracked(railOpen);
    },
    () => (modeSaved = untracked(railOpen)),
  );
}
/** `[layout] rail` changed in the file while open (`config-sync.ts`): the rail takes that form, and it is not written back. */
export const syncRail = () =>
  call<{ layout?: { rail?: string } }>("about").then(
    (a) => {
      if (modeSaved === null) return;
      const open = a?.layout?.rail !== "icons";
      modeSaved = open;
      railOpen.set(open);
    },
    () => undefined,
  );
/** Writes the form when it changed since read or written (a narrow window's hidden rail is not a form: never written). */
function saveMode(open: boolean) {
  if (modeSaved === null || open === modeSaved) return;
  modeSaved = open;
  call("setting", { key: ["layout", "rail"], value: open ? "full" : "icons" }).catch((e) => say(`✗ The rail's form was not saved: ${explain(e)}. Set [layout] rail in config-ade.toml by hand.`));
}

export function Rail(p: { run: (command: string) => void; ask?: Asked }) {
  shellActs.ask = p.ask;
  loadSessions();
  loadLaunchers();
  readMode();
  effect(() => saveMode(railOpen()));
  effect(() => followRail(railOpen()));
  // The working mark turns while any session works.
  effect(() => followWorking("rail", sessions().some((s) => markOf(s.name) === "working")));
  cleanup(() => followWorking("rail", false));
  // `notEditing`: a terminal's keys go to its input, so F2 reaches the program there, never this binding.
  cleanup(keymap.bind({ f2: renameSelected }, { when: "notEditing" }));
  // Icons only shows no filter and no field: one left open would keep j / k from walking the plates.
  effect(() => {
    if (!icons()) return;
    stopFilter(false);
    renaming.set(null);
    describing.set(null);
    adding.set(false);
  });
  cleanup(() => {
    renaming.set(null);
    describing.set(null);
    adding.set(false);
  });
  // Made once each: beside the parts that change with the form, they would be made again each time it does.
  // The views placed at the sidebar's ends (decision 0191): none in icons only (`sections` is empty there).
  const top = <Sections at="top" />;
  const bottom = <Sections at="bottom" />;
  const ghost = <Ghost />;
  // Its place in the layout (`railW`); drawn at `railShownW`, over the centre while it moves (fixed: above the panes
  // and terminals drawn after it), its content at the full width and clipped, so nothing reflows mid-way.
  return (
    <View testID="rail" style={{ width: railW(), height: body().h, flexShrink: 0 }}>
      <View style={{ position: railDraw() === null ? "absolute" : "fixed", left: 0, top: railDraw() === null ? 0 : TOP, width: railShownW(), height: body().h, overflow: "hidden", backgroundColor: ds.panel, borderRightWidth: 1, borderColor: ds.hair }}>
      <View style={{ width: (icons() ? RAIL_ICONS : railFullW()) - 1, height: body().h, flexDirection: "column", flexShrink: 0 }}>
      {top}
      {icons() ? (
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <View style={{ height: RAIL_HEAD, alignItems: "center", justifyContent: "center", borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
            <Start caret={false} />
          </View>
          <IconList />
        </View>
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <Head />
          <List />
        </View>
      )}
      {bottom}
      </View>
      </View>
      {ghost}
    </View>
  );
}
