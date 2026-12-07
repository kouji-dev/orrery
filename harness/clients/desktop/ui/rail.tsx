// The left rail (board: `design/desktop/desktop.dc.html`, decisions 0164 and 0165): folders and sessions, one line
// each, in Agent mode and IDE mode alike; or, icons only, the root items with a folder's sessions in a popover. A
// session's state is `lifecycle.ts`'s, where it is open `tabs.ts`'s. Every change goes through the store (`sessions.ts`);
// where a drag lands is `raildata.ts`'s.
import { cancelDrag, dragOver, dropAt as groupDrop, startDrag } from "./groups.js";
import { cleanup, computed, effect, signal, untracked, Scroll, Text, View } from "nsh";
import { AgentIcon, Badge, Button, Icon, IconButton, Input, MenuList, MenuRow, MenuRule, Tip, ds, keymap, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { current, say, screen, statusColor } from "app/state.js";
import { H, RAIL_HEAD, RAIL_ICONS, TOP, body, followRail, motion, overlay, railDraw, railFullW, railIcons as icons, railOpen, railShownW, railW, settleRail } from "./shell.js";
import { NameField, flyoutAt, launchers, loadLaunchers, loadSessions, popup, sessionsFailed, shellActs, type Asked } from "./bits.js";
import { dropAt, group, step, tip, type Drop, type Spot } from "./raildata.js";
import { caretMenu, folderMenu, sessionMenu, sessionsWord } from "./menus.js";
import { act, draft, folders, home, loaded, moveFolder, moveSession, removeFolder, saveFolder, saveSession, sessions, type Session } from "./sessions.js";
import { canContinue, continueLast, remove, start, stateOf, stop, type Run } from "./lifecycle.js";
import { deskTabs, focusedPane, openBeside, openSession } from "./tabs.js";
import { whereIn } from "./arrange.js";
import { strongest } from "./spawn.js";

/** A row's height (`--desk-rail-row-h`). */
const ROW = 24;
/** The popover keeps this far from the window's top. */
const TOP_GAP = 8;

const fail = (e: unknown) => say(`✗ ${explain(e)}`);
/** New session, Edit session and New session here open the one dialog (the screen keeps its old name). */
const dialog = (d: { folder?: string; edit?: string }) => {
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
/** The folders folded away, by name. */
const folded = signal<string[]>([]);
const unfold = (name: string) => folded.update((l) => l.filter((x) => x !== name));
/** The row j / k walked to: `s:<session>` or `f:<folder>`. */
const cursor = signal<string | null>(null);
/** The name being typed in place. */
const renaming = signal<{ kind: "s" | "f"; name: string } | null>(null);
/** New folder's field, last in the list; `move`: the session Move to folder › New folder… goes into it. */
const adding = signal<{ move?: string } | null>(null);
/** The line over the New session button after a folder is deleted: what happened, and its Undo. */
const toast = signal<{ text: string; undo: () => void } | null>(null);
let toastN = 0;
function tell(text: string, undo: () => void) {
  const mine = ++toastN;
  toast.set({ text, undo });
  setTimeout(() => mine === toastN && toast.set(null), 8000);
}

const sessionKey = (name: string) => `s:${name}`;
const shownKey = () => {
  const t = current();
  return t && t.kind !== "view" ? sessionKey(t.name) : null;
};
const isOpen = (folder: string) => !folded().includes(folder) || !!query().trim();
const lists = computed(() => group(folders(), sessions(), icons() ? "" : query(), home()));
/** The rows shown, in order, as j / k walk them (icons only: the root items). */
const walkable = () => [...lists().loose.map((s) => sessionKey(s.name)), ...lists().folders.flatMap((f) => [`f:${f.name}`, ...(isOpen(f.name) && !icons() ? f.rows.map((s) => sessionKey(s.name)) : [])])];

/** Saves a name typed in place: null once saved, or the host's words (said, and the field stays). */
function rename(kind: "s" | "f", was: string, typed: string): Promise<string | null> {
  const name = typed.trim();
  if (!name || name === was) return Promise.resolve(null);
  const s = sessions().find((x) => x.name === was);
  const saved = kind === "s" ? saveSession({ ...(s ?? { name: was }), name }, was) : saveFolder(name, was);
  return saved.then(
    () => {
      if (kind === "f") folded.update((l) => l.map((x) => (x === was ? name : x)));
      cursor.set(`${kind}:${name}`);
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
  const at = folders().findIndex((f) => f.name === name);
  const after = folders()[at + 1]?.name ?? null;
  const moved = sessions().filter((s) => s.folder === name).map((s) => s.name);
  removeFolder(name).then(() => {
    // Undo puts the folder back where it was, its sessions in it in their order.
    const undo = () =>
      saveFolder(name)
        .then(() => (after ? moveFolder(name, after) : null))
        .then(() => moved.reduce<Promise<unknown>>((p, s) => p.then(() => moveSession(s, name, null)), Promise.resolve()))
        .then(() => (toast.set(null), say(`✓ ${name} is back, with its sessions`)), fail);
    tell(`Deleted folder ${name} · ${sessionsWord(moved.length)} moved to no folder`, undo);
  }, fail);
}

const launcherOf = (s: Session) => (s.run ? launchers().find((l) => l.id === s.run) : undefined);
const runTitle = (s: Session) => (s.run ? (launcherOf(s)?.title ?? s.run) : undefined);
/** A menu's Rename: typed in the row, so icons only says how to reach one. */
const renameFrom = (kind: "s" | "f", name: string) =>
  icons() ? say(`✗ ${name} is renamed in its row: show the full sidebar (the bar's Sidebar button), then press F2 on it.`) : renaming.set({ kind, name });

// The menus (`menus.ts` says which items): the kit's drawn menu, at the pointer (`bits.tsx`'s `popup`).
function sessionMenuOf(s: Session, e?: any) {
  popup(
    sessionMenu({ folder: s.folder, folders: folders().map((f) => f.name), stopped: stateOf(s.name) === "stopped", canContinue: canContinue(s.name) }),
    (id) => {
      if (id === "open") openSession(s.name);
      else if (id === "beside") openBeside(s.name);
      else if (id === "start") void start(s.name);
      else if (id === "continue") void continueLast(s.name);
      else if (id === "stop") void stop(s.name);
      else if (id === "delete") void remove(s.name);
      else if (id === "rename") renameFrom("s", s.name);
      else if (id === "edit") dialog({ edit: s.name });
      else if (id.startsWith("move:")) {
        const to = id.slice(5) || null;
        moveSession(s.name, to, null).then(() => to && unfold(to), fail);
      } else if (id === "move-new") adding.set({ move: s.name });
    },
    e,
  );
}
function folderMenuOf(name: string, e?: any) {
  popup(
    folderMenu(),
    (id) => {
      if (id === "new-here") dialog({ folder: name });
      else if (id === "rename") renameFrom("f", name);
      else if (id === "delete") deleteFolder(name);
    },
    e,
  );
}
const caret = (e?: any) =>
  popup(caretMenu(), (id) => (id === "folder" ? adding.set({}) : act.quick ? act.quick() : say("✗ This window cannot start a shell yet: reopen the window, then try again.")), e, { w: 24, h: 24 });

// ── Drag: pointer-based (HTML5 drag never fires here); the rows are measured when one starts ──────────────────────

/** Every part a drag can land on, by key: its view, measured when a drag starts (and after a folder unfolds). */
const spots = new Map<string, { ref: any; kind: Spot["kind"]; name: string; folder: string | null }>();
const spot = (key: string, kind: Spot["kind"], name: string, folder: string | null) => (r: any) => {
  if (r) spots.set(key, { ref: r, kind, name, folder });
  else spots.delete(key);
};
let measured: Spot[] = [];
/** The last measuring asked for: a release waits for it (a short drag can end before the rows are measured). */
let measuring: Promise<void> = Promise.resolve();
const measure = () =>
  Promise.all(
    [...spots.values()].map((s) =>
      Promise.resolve(s.ref?.measure?.()).then(
        (m: any) => (m?.pagePosition ? { kind: s.kind, name: s.name, folder: s.folder, y: m.pagePosition.y, h: m.bounds?.size?.height ?? 0 } : null),
        () => null,
      ),
    ),
  ).then((l) => void (measured = l.filter((x): x is Spot => !!x && x.h > 0)));

const dragged = signal<{ kind: "session" | "folder"; name: string } | null>(null);
const pointer = signal({ x: 0, y: 0 });
const target = signal<Drop | null>(null);
const placeOf = (e: any) => ({ x: Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), y: Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0) });

function aim() {
  const d = dragged();
  if (!d) return;
  // Past the rail's edge there is nothing to land on.
  const t = pointer().x >= 0 && pointer().x < railW() ? dropAt(measured, pointer().y, d) : null;
  target.set(t);
  // A folded folder under a session opens, and the rows below move: measured again.
  if (t?.kind === "session" && t.into && t.folder && folded().includes(t.folder)) {
    unfold(t.folder);
    setTimeout(() => void (measuring = measure()), 0);
  }
}
function land(d: { kind: "session" | "folder"; name: string }, t: Drop) {
  if (t.kind === "folder") return void moveFolder(d.name, t.before).catch(fail);
  moveSession(d.name, t.folder, t.before).then(() => t.folder && unfold(t.folder), fail);
}

/** Wraps a row that drags past 6 points; under that it stays a press. Esc or a release on nothing moves nothing. */
function Draggable(p: { what: { kind: "session" | "folder"; name: string }; children: any }) {
  let close: (() => void) | null = null;
  let unbind: (() => void) | null = null;
  const end = (drop: boolean) => {
    const d = dragged();
    const at = pointer();
    dragged.set(null);
    target.set(null);
    close?.();
    unbind?.();
    close = unbind = null;
    // Past the rail a session lands on a pane's edge (`groups.tsx`): it joins that tab's group.
    if (drop && d?.kind === "session" && at.x >= railW()) return void groupDrop(at.x, at.y);
    cancelDrag();
    if (!drop || !d) return;
    // Where it lands is read once the rows are measured, never from what the moves saw before that.
    void measuring.then(() => {
      const t = at.x >= 0 && at.x < railW() ? dropAt(measured, at.y, d) : null;
      if (t) land(d, t);
    });
  };
  return (
    <View
      onMoveShouldSetResponder={(_e: any, g: any) => Math.hypot(g?.dx ?? 0, g?.dy ?? 0) > 6}
      onResponderTerminationRequest={() => false}
      onResponderGrant={(e: any) => {
        pointer.set(placeOf(e));
        dragged.set(p.what);
        if (p.what.kind === "session") startDrag({ session: p.what.name });
        // The views leave the screen while it drags: the pointer stays over the shell's own points.
        close = overlay();
        unbind = keymap.bind({ escape: () => end(false) }, { when: "always" });
        // A session's terminal keeps Esc for its program: the rail takes the keys while it drags.
        listField?.focus?.();
        measuring = measure();
        void measuring.then(aim);
        // True: the scroll view around keeps out of the drag.
        return true;
      }}
      onResponderMove={(e: any) => {
        pointer.set(placeOf(e));
        dragOver(pointer().x, pointer().y);
        aim();
      }}
      onResponderRelease={() => end(true)}
      onResponderTerminate={() => end(false)}
      style={{ flexShrink: 0, opacity: dragged()?.name === p.what.name && dragged()?.kind === p.what.kind ? 0.45 : 1 }}
    >
      {p.children}
    </View>
  );
}

/** What follows the pointer: the session's or the folder's name, and where it would land. */
function Ghost() {
  const word = () => {
    const t = target();
    if (!t) return "";
    if (t.kind === "folder") return "move here";
    return t.into ? `into ${t.folder}` : t.folder === null && t.before === null ? "to no folder" : "move here";
  };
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
        borderRadius: 6,
        borderWidth: 1,
        borderColor: ds.hair2,
        backgroundColor: ds.elev,
        boxShadow: ds.shadow,
      }}
    >
      <Icon name={dragged()?.kind === "folder" ? "folder" : "terminal"} size={12} tone="d" />
      <Text style={{ numberOfLines: 1, fontSize: 13, fontWeight: "500", color: palette.ink }}>{dragged()?.name ?? ""}</Text>
      <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.ac }}>{word()}</Text>
    </View>
  );
}

/** The insertion line above a row or a folder a drag would land before. */
const Line = (p: { on: () => boolean }) => (
  <View style={{ position: "absolute", left: 6, right: 6, top: -1, height: 2, borderRadius: 1, backgroundColor: p.on() ? palette.pri : "transparent" }} />
);

// ── The rows (board `.ss-row`, `.ss-fold`: one line of 24) ────────────────────────────────────────────────────

/** No break at a slash or a space: the line is clipped, never wrapped (nsh clips at its last break). */
const oneLine = (s: string) => s.replace(/ /g, String.fromCharCode(0xa0)).replace(/\//g, "/" + String.fromCharCode(0x2060));

/** The row or folder under the pointer: its ⋯ shows (and the shown session's always does). */
const hovered = signal<string | null>(null);
const hoverOn = (key: string) => ({ onMouseEnter: () => hovered.set(key), onMouseLeave: () => hovered() === key && hovered.set(null) });
const needs = (name: string) => stateOf(name) === "needs-you";
/** "open" in a tab, "focus" in the focused pane, else null. */
const openIn = (name: string): "open" | "focus" | null => {
  // `tabs.whereOpen` reads untracked: the same lookup, tracked, so the row follows its tabs.
  const w = whereIn({ tabs: deskTabs(), shown: null, focus: null }, name);
  return !w ? null : w.pane === focusedPane() ? "focus" : "open";
};

/** The working mark's angle: it turns while a session works (`MOTION`), a step every 100 ms, a turn in 1.2 s. */
const turn = signal(0);
let turning: any = null;
function followWorking(any: boolean) {
  const step = () => {
    turn.update((d) => (d + 30) % 360);
    turning = setTimeout(step, 100);
  };
  if (any && motion() && !turning) turning = setTimeout(step, 100);
  if ((!any || !motion()) && turning) {
    clearTimeout(turning);
    turning = null;
  }
}

/** A state's mark at an icon's corner (board `.ss-sdot`): running a dot, working a turning ring (still under reduced
 *  motion), needs you a dot; stopped none. Its label says the state without colour. */
function Mark(p: { run: () => Run; at: number }) {
  const c = () => (p.run() === "needs-you" ? statusColor("needs-you") : statusColor("running")) ?? palette.ac;
  const spin = () => p.run() === "working";
  // Stopped: a transparent point, there only to carry its label.
  const z = () => (spin() ? 9 : p.run() === "stopped" ? 1 : 7);
  return (
    <View
      accessibilityLabel={p.run() === "needs-you" ? "needs you" : p.run()}
      style={{
        position: "absolute",
        right: p.at - (spin() ? 1 : 0),
        top: p.at - (spin() ? 1 : 0),
        width: z(),
        height: z(),
        borderRadius: z() / 2,
        borderWidth: spin() ? 1.5 : 0,
        borderColor: c(),
        ...(spin() && motion() ? { borderRightColor: "transparent", transform: [{ rotate: `${turn()}deg` }] } : {}),
        backgroundColor: spin() || p.run() === "stopped" ? "transparent" : c(),
        boxShadow: spin() || p.run() === "stopped" ? undefined : `0 0 0 2px ${ds.panel}`,
      }}
    />
  );
}

/** Open in a tab (board `[data-open]`): a thin accent bar at the row's left, stronger for the focused pane's session. */
// Always drawn (a component runs once): its label and width follow the session.
const OpenBar = (p: { open: () => "open" | "focus" | null; left: number }) => (
  <View
    accessibilityLabel={p.open() ? "open" : undefined}
    style={{ position: "absolute", left: p.left, top: p.left < -1 ? 5 : 0, bottom: p.left < -1 ? 5 : 0, width: p.open() === "focus" ? 3 : p.open() ? 2 : 0, borderRadius: 1, backgroundColor: p.open() === "focus" ? palette.ac : `${palette.ac}80` }}
  />
);

/** Start (stopped), Continue (stopped, its launcher can), Stop (it runs): 24 square, read by their shapes. */
function Acts(p: { s: Session; right: number }) {
  const name = p.s.name;
  const stopped = () => stateOf(name) === "stopped";
  return (
    <View style={{ position: "absolute", right: p.right, top: -1, flexDirection: "row", gap: 2 }}>
      {stopped() ? <IconButton icon="play" kind="primary" size={24} title="Start session" label={`Start ${name}`} onPress={() => void start(name)} /> : null}
      {stopped() && canContinue(name) ? <IconButton icon="history" active size={24} title="Continue the last conversation" label={`Continue the last conversation of ${name}`} onPress={() => void continueLast(name)} /> : null}
      {stopped() ? null : <IconButton icon="stop" kind="danger" size={24} title="Stop session" label={`Stop ${name}`} onPress={() => void stop(name)} />}
    </View>
  );
}

/** A session's mark: the launcher's when an agent runs in it, else a terminal's. */
function Glyph(p: { s: Session; size?: number }) {
  const z = p.size ?? 14;
  if (p.s.run)
    return (
      <AgentIcon
        brand={p.s.run}
        label={runTitle(p.s)}
        dim={stateOf(p.s.name) === "stopped"}
        glyph={launcherOf(p.s)?.glyph ?? p.s.run.slice(0, 1).toUpperCase()}
        color={launcherOf(p.s)?.color ?? undefined}
        size={z}
      />
    );
  return (
    <View style={{ width: z, height: z, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
      <Icon name="terminal" size={z - 4} tone="d" />
    </View>
  );
}

/** The ⋯ that opens a row's menu: over the row's right end, 24 square. */
const More = (p: { label: string; bg: () => string | undefined; onPress: (e?: any) => void }) => (
  <View
    accessibilityLabel={p.label}
    tooltip={p.label}
    onPress={p.onPress}
    hoverStyle={{ backgroundColor: ds.elevHover }}
    style={{ position: "absolute", right: 1, top: -1, width: 24, height: 24, borderRadius: 4, alignItems: "center", justifyContent: "center", cursor: "pointer", backgroundColor: p.bg() }}
  >
    <Icon name="more" size={13} tone="d" />
  </View>
);

/** What a row shows right of its name: needs you (then no branch), its branch, its ports when known. */
function Right(p: { s: Session }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 8, minWidth: 0, maxWidth: "45%" }}>
      {needs(p.s.name) ? (
        <Badge text="needs you" tint="at" />
      ) : p.s.branch ? (
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11.5, color: palette.d }}>{oneLine(p.s.branch)}</Text>
      ) : null}
    </View>
  );
}

/**
 * A session's one line: its mark and its state at the mark's corner, its name, and on the right what `Right` shows;
 * open in a tab, a bar at its left; under the pointer or the keys, its actions and its ⋯. Its tooltip has its
 * directory. In the rail a press opens it and a double press renames it; in a folder's popover (`pop`) a press picks it.
 */
function SessionRow(p: { s: Session; inFolder?: boolean; pop?: { on: () => boolean; pick: () => void } }) {
  const s = p.s;
  const key = sessionKey(s.name);
  const hoverKey = p.pop ? `p:${s.name}` : key;
  const run = () => stateOf(s.name);
  const open = () => openIn(s.name);
  const shown = () => shownKey() === key;
  const editing = () => !p.pop && renaming()?.kind === "s" && renaming()!.name === s.name;
  const acting = () => !editing() && (hovered() === hoverKey || (p.pop ? p.pop.on() : cursor() === key));
  const bg = () => (shown() ? palette.chip : p.pop?.on() ? ds.elevHover : cursor() === key && !p.pop ? palette.bar : undefined);
  let last = 0;
  const press = (e: any) => {
    if (p.pop) return p.pop.pick();
    const now = Date.now();
    const twice = Number(e?.clicks ?? 1) >= 2 || now - last < 400;
    last = now;
    cursor.set(key);
    if (twice) renaming.set({ kind: "s", name: s.name });
    else openSession(s.name);
  };
  return (
    <Tip text={tip(s, home())}>
      <View
        ref={p.pop ? undefined : spot(`s:${s.name}`, "row", s.name, s.folder && folders().some((f) => f.name === s.folder) ? s.folder : null)}
        onPress={press}
        onContextMenu={(e: any) => sessionMenuOf(s, e)}
        {...hoverOn(hoverKey)}
        hoverStyle={{ backgroundColor: p.pop ? ds.elevHover : palette.bar }}
        style={{
          height: ROW,
          marginLeft: p.inFolder ? 14 : p.pop ? 0 : 6,
          marginRight: p.pop ? 0 : 6,
          paddingLeft: 8,
          paddingRight: 6,
          flexDirection: "row",
          alignItems: "center",
          gap: 6,
          borderRadius: 5,
          borderWidth: 1,
          borderColor: shown() ? ds.hair : "transparent",
          backgroundColor: bg(),
          cursor: "pointer",
          flexShrink: 0,
        }}
      >
        <Line on={() => !p.pop && target()?.kind === "session" && (target() as any).before === s.name} />
        <OpenBar open={open} left={-1} />
        <View style={{ width: 14, height: 14, flexShrink: 0 }}>
          <View style={{ opacity: run() === "stopped" ? 0.55 : 1 }}>
            <Glyph s={s} />
          </View>
          <Mark run={run} at={-3} />
        </View>
        <View style={{ flexDirection: "row", alignItems: "center", flexGrow: 1, flexShrink: 1, minWidth: 40 }}>
          {editing() ? (
            <NameField name={s.name} label="The session's name" save={(v) => rename("s", s.name, v)} done={() => renaming.set(null)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, fontSize: 13 }} />
          ) : (
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: run() === "stopped" ? "400" : "500", color: run() === "stopped" ? palette.d : open() ? palette.ink : palette.d2 }}>{s.name}</Text>
          )}
        </View>
        {editing() || acting() ? null : <Right s={s} />}
        {acting() ? <Acts s={s} right={p.pop ? 1 : 26} /> : null}
        {!p.pop && acting() ? <More label={`Session ${s.name}`} bg={() => bg() ?? palette.bar} onPress={(e) => sessionMenuOf(s, e)} /> : null}
      </View>
    </Tip>
  );
}

/** A folder's row: a press folds it, a double press renames it; its count, and its ⋯ under the pointer. */
function FolderHead(p: { name: string; count: number }) {
  const key = `f:${p.name}`;
  const into = () => target()?.kind === "session" && !!(target() as any).into && (target() as any).folder === p.name;
  const editing = () => renaming()?.kind === "f" && renaming()!.name === p.name;
  const bg = () => (into() ? palette.sel : cursor() === key ? palette.bar : undefined);
  let last = 0;
  const press = (e: any) => {
    const now = Date.now();
    const twice = Number(e?.clicks ?? 1) >= 2 || now - last < 400;
    last = now;
    cursor.set(key);
    // The rail has the keys now: j / k walk on from here, a letter filters.
    listField?.focus?.();
    if (twice) renaming.set({ kind: "f", name: p.name });
    else folded.update((l) => (l.includes(p.name) ? l.filter((x) => x !== p.name) : [...l, p.name]));
  };
  return (
    <View
      ref={spot(`h:${p.name}`, "head", p.name, null)}
      onPress={press}
      onContextMenu={(e: any) => folderMenuOf(p.name, e)}
      {...hoverOn(key)}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{
        height: ROW,
        marginHorizontal: 6,
        marginTop: 4,
        flexDirection: "row",
        alignItems: "center",
        gap: 6,
        paddingLeft: 8,
        paddingRight: 6,
        borderRadius: 5,
        borderWidth: 1,
        borderColor: into() ? ds.ind : "transparent",
        backgroundColor: bg(),
        cursor: "pointer",
        flexShrink: 0,
      }}
    >
      <Icon name={isOpen(p.name) ? "chevron-down" : "chevron-right"} size={11} tone="dd" />
      <View style={{ flexDirection: "row", alignItems: "center", flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
        {editing() ? (
          <NameField name={p.name} label="The folder's name" save={(v) => rename("f", p.name, v)} done={() => renaming.set(null)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, fontSize: 13 }} />
        ) : (
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{p.name}</Text>
        )}
      </View>
      {editing() ? null : <Text style={{ fontFamily: ds.mono, fontSize: 11.5, color: palette.d, flexShrink: 0 }}>{String(p.count)}</Text>}
      {!editing() && hovered() === key ? <More label={`Folder ${p.name}`} bg={() => bg() ?? palette.bar} onPress={(e) => folderMenuOf(p.name, e)} /> : null}
    </View>
  );
}

const Empty = (p: { name: string }) => (
  <View ref={spot(`e:${p.name}`, "empty", p.name, null)} style={{ height: ROW, justifyContent: "center", paddingLeft: 36, flexShrink: 0 }}>
    <Text style={{ fontSize: 12, color: palette.d }}>Drop a session here</Text>
  </View>
);

function FolderGroup(p: { name: string; rows: Session[] }) {
  // Made once: placed beside the rows that fold, it would be made again each time they do.
  const head = (
    <Draggable what={{ kind: "folder", name: p.name }}>
      <FolderHead name={p.name} count={p.rows.length} />
    </Draggable>
  );
  return (
    <View ref={spot(`g:${p.name}`, "group", p.name, null)} style={{ flexShrink: 0 }}>
      <Line on={() => target()?.kind === "folder" && target()!.before === p.name} />
      {head}
      <View style={{ flexShrink: 0 }}>
        {isOpen(p.name)
          ? p.rows.length
            ? p.rows.map((s) => (
                <Draggable what={{ kind: "session", name: s.name }}>
                  <SessionRow s={s} inFolder />
                </Draggable>
              ))
            : <Empty name={p.name} />
          : null}
      </View>
    </View>
  );
}

/** New folder: last, its name typed in place; Enter saves it (and moves the session it was asked for into it). */
function NewFolder() {
  const save = (typed: string): Promise<string | null> => {
    const name = typed.trim();
    if (!name) return Promise.resolve(null);
    const move = adding()?.move;
    return saveFolder(name)
      .then(() => (move ? moveSession(move, name, null) : null))
      .then(
        () => null,
        (e) => {
          const why = explain(e);
          say(`✗ ${why}`);
          return why;
        },
      );
  };
  return (
    <View style={{ flexShrink: 0 }}>
      <View style={{ height: ROW, marginHorizontal: 6, marginTop: 4, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 8, paddingRight: 6, flexShrink: 0 }}>
        <Icon name="chevron-down" size={11} tone="dd" />
        <NameField name="" label="The new folder's name" save={save} done={() => adding.set(null)} style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, fontSize: 13 }} />
      </View>
      <View style={{ height: ROW, justifyContent: "center", paddingLeft: 36 }}>
        <Text style={{ fontSize: 12, color: palette.d }}>Drop a session here</Text>
      </View>
    </View>
  );
}

// ── Icons only (board `compact-rail`): the root items, 48 wide; a folder's sessions in a popover on its right ─────

function IconSession(p: { s: Session }) {
  const s = p.s;
  const key = sessionKey(s.name);
  return (
    <Tip text={tip(s, home())}>
      <View
        accessibilityLabel={s.name}
        onPress={() => (cursor.set(key), openSession(s.name))}
        onContextMenu={(e: any) => sessionMenuOf(s, e)}
        hoverStyle={{ backgroundColor: palette.bar }}
        style={{ width: 36, height: 28, marginHorizontal: 6, marginVertical: 1, alignItems: "center", justifyContent: "center", borderRadius: 5, borderWidth: 1, borderColor: shownKey() === key ? ds.hair : "transparent", backgroundColor: shownKey() === key ? palette.chip : cursor() === key ? palette.bar : undefined, cursor: "pointer", flexShrink: 0 }}
      >
        {/* Open in a tab: the bar at the rail's edge (the row sits 6 in, inside its border). */}
        <OpenBar open={() => openIn(s.name)} left={-6} />
        <View style={{ width: 18, height: 18 }}>
          <View style={{ opacity: stateOf(s.name) === "stopped" ? 0.55 : 1 }}>
            <Glyph s={s} size={18} />
          </View>
          <Mark run={() => stateOf(s.name)} at={-4} />
        </View>
      </View>
    </Tip>
  );
}

/** The folder's popover: its name, its sessions (a press picks one), New session here; `at` is the row Up / Down reached. */
const pop = signal<{ name: string; y: number } | null>(null);
const popAt = signal(-1);
let popTimer: any;
let popLayer: (() => void) | null = null;
const folderIcons = new Map<string, any>();
function openPop(name: string) {
  clearTimeout(popTimer);
  if (pop()?.name === name) return;
  // A view's window would be over it: the views leave the screen while it is open.
  popLayer ??= overlay();
  popAt.set(-1);
  const show = (y: number) => pop.set({ name, y });
  Promise.resolve(folderIcons.get(name)?.measure?.()).then(
    (m: any) => show(m?.pagePosition?.y ?? body().y + RAIL_HEAD),
    () => show(body().y + RAIL_HEAD),
  );
}
function closePop() {
  clearTimeout(popTimer);
  pop.set(null);
  popLayer?.();
  popLayer = null;
}
/** Left, the folder and the popover both: it closes a moment later, so the pointer can cross the gap. */
const closeSoon = () => {
  clearTimeout(popTimer);
  popTimer = setTimeout(closePop, 200);
};
const popRows = () => sessions().filter((s) => s.folder === pop()?.name);

function IconFolder(p: { name: string; rows: Session[] }) {
  // Its sessions' strongest state, at its corner.
  const run = () => strongest(p.rows.map((s) => stateOf(s.name)));
  const key = `f:${p.name}`;
  return (
    <View
      ref={(r: any) => (r ? folderIcons.set(p.name, r) : folderIcons.delete(p.name))}
      accessibilityLabel={`Folder ${p.name}`}
      onPress={() => (cursor.set(key), openPop(p.name))}
      onFocus={() => openPop(p.name)}
      onMouseEnter={() => openPop(p.name)}
      onMouseLeave={closeSoon}
      onContextMenu={(e: any) => folderMenuOf(p.name, e)}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{ width: 36, height: 28, marginHorizontal: 6, marginTop: 4, alignItems: "center", justifyContent: "center", borderRadius: 5, backgroundColor: pop()?.name === p.name || cursor() === key ? palette.bar : undefined, cursor: "pointer", flexShrink: 0 }}
    >
      <View style={{ width: 20, height: 18, alignItems: "center", justifyContent: "center", borderWidth: 1, borderTopWidth: 3, borderColor: ds.hair2, borderRadius: 4, backgroundColor: palette.chip }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, fontWeight: "600", color: palette.d2 }}>{p.name.slice(0, 1).toUpperCase()}</Text>
        <Mark run={run} at={-6} />
        <View style={{ position: "absolute", right: -10, bottom: -7, minWidth: 14, height: 14, paddingHorizontal: 3, borderRadius: 7, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.panel, alignItems: "center", justifyContent: "center" }}>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, lineHeight: 12, color: palette.d2 }}>{String(p.rows.length)}</Text>
        </View>
      </View>
    </View>
  );
}

function Popover() {
  const name = () => pop()?.name ?? "";
  const pick = (s: Session) => {
    closePop();
    cursor.set(sessionKey(s.name));
    openSession(s.name);
  };
  const here = () => {
    const folder = name();
    closePop();
    dialog({ folder });
  };
  // Up / Down walk its rows and New session here (last); Enter takes the one reached; Esc closes it.
  const move = (by: number) => popAt.set(Math.max(0, Math.min(popRows().length, popAt() + by)));
  const enter = () => (popAt() < 0 ? undefined : popAt() < popRows().length ? pick(popRows()[popAt()]) : here());
  cleanup(keymap.bind({ escape: closePop, up: () => move(-1), down: () => move(1), enter }, { when: "always" }));
  const top = () => Math.max(TOP_GAP, Math.min(pop()?.y ?? 0, H() - 80 - (popRows().length + 2) * ROW));
  // Over a view beside the rail, as a menu is (`watchMenus`).
  cleanup(() => flyoutAt("folder", null));
  return (
    <View
      onMouseEnter={() => clearTimeout(popTimer)}
      onMouseLeave={closeSoon}
      onLayout={(e: any) => flyoutAt("folder", { x: RAIL_ICONS + 2, y: top() - 6, w: 288, h: Math.round(e?.bounds?.size?.height ?? 0) })}
      style={{ position: "fixed", left: RAIL_ICONS + 2, top: top() - 6, width: 288 }}
    >
      <MenuList width={288}>
        <View style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 6, paddingRight: 8 }}>
          <Icon name="folder" size={12} tone="d" />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{name()}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 11.5, color: palette.d }}>{String(popRows().length)}</Text>
        </View>
        {popRows().length ? (
          popRows().map((s, i) => <SessionRow s={s} pop={{ on: () => popAt() === i, pick: () => pick(s) }} />)
        ) : (
          <View style={{ height: ROW, justifyContent: "center", paddingLeft: 10 }}>
            <Text style={{ fontSize: 12, color: palette.d }}>No session in this folder yet</Text>
          </View>
        )}
        <MenuRule />
        <View style={{ borderRadius: 5, backgroundColor: popAt() === popRows().length ? ds.elevHover : undefined }}>
          <MenuRow text="New session here" icon="plus" onPress={here} />
        </View>
      </MenuList>
    </View>
  );
}

/** Icons only: the sessions in no folder, then each folder; no drag here (a folder never opens in place). */
function IconList() {
  return (
    <View focusable ref={(r: any) => (listField = r)} onKeyDown={walk} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        <View style={{ paddingVertical: 4, flexShrink: 0 }}>
          {lists().loose.map((s) => (
            <IconSession s={s} />
          ))}
          {lists().folders.map((f) => (
            <IconFolder name={f.name} rows={f.rows} />
          ))}
        </View>
      </Scroll>
    </View>
  );
}

/** What the list says when it has nothing to show: none yet, none read, or none matching the filter. */
function Nothing() {
  const lines = (): string[] | null => {
    if (sessionsFailed()) return ["The sessions could not be read", sessionsFailed()!];
    if (!loaded() || adding()) return null;
    if (!sessions().length && !folders().length) return ["No sessions yet"];
    if (query().trim() && !lists().loose.length && !lists().folders.length) return [`No session or folder matches “${query().trim()}”`, "Press esc to see them all."];
    return null;
  };
  return (
    <View style={{ flexShrink: 0 }}>
      {lines() ? (
        <View style={{ paddingHorizontal: 14, paddingVertical: 10, gap: 4 }}>
          <Text style={{ color: palette.d2 }}>{lines()![0]}</Text>
          {lines()![1] ? <Text style={{ fontSize: 12, color: palette.d }}>{lines()![1]}</Text> : null}
        </View>
      ) : null}
    </View>
  );
}

/**
 * While the rail has the keys: j / k walk the rows shown, Enter opens (a folder: folds, or its popover in icons
 * only), `/` or another letter starts the filter (the full rail).
 */
function walk(event: any) {
  const e = event?.nativeEvent ?? event;
  const m = e?.modifiers ?? {};
  if (m.control || m.alt || m.platform || renaming() || adding()) return;
  const at = cursor() ?? shownKey();
  const k = String(e?.key ?? "");
  if (k === "j" || k === "k") {
    const to = step(walkable(), at, k === "j" ? 1 : -1);
    cursor.set(to);
    if (icons() && to?.startsWith("f:")) openPop(to.slice(2));
    else if (icons()) closePop();
  } else if (!icons() && (k === "/" || /^[a-z0-9]$/i.test(k))) startFilter(k === "/" ? "" : k);
  else if (k === "Enter" && at && walkable().includes(at)) {
    const name = at.slice(2);
    if (at[0] === "s") openSession(name);
    else if (icons()) openPop(name);
    else folded.update((l) => (l.includes(name) ? l.filter((x) => x !== name) : [...l, name]));
  }
}

function List() {
  const top = () => target()?.kind === "session" && !(target() as any).into && (target() as any).folder === null && (target() as any).before === null;
  return (
    <View focusable ref={(r: any) => (listField = r)} onKeyDown={walk} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        <View style={{ paddingTop: 4, paddingBottom: 8, flexShrink: 0 }}>
          <View ref={spot("top", "top", "", null)} style={{ minHeight: 4, marginHorizontal: 0, borderRadius: 8, backgroundColor: top() ? palette.sel : undefined, flexShrink: 0 }}>
            {lists().loose.map((s) => (
              <Draggable what={{ kind: "session", name: s.name }}>
                <SessionRow s={s} />
              </Draggable>
            ))}
          </View>
          <View style={{ flexShrink: 0 }}>
            {lists().folders.map((f) => (
              <FolderGroup name={f.name} rows={f.rows} />
            ))}
          </View>
          <View style={{ flexShrink: 0 }}>{adding() ? <NewFolder /> : null}</View>
          <Nothing />
        </View>
      </Scroll>
    </View>
  );
}

/** `+` (New session) and its caret (Shell in ~, New folder): the header's right end, in both forms of it. */
function Start(p: { caret: boolean }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 2, flexShrink: 0 }}>
      <View
        tooltip="New session…"
        accessibilityLabel="New session"
        onPress={() => dialog({})}
        hoverStyle={{ backgroundColor: ds.priHover }}
        focusVisibleStyle={{ boxShadow: `0 0 0 3px ${ds.ring}` }}
        style={{ width: 24, height: 24, borderRadius: 5, backgroundColor: palette.pri, alignItems: "center", justifyContent: "center", cursor: "pointer" }}
      >
        <Icon name="plus" size={14} color={palette.onPri} />
      </View>
      {p.caret ? <IconButton icon="chevron-down" size={24} title="More: Shell in ~, New folder" label="More ways to start" onPress={caret} /> : null}
    </View>
  );
}

/** The header (`.ss-hdr`, 28): Sessions and their count, the filter's button, `+` and its caret; or the filter. It is also where a session goes to no folder. */
function Head() {
  const top = () => target()?.kind === "session" && !(target() as any).into && (target() as any).folder === null && (target() as any).before === null;
  // Made once: beside the parts that change with the filter, it would be made again each time they do.
  const start = <Start caret />;
  return (
    <View
      ref={spot("top:head", "top", "", null)}
      style={{ height: RAIL_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: filtering() ? 8 : 12, paddingRight: 4, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: top() ? palette.sel : undefined, flexShrink: 0 }}
    >
      {filtering() ? (
        <Filter />
      ) : (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <Icon name="terminal" size={14} tone="ac" />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d, letterSpacing: 1.44 }}>SESSIONS</Text>
          <View style={{ height: 18, minWidth: 18, alignItems: "center", justifyContent: "center", paddingHorizontal: 6, borderRadius: 9, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{String(sessions().length)}</Text>
          </View>
          <View style={{ flexGrow: 1 }} />
          <IconButton icon="search" size={24} title="Filter sessions · /" label="Filter sessions" onPress={() => startFilter("")} />
        </View>
      )}
      {start}
    </View>
  );
}

/** The filter in the header's place (`.ss-q`): sessions by name, folder or directory, folders by name; its count of matches; Esc clears it and leaves. */
function Filter() {
  cleanup(keymap.bind({ escape: () => stopFilter() }, { when: "always" }));
  const n = () => lists().loose.length + lists().folders.reduce((a, f) => a + f.rows.length, 0);
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
      <Icon name="search" size={12} tone="d" />
      <Input
        value={query()}
        autoFocus
        placeholder="Filter sessions"
        accessibilityLabel="Filter sessions"
        ref={(r: any) => [0, 50].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
        onChange={({ value }: any) => {
          query.set(value);
          cursor.set(null);
        }}
        style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, paddingHorizontal: 6, fontSize: 13, color: palette.ink, placeholderColor: palette.dd, backgroundColor: ds.bg, borderWidth: 1, borderColor: ds.ind, borderRadius: 4 }}
      />
      <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d, flexShrink: 0 }}>{String(n())}</Text>
      <IconButton icon="close" size={24} title="Clear the filter · Esc" label="Clear the filter" onPress={() => stopFilter()} />
    </View>
  );
}

/** Deleted a folder: what happened, and Undo, for 8 seconds. */
function Toast() {
  return (
    <View style={{ marginHorizontal: 8, marginBottom: 6, paddingLeft: 10, paddingRight: 4, paddingVertical: 4, flexDirection: "row", alignItems: "center", gap: 6, borderRadius: 6, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, flexShrink: 0 }}>
      <Icon name="check" size={13} tone="ok" />
      <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d2 }}>{toast()?.text ?? ""}</Text>
      <Button text="Undo" size="sm" kind="ghost" onPress={() => toast()?.undo()} />
      <IconButton icon="close" size={24} title="Dismiss" onPress={() => toast.set(null)} />
    </View>
  );
}

/** F2: renames the row pressed or walked to last. Only while no terminal or field has the keys (a program keeps its F2). */
function renameSelected() {
  if (renaming() || adding() || icons()) return;
  const at = cursor();
  if (at && walkable().includes(at)) renaming.set({ kind: at[0] as "s" | "f", name: at.slice(2) });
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
  effect(() => followWorking(sessions().some((s) => stateOf(s.name) === "working")));
  cleanup(() => followWorking(false));
  // `notEditing`: a terminal's keys go to its input, so F2 reaches the program there, never this binding.
  cleanup(keymap.bind({ f2: renameSelected }, { when: "notEditing" }));
  // Another session shown (its tab, Go to, a key): F2 is for that one now.
  let was = shownKey();
  effect(() => {
    const now = shownKey();
    if (now !== was && untracked(cursor)?.startsWith("s:")) cursor.set(null);
    was = now;
  });
  // Icons only shows no filter; the full rail shows no popover.
  effect(() => {
    if (icons()) stopFilter(false);
    else untracked(pop) && closePop();
  });
  cleanup(() => {
    renaming.set(null);
    adding.set(null);
    closePop();
  });
  // Made once each: beside the parts that change with the form, they would be made again each time it does.
  const toastBox = <View style={{ flexShrink: 0 }}>{toast() ? <Toast /> : null}</View>;
  const ghost = <Ghost />;
  // Its place in the layout (`railW`); drawn at `railShownW`, over the centre while it moves (fixed: above the panes
  // and terminals drawn after it), its content at the full width and clipped, so nothing reflows mid-way.
  return (
    <View testID="rail" style={{ width: railW(), height: body().h, flexShrink: 0 }}>
      <View style={{ position: railDraw() === null ? "absolute" : "fixed", left: 0, top: railDraw() === null ? 0 : TOP, width: railShownW(), height: body().h, overflow: "hidden", backgroundColor: ds.panel, borderRightWidth: 1, borderColor: ds.hair }}>
      <View style={{ width: (icons() ? RAIL_ICONS : railFullW()) - 1, height: body().h, flexDirection: "column", flexShrink: 0 }}>
      {icons() ? (
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <View style={{ height: RAIL_HEAD, alignItems: "center", justifyContent: "center", borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
            <Start caret={false} />
          </View>
          <IconList />
          <View style={{ flexShrink: 0 }}>{pop() ? <Popover /> : null}</View>
        </View>
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <Head />
          <List />
        </View>
      )}
      {toastBox}
      </View>
      </View>
      {ghost}
    </View>
  );
}
