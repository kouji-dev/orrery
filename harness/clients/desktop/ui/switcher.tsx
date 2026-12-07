// The pane's switcher (decision 0167 §3, board `switcher`): the list a pane's header opens under its name. Every
// session by folder, with its state and where it is open; a pick shows it in this pane (swapping when it is shown
// elsewhere), or, asked by Split right / Split down, in a new pane beside it. Up / Down, Enter, Esc; typing filters.
import { cleanup, computed, signal, Text, View } from "nsh";
import { AgentIcon, Icon, Input, MenuList, MenuRule, MenuRow, ds, keymap, palette, type MenuAt } from "@getorrery/app/ui";
import { screen, statusColor, type Status } from "app/state.js";
import { draft, folders, sessions, type Session } from "./sessions.js";
import { launchers, loadLaunchers, flyoutAt } from "./bits.js";
import { stateOf, type Run } from "./lifecycle.js";
import { deskTabs, splitAsk, splitPane, swapPane, tabName, whereOpen } from "./tabs.js";
import { H, W } from "./shell.js";
import { boxOf } from "./groups.js";

/** The switcher open: its pane, where it hangs (under the pressed control), and Split's way when Split asked. */
const opened = signal<{ pane: string; at: MenuAt } | null>(null);
/** Where New session's new session lands: this pane (Split's way when Split asked). Read by the New session dialog. */
export const landIn = signal<{ pane: string; dir?: "row" | "column" } | null>(null);

/** Opens it on `pane`, under `at`. */
export const openSwitcher = (pane: string, at: MenuAt) => opened.set({ pane, at });
/** Its pane while it is open: pressed, or asked for by Split (tabs' `splitAsk`). */
export const switcherOn = (pane: string) => opened()?.pane === pane || splitAsk()?.pane === pane;
function shut() {
  opened.set(null);
  splitAsk.set(null);
}

/** A state's dot on a session's mark: running, working, needs you; none when stopped (the name dims instead). */
const DOT: Record<Run, Status | null> = { stopped: null, running: "running", working: "working", "needs-you": "needs-you" };

/** A session's mark (`.ss-mark`): the launcher's icon for an agent, a terminal's for a shell, its state's dot at a corner. */
export function Mark(p: { s: () => Session; size?: number }) {
  loadLaunchers();
  const z = p.size ?? 14;
  const l = () => launchers().find((x) => x.id === p.s().run);
  const dot = () => DOT[stateOf(p.s().name)];
  return (
    <View style={{ width: z, height: z, flexShrink: 0 }}>
      {p.s().run ? (
        <AgentIcon brand={p.s().run} label={l()?.title ?? p.s().run} dim={!dot()} glyph={l()?.glyph ?? p.s().run!.slice(0, 1).toUpperCase()} color={l()?.color ?? undefined} size={z} />
      ) : (
        <View style={{ width: z, height: z, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
          <Icon name="terminal" size={z - 4} tone="d" />
        </View>
      )}
      {dot() ? <View style={{ position: "absolute", right: -3, top: -3, width: 7, height: 7, borderRadius: 4, borderWidth: 1, borderColor: ds.elev, backgroundColor: statusColor(dot()!) ?? palette.d }} /> : null}
    </View>
  );
}

/** What a row says on its right (`.ss-swst`): here, or its state and the tab it is open in. */
function stateText(name: string, here: string | undefined): string {
  if (name === here) return "here";
  const st = stateOf(name);
  const word = st === "needs-you" ? "needs you" : st === "stopped" ? "stopped" : "running";
  const w = whereOpen(name);
  const t = w && deskTabs().find((x) => x.id === w.tab);
  return t ? `${word} · open in ${tabName(t)}` : word;
}

/** The list: the sessions in no folder, then each folder's, those matching the filter. */
function groupsOf(q: string): { name: string; rows: Session[] }[] {
  const hit = (s: Session) => !q || `${s.name} ${s.dir ?? ""}`.toLowerCase().includes(q);
  const known = new Set(folders().map((f) => f.name));
  return [
    { name: "No folder", rows: sessions().filter((s) => (!s.folder || !known.has(s.folder)) && hit(s)) },
    ...folders().map((f) => ({ name: f.name, rows: sessions().filter((s) => s.folder === f.name && hit(s)) })),
  ].filter((g) => g.rows.length);
}

const WIDTH = 340;

/**
 * The open switcher, over everything (the terminals included): mount it once, after them. Hung under the control
 * that opened it, else under its pane's header name.
 */
export function SwitcherHost() {
  const open = computed(() => {
    const id = opened()?.pane ?? splitAsk()?.pane;
    return deskTabs().flatMap((t) => t.panes).find((x) => x.id === id) ?? null;
  });
  const under = (pane: string): MenuAt => {
    const b = boxOf(pane);
    return b ? { x: b.x + 4, y: b.y + 2, w: 200, h: 24 } : { x: 0, y: 0 };
  };
  return (
    <Each of={open() ? [open()!] : []} key={(x: { id: string }) => x.id}>
      {(x: () => { id: string; session: string }) => <Switcher pane={() => x().id} session={() => x().session} at={() => under(x().id)} />}
    </Each>
  );
}

/** The switcher of `pane`, hung under its header's name (or the control that opened it). */
function Switcher(p: { pane: () => string; session: () => string; at: () => MenuAt }) {
  const q = signal("");
  const sel = signal(0);
  const groups = computed(() => groupsOf(q().trim().toLowerCase()));
  const flat = computed(() => groups().flatMap((g) => g.rows));
  const ask = () => (splitAsk()?.pane === p.pane() ? splitAsk() : null);
  const at = () => opened()?.at ?? p.at();
  const h = () => Math.min(460, H() - 80);
  const left = () => Math.max(4, Math.min(at().x, W() - WIDTH - 4));
  const top = () => Math.min(at().y + (at().h ?? 0) + 4, H() - 120);

  const pick = (s: Session | undefined) => {
    if (!s) return;
    const split = ask();
    shut();
    if (split) splitPane(p.pane(), split.dir, s.name);
    else if (s.name !== p.session()) swapPane(p.pane(), s.name);
  };
  const fresh = () => {
    const split = ask();
    shut();
    landIn.set({ pane: p.pane(), dir: split?.dir });
    draft.set({});
    screen.set("new-agent");
  };
  // The foot (New session…) is the last stop of Up / Down.
  const move = (by: number) => sel.set(Math.max(0, Math.min(flat().length, sel() + by)));
  const enter = () => (sel() < flat().length ? pick(flat()[sel()]) : fresh());
  cleanup(keymap.bind({ escape: shut, up: () => move(-1), down: () => move(1), enter }, { when: "always" }));
  cleanup(() => flyoutAt("switcher", null));

  return (
    // A press outside closes it; over the views, as a menu is (`watchMenus`).
    <View style={{ position: "fixed", left: 0, top: 0, width: W(), height: H() }} onPress={shut}>
      <View
        onPress={() => undefined}
        focusable={false}
        accessibilityLabel="Show a session in this pane"
        onLayout={(e: any) => flyoutAt("switcher", { x: left(), y: top(), w: WIDTH, h: Math.round(e?.bounds?.size?.height ?? 0) })}
        style={{ position: "absolute", left: left(), top: top() }}
      >
        <MenuList width={WIDTH} style={{ width: WIDTH, maxHeight: h(), paddingHorizontal: 0 }}>
          {/* `.ss-swq` */}
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6, paddingTop: 2, paddingBottom: 6, paddingHorizontal: 8, flexShrink: 0 }}>
            <Icon name="search" size={12} tone="d" />
            <Input
              value={q()}
              autoFocus
              placeholder="Filter sessions"
              accessibilityLabel="Filter sessions"
              ref={(r: any) => [0, 50, 200].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
              submitBehavior="submit"
              onSubmit={enter}
              onChange={({ value }: any) => {
                q.set(value);
                sel.set(0);
              }}
              style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, paddingHorizontal: 6, fontSize: 13, color: palette.ink, placeholderColor: palette.dd, backgroundColor: ds.bg, borderWidth: 1, borderColor: ds.ind, borderRadius: 4 }}
            />
          </View>
          <View style={{ flexGrow: 1, flexShrink: 1, minHeight: 0, overflow: "hidden" }}>
            {groups().length ? (
              groups().map((g) => (
                <View style={{ flexShrink: 0 }}>
                  <Text style={{ paddingTop: 6, paddingBottom: 2, paddingHorizontal: 12, fontSize: 11, letterSpacing: 1.1, color: palette.d }}>{g.name.toUpperCase()}</Text>
                  {g.rows.map((s) => (
                    <Row s={s} here={s.name === p.session()} on={() => flat()[sel()]?.name === s.name} state={() => stateText(s.name, p.session())} onPress={() => pick(s)} />
                  ))}
                </View>
              ))
            ) : (
              <Text style={{ paddingHorizontal: 12, paddingVertical: 6, fontSize: 12, color: palette.d }}>No session matches</Text>
            )}
          </View>
          <MenuRule />
          <View style={{ marginHorizontal: 4, borderRadius: 5, backgroundColor: sel() === flat().length ? ds.elevHover : undefined, flexShrink: 0 }}>
            <MenuRow text="New session…" icon="plus" onPress={fresh} />
          </View>
        </MenuList>
      </View>
    </View>
  );
}

/** A session's row (`.ss-swrow`, 24 high): its mark, its name (dimmed when stopped), what it is doing and where. */
function Row(p: { s: Session; here: boolean; on: () => boolean; state: () => string; onPress: () => void }) {
  const stopped = () => stateOf(p.s.name) === "stopped";
  return (
    <View
      accessibilityLabel={`Session ${p.s.name}`}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: palette.bar }}
      style={{ height: 24, marginHorizontal: 4, paddingHorizontal: 8, flexDirection: "row", alignItems: "center", gap: 8, borderRadius: 5, borderWidth: 1, borderColor: p.here ? ds.hair : "transparent", backgroundColor: p.on() ? ds.elevHover : p.here ? palette.chip : undefined, cursor: "pointer", flexShrink: 0 }}
    >
      <Mark s={() => p.s} />
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, color: stopped() ? palette.d : palette.ink }}>{p.s.name}</Text>
      <View style={{ flexGrow: 1 }} />
      <Text style={{ numberOfLines: 1, flexShrink: 1000, minWidth: 0, fontSize: 12, color: stateOf(p.s.name) === "needs-you" ? palette.at : palette.d }}>{p.state()}</Text>
    </View>
  );
}
