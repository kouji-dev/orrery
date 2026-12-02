// The host's chrome (decision 0146 §1): the title bar, the tab's header, the
// key bar, the status row, and the frame of each view's block. Drawn as in
// design/ade-terminal (sections agent, tabs, extension-view, view-states,
// narrow).
import { Text, View } from "nsh";
import { call, explain, params, post } from "./orrery.js";
import {
  C,
  CH,
  CW,
  LOCAL,
  active,
  away,
  clip,
  cols,
  current,
  home,
  innerTab,
  layoutMode,
  refocus,
  layoutPick,
  leaderPending,
  machineOf,
  mono,
  say,
  notice,
  screen,
  shape,
  statusBg,
  statusColor,
  statusWord,
  tabs,
  viewFocus,
  type Tab,
  type ViewInfo,
} from "./state.js";
import { bodyTop, inner, type Block, type Region } from "./geometry.js";
import { hideView, Outline, placeWords, showInPane } from "./layout.js";
import { machineDots, reconnect } from "./machines.js";
import { asksLines } from "./extensions.js";
import { Gap } from "./panels.js";
import { Badge, Button, Tab as TabItem, Tabs } from "./sdk/ui.js";
import { JsonSurface } from "./catalog/index.js";

const row = { height: CH, flexDirection: "row" as const };

/** A tab's shape: `◌` while its machine is out of reach (design: machine-lost). */
function tabShape(t: Tab): string {
  return away(t) ? "◌" : shape(t.status());
}
function tabColor(t: Tab): string | undefined {
  return away(t) ? C.at : statusColor(t.status());
}
function tabName(t: Tab): string {
  return t.machine === LOCAL ? t.name : `${t.name} @${t.machine}`;
}

/** A button of the title bar; the screen it opens is drawn as the active tab (`.tabon`). */
function BarButton(p: { text: string; on: boolean; onPress: () => void }) {
  return p.on ? (
    <Text onPress={p.onPress} style={{ backgroundColor: C.term, fontWeight: "700" }}>
      {mono ? `[${p.text}]` : ` ${p.text} `}
    </Text>
  ) : (
    <Button text={p.text} onPress={p.onPress} />
  );
}

/**
 * The edge row, then `◉rrery  beta  v0.5.0  1 ● claude · shop ✕▕ 2 ◆ … ✕▕      + New agent  Extensions  Machines`.
 * Every tab is a box one row tall, like the buttons (design: agents-and-tabs): `▁` at the foot of the row above
 * it is its top edge, `▕` in the cell after it its right edge, a blank apart from the next tab. The shown tab's
 * edges are in the accent, on the accent's tint, its name bold in the accent; the others' edges are dim.
 * A click on a tab shows it; its ✕ closes it (`onClose` asks first for a running agent).
 */
export function TitleBar(p: { onNew: () => void; onExtensions: () => void; onMachines: () => void; onClose: (i: number) => void }) {
  const wide = () => cols() >= 100;
  const tiny = () => cols() < 60;
  // Every tab is named, with its ✕, when all of them fit at 100 columns or more; else only the shown one is,
  // and the others fold to `2 ◆` (a click shows one, then its ✕ is there). No ✕ under 60 columns.
  // The brand (design system: the wordmark is the name with the mark as its O): ` ◉rrery`, a `beta` badge, and
  // the version from 100 columns up. Under 60 columns the mark alone.
  const named = () => tabs().reduce((n, t) => n + [...tabName(t)].length + 9, 0);
  const left = (brand: number) => cols() - brand - (wide() ? 38 : 8);
  // The version is the first thing to go: it shows only while every tab still has its name beside it.
  const version = () => {
    const v = wide() && params.version ? ` v${params.version}` : "";
    return v && named() <= left(16 + v.length) ? v : "";
  };
  const allFit = () => named() <= left(tiny() ? 3 : 16 + version().length);
  const full = (i: number) => i === active() || (wide() && allFit());
  const hasX = (i: number) => !tiny() && full(i);
  const screenIs = (...s: string[]) => s.includes(screen() ?? "");
  const shown = (i: number) => i === active() && !screenIs("extensions", "machines", "machine-add");
  // The cells before the first tab: ` ◉`, the wordmark, the badge, the version and two blanks (` ◉ ` when tiny).
  const brand = () => (tiny() ? 3 : 16 + version().length);
  // A tab's name as the bar shows it, and its cells after its leading blank, its right edge included.
  const label = (t: Tab, i: number) => (full(i) ? ` ${tabName(t)} ` : " ");
  const span = (t: Tab, i: number) => String(i + 1).length + 1 + 1 + [...label(t, i)].length + (hasX(i) ? 2 : 0) + 1;
  return (
    <View style={{ height: CH * 2, width: cols() * CW }}>
      {/* The tabs' top edges: a lower eighth at the foot of this row, which keeps the body's colour. */}
      <Text numberOfLines={1}>
        <Text>{" ".repeat(brand())}</Text>
        {tabs().map((t, i) => [" ", <Text style={{ color: shown(i) ? C.ac : C.dd }}>{"▁".repeat(span(t, i))}</Text>])}
      </Text>
      <View style={{ ...row, width: cols() * CW, backgroundColor: C.bar }}>
        {/* One paragraph of spans: a glyph in a Text of its own is laid out as a status dot, a Cell apart. */}
        <Text numberOfLines={1} style={{ flexGrow: 1 }}>
          <Text style={{ color: C.ac }}> ◉</Text>
          {tiny() ? <Text> </Text> : <Text style={{ fontWeight: "700" }}>rrery </Text>}
          {/* Without colour the badge keeps its shape, as a button does. */}
          {tiny() ? null : <Text style={{ color: C.at, backgroundColor: C.bgAt }}>{mono ? "[beta]" : " beta "}</Text>}
          {version() ? <Text style={{ color: C.d }}>{version()}</Text> : null}
          {tiny() ? null : <Text>{"  "}</Text>}
          {tabs().map((t, i) => {
            const on = shown(i);
            // The accent's tint (`bgAc`): the client's last pass draws it over the bar (`tui::graphite`).
            const bg = on ? C.bgAc : undefined;
            const show = () => active.set(i);
            return [
              <Text onPress={show} style={{ color: C.d, backgroundColor: bg }}>{` ${i + 1} `}</Text>,
              <Text onPress={show} style={{ color: tabColor(t), backgroundColor: bg }}>{tabShape(t)}</Text>,
              // nsh 0.6.1 draws a pressable text's hue as its nearest ANSI colour (here magenta), not the hex: the
              // last pass draws the accent in its place.
              <Text onPress={show} style={{ fontWeight: on ? "700" : "400", color: on ? C.ac : C.d2, backgroundColor: bg }}>
                {label(t, i)}
              </Text>,
              hasX(i) ? (
                <Text onPress={() => p.onClose(i)} style={{ color: on ? C.d : C.dd, backgroundColor: bg }}>
                  {"✕ "}
                </Text>
              ) : null,
              // The right edge: a right eighth, which meets the top edge at the corner.
              <Text style={{ color: on ? C.ac : C.dd }}>▕</Text>,
            ];
          })}
        </Text>
        {wide() ? (
          <View style={row}>
            <Button text="+ New agent" kind="primary" onPress={p.onNew} />
            <Gap />
            <BarButton text="Extensions" on={screenIs("extensions")} onPress={p.onExtensions} />
            <Gap />
            <BarButton text="Machines" on={screenIs("machines", "machine-add")} onPress={p.onMachines} />
            <Gap />
          </View>
        ) : (
          <View style={row}>
            <Button text="+" kind="primary" onPress={p.onNew} />
            <Gap />
            {tiny() ? null : <Button text="⋯" onPress={() => screen.set("commands")} />}
            {tiny() ? null : <Gap />}
          </View>
        )}
      </View>
    </View>
  );
}

/** ` claude · shop    this computer · ~/projects/shop            ● working `, then the rule. */
export function TabHeader() {
  const t = () => current();
  const where = () => {
    const tab = t();
    if (!tab || cols() < 60) return "";
    // The route beside the machine's name (decision 0161): `(ssh)` or `(relay)`.
    return `    ${tab.machine === LOCAL ? LOCAL : `${tab.machine} (${machineOf(tab.machine)?.how ?? "ssh"})`} · ${home(tab.cwd)}`;
  };
  const word = () => (away(t()) ? "reconnecting" : statusWord(t()!.status()));
  return (
    <View style={{ height: CH * 2 }}>
      <View style={{ ...row, width: cols() * CW }}>
        <Text numberOfLines={1} style={{ flexGrow: 1 }}>
          <Text style={{ fontWeight: "700" }}>{` ${clip(t()?.name ?? "orrery", cols() - 18)}`}</Text>
          <Text style={{ color: C.d }}>{where()}</Text>
        </Text>
        {t()?.kind === "agent" ? (
          <View style={row}>
            <Badge text={`${tabShape(t()!)} ${word()}`} fg={tabColor(t()!)} bg={away(t()) ? C.bgAt : statusBg(t()!.status())} />
            <Gap />
          </View>
        ) : null}
      </View>
      {/* The keys' owner shows in the accent: here, the agent's terminal (no view has them). */}
      <Text style={{ color: !viewFocus() && current() ? C.ac : C.dd }}>{"─".repeat(cols())}</Text>
    </View>
  );
}

/** Under 100 columns: ` Terminal   Changes 3 `, then a rule; the shown one is tinted. */
export function InnerTabs() {
  const tab = (key: string, title: string, onPress: () => void) => <TabItem title={title} on={innerTab() === key} onPress={onPress} />;
  return (
    <View style={{ height: CH * 2 }}>
      <Tabs>
        {tab("terminal", "Terminal", () => {
          innerTab.set("terminal");
          post("viewFocus", { key: null });
        })}
        <Each of={inner()}>
          {(v: () => any) => (
            <View style={row}>
              <Gap />
              {tab(v().key, v().title, () => {
                innerTab.set(v().key);
                post("viewFocus", { key: v().key });
              })}
            </View>
          )}
        </Each>
      </Tabs>
      <Text style={{ color: C.dd }}>{"─".repeat(cols())}</Text>
    </View>
  );
}

type Keys = { lead: string | null; pairs: [string, string][] };
const only = (...pairs: [string, string][]): Keys => ({ lead: null, pairs });

/** The keys of what is on screen (`ctrl+space`, then each key in the accent), and the machines on the right. */
export function KeyBar() {
  const keys = (): Keys => {
    if (leaderPending())
      return {
        lead: `${params.leader} …`,
        pairs: [["t", "new"], ["1-9", "tab"], ["w", "close"], ["e", "extensions"], ["m", "machines"], ["g", "views"], ["l", "layout"], [":", "commands"], ["?", "keys"], ["q", "quit"]],
      };
    if (layoutMode()) return only(["←↓→", "move"], ["- +", "resize"], ["h", "hide"], ["tab", "next block"], ["enter", "done"], ["esc", "undo"]);
    switch (screen()) {
      case "start":
        return only(["↑↓", "choose"], ["tab", "folder"], ["enter", "start"]);
      case "new-agent":
        return only(["↑↓", "agent"], ["←→", "where"], ["tab", "next"], ["enter", "start"], ["esc", "cancel"]);
      case "machines":
        return only(["↑↓", "choose"], ["enter", "open"], ["a", "add"], ["r", "reconnect"], ["x", "remove"], ["esc", "close"]);
      case "machine-add":
        return only(["tab", "next"], ["enter", "connect"], ["esc", "cancel"]);
      case "close":
        return only(["←→", "choose"], ["enter", "confirm"], ["esc", "cancel"]);
      case "quit":
        return only(["←→", "choose"], ["enter", "quit"], ["s", "stop all and quit"], ["esc", "cancel"]);
      case "extensions":
        return only(["↑↓", "choose"], ["tab", "filter"], ["i", "install"], ["esc", "close"]);
      case "commands":
      case "keys":
        return only(["↑↓", "choose"], ["enter", "run"], ["esc", "close"]);
      default:
        if (cols() < 60) return { lead: params.leader, pairs: [["?", "keys"]] };
        if (cols() < 100) return { lead: params.leader, pairs: [["t", "new"], [":", "commands"], ["?", "keys"]] };
        return { lead: params.leader, pairs: [["t", "new agent"], ["e", "extensions"], ["m", "machines"], ["g", "views"], [":", "commands"], ["?", "keys"]] };
    }
  };
  return (
    <View style={{ ...row, width: cols() * CW, backgroundColor: C.bar }}>
      {/* One row always: after the leader the list is the longest (it wrapped at 120 columns), so it is cut, not wrapped. */}
      <Text numberOfLines={1} style={{ flexGrow: 1, flexShrink: 1 }}>
        {" "}
        {keys().lead ? <Text style={{ backgroundColor: C.chip, color: C.d2 }}>{` ${keys().lead} `}</Text> : null}
        {keys().lead ? "  " : null}
        {keys().pairs.map(([k, what]) => [<Text style={{ color: C.ac }}>{k}</Text>, <Text style={{ color: C.d }}>{` ${what}${leaderPending() ? "  " : "   "}`}</Text>])}
      </Text>
      {cols() >= 60 && !leaderPending() ? (
        <Text numberOfLines={1}>
          {machineDots(Math.floor(cols() / 2)).map((m) => [
            <Text style={{ color: m.on ? C.ok : C.d }}>{m.on ? "● " : "○ "}</Text>,
            <Text style={{ color: C.d2 }}>{`${m.name}  `}</Text>,
          ])}
        </Text>
      ) : null}
    </View>
  );
}

/** What just happened (`.bg-ok` / `.bg-er`), or the other tab that needs you (`.bg-at`), with the way there. */
export function Banner() {
  const waiting = () => {
    const here = current();
    const i = tabs().findIndex((t) => t !== here && t.status() === "needs-you");
    return i < 0 ? null : { i, t: tabs()[i] };
  };
  // The focused tab's machine is out of reach: the tab stays, the agent runs on.
  const lost = () => {
    const t = current();
    if (!away(t)) return null;
    const m = machineOf(t!.machine);
    const said = m?.state === "lost" && m.retryIn ? `Retrying in ${m.retryIn} s.` : m?.state === "offline" ? "It is offline." : "Reconnecting…";
    return { name: t!.machine, text: ` The agent keeps running there. ${said}`, offline: m?.state === "offline" };
  };
  const tint = () => {
    const n = notice();
    if (n) return n.startsWith("✓") ? { fg: C.ok, bg: C.bgOk } : n.startsWith("✗") ? { fg: C.er, bg: C.bgEr } : { fg: undefined, bg: C.bar };
    return { fg: C.at, bg: C.bgAt };
  };
  return (
    <View style={{ ...row, width: cols() * CW, backgroundColor: notice() || lost() || waiting() ? tint().bg : undefined }}>
      {notice() ? (
        <Text numberOfLines={1} style={{ color: tint().fg }}>{` ${notice()}`}</Text>
      ) : lost() ? (
        <View style={{ ...row, flexGrow: 1 }}>
          <Text style={{ color: C.at }}>{` ◌ Lost the connection to `}</Text>
          <Text style={{ color: C.at, fontWeight: "700" }}>{lost()!.name}</Text>
          <Text style={{ flexGrow: 1, color: C.at }} numberOfLines={1}>
            {`.${lost()!.text}`}
          </Text>
          <Button text={lost()!.offline ? "Reconnect" : "Retry now"} kind="primary" onPress={() => reconnect(lost()!.name)} />
          <Gap />
        </View>
      ) : waiting() ? (
        <View style={{ ...row, flexGrow: 1 }}>
          <Text style={{ color: C.at }}> ◆ </Text>
          <Text style={{ color: C.at, fontWeight: "700" }} numberOfLines={1}>
            {waiting()!.t.name}
          </Text>
          <Text style={{ flexGrow: 1, color: C.at }} numberOfLines={1}>
            {" needs you"}
          </Text>
          <Button text={`Go to tab ${waiting()!.i + 1}`} kind="primary" onPress={() => active.set(waiting()!.i)} />
          <Gap />
        </View>
      ) : null}
    </View>
  );
}

/**
 * A view's block (decision 0142 §6, design view-states): the frame and header
 * are the host's; inside, the view draws, or the shell says why it cannot.
 */
export function BlockFrame(p: { block: () => Block }) {
  const b = () => p.block();
  const v = () => b().view;
  const side = () => b().side;
  const focused = () => viewFocus() === v().key;
  // The block that has the keys draws its edge and title in the accent (no colour: its title is bold).
  const edge = () => (focused() ? C.ac : C.dd);
  const titleRoom = () => Math.max(4, (side() === "right" || side() === "left" ? b().w - 1 : b().w) - 4);
  const body = () => {
    const s = v().state;
    if (layoutMode()) return <Outline w={side() === "right" || side() === "left" ? b().w - 1 : b().w} h={b().h - 1} />;
    // A JSON surface is drawn here by the shell (decision 0155); a press gives the keys back to the agent.
    if (v().kind === "json") return <JsonSurface surface={v()} onPressed={() => refocus.update((n) => n + 1)} />;
    // A linked view asks for more (decision 0147 §4): the app asks, the view waits.
    if (s === "consent")
      return (
        <View style={{ paddingLeft: CW }}>
          <View style={row}>
            <Badge text={`◆ ${clip(v().title, titleRoom())} asks for more`} fg={C.at} bg={C.bgAt} />
          </View>
          <Text style={{ color: C.d }}> It will be able to</Text>
          <Each of={asksLines(v().detail?.asks ?? [])}>
            {(line: () => [string, string]) => (
              <View style={row}>
                <Text> </Text>
                <Badge text={line()[0]} fg={C.at} bg={C.bgAt} />
                <Text numberOfLines={1}>{`  ${line()[1]}`}</Text>
              </View>
            )}
          </Each>
          <Text numberOfLines={2} style={{ color: C.d }}>
            {" It cannot use anything else it did not ask for."}
          </Text>
          <View style={row}>
            <Gap />
            <Button text="Allow and reload" kind="primary" onPress={() => call("consent", { key: v().key, allow: true }).catch((e) => say(`✗ ${explain(e)}`))} />
          </View>
          <View style={row}>
            <Gap />
            <Button text="Keep the last version" onPress={() => call("consent", { key: v().key, allow: false }).catch(() => {})} />
          </View>
        </View>
      );
    if (s === "stopped")
      return (
        <View style={{ paddingLeft: CW }}>
          <View style={row}>
            <Badge text="✗ This view stopped" fg={C.er} bg={C.bgEr} />
          </View>
          <Text numberOfLines={3} style={{ color: C.d }}>{`  ${clip(String(v().detail ?? ""), b().w * 3 - 4)}`}</Text>
          <View style={row}>
            <Button text="Reload" kind="primary" onPress={() => post("reload", { key: v().key })} />
          </View>
        </View>
      );
    if (s === "refused")
      return (
        <View style={{ paddingLeft: CW }}>
          <View style={row}>
            <Badge text="◆ Refused" fg={C.at} bg={C.bgAt} />
          </View>
          <Text numberOfLines={3}>{`  ${v().detail?.why ?? "a call it did not declare"}. Nothing ran.`}</Text>
          <Text numberOfLines={3} style={{ color: C.d }}>{`  ${v().detail?.fix ?? ""}`}</Text>
          <View style={row}>
            <Button text="Reload" onPress={() => post("reload", { key: v().key })} />
          </View>
        </View>
      );
    if (s === "building")
      return (
        <Text numberOfLines={1} style={{ color: C.d }}>
          {clip(" ◌ building… (the last good view still runs)", b().w - 1)}
        </Text>
      );
    if (s === "stale")
      return (
        <Text numberOfLines={1} style={{ color: C.er }}>
          {` ✗ ${clip(String(v().detail ?? ""), b().w - 4)} (the last good view still runs)`}
        </Text>
      );
    return null;
  };
  return (
    <View style={{ position: "absolute", left: b().x * CW, top: (b().y - bodyTop) * CH, width: b().w * CW, height: b().h * CH, flexDirection: "row" }}>
      {side() === "right" ? <Text style={{ color: edge(), width: CW }}>{"│\n".repeat(b().h).trimEnd()}</Text> : null}
      <View style={{ flexGrow: 1 }}>
        {side() === "below" ? <Text style={{ color: edge() }}>{"─".repeat(b().w)}</Text> : null}
        {side() === "tab" || side() === "inner" ? null : (
          // The header (`.bgp`): the title, then `dev`, then ✕; in layout mode where it is, and ✥ on the one that moves (`.sel`).
          <View style={{ ...row, backgroundColor: layoutMode() ? C.sel : C.bar }}>
            {b().tabs && !layoutMode() ? (
              // The pane's views as tabs (decision 0160 §1): the shown one bold, in the accent with the keys.
              <Text numberOfLines={1}>
                {" "}
                {b().tabs!.map((t) => {
                  const on = t.key === v().key;
                  return [
                    <Text
                      onPress={() => showInPane(b().side as Region, t.key)}
                      style={{ fontWeight: on ? "700" : "400", color: on ? (focused() ? C.ac : undefined) : C.d }}
                    >
                      {tabLabel(t, b().tabs!)}
                    </Text>,
                    "  ",
                  ];
                })}
              </Text>
            ) : (
              <Text
                numberOfLines={1}
                style={{ fontWeight: !mono || focused() || layoutMode() ? "700" : "400", color: focused() ? C.ac : undefined }}
                onPress={() => v().kind !== "json" && post("viewFocus", { key: v().key })}
              >
                {` ${clip(v().title, titleRoom())}`}
              </Text>
            )}
            <Text numberOfLines={1} style={{ flexGrow: 1, color: layoutMode() ? C.d2 : C.d }}>
              {layoutMode() ? `  ${placeWords(v()).replace(", ", " · ")}` : v().dev ? "  dev" : ""}
            </Text>
            {layoutMode() ? (
              <Text onPress={() => layoutPick.set(v().key)} style={{ color: C.ac }}>
                {layoutPick() === v().key ? "✥ " : "  "}
              </Text>
            ) : (
              <Text onPress={() => hideView(v().key)} style={{ color: C.d }}>
                {"✕ "}
              </Text>
            )}
          </View>
        )}
        {body()}
      </View>
      {side() === "left" ? <Text style={{ color: edge(), width: CW }}>{"│\n".repeat(b().h).trimEnd()}</Text> : null}
    </View>
  );
}

/** A pane tab's name: the title, and the extension's id when another view of the pane has the same title. */
function tabLabel(t: ViewInfo, all: ViewInfo[]): string {
  return all.filter((x) => x.title === t.title).length > 1 ? `${t.title} ${t.ext}` : t.title;
}

/**
 * The popup's frame (decision 0160 §7, design: places): the surface's title in
 * bold on the chip fill, `esc` at its right end; the view draws under it.
 */
export function PopupFrame(p: { block: () => Block; onClose: () => void }) {
  const b = () => p.block();
  const why = () => {
    const v = b().view;
    if (v.state !== "stopped" && v.state !== "refused" && v.state !== "consent") return "";
    return ` ${clip(String(v.detail?.why ?? v.detail ?? v.state), b().w * 3 - 2)}`;
  };
  return (
    <View style={{ position: "absolute", left: b().x * CW, top: b().y * CH, width: b().w * CW, height: b().h * CH, backgroundColor: C.bar }}>
      <View style={{ ...row, backgroundColor: C.chip }}>
        <Text numberOfLines={1} style={{ flexGrow: 1, fontWeight: "700" }}>{` ${clip(b().view.title, b().w - 6)}`}</Text>
        <Text onPress={p.onClose} style={{ color: C.d }}>
          {"esc "}
        </Text>
      </View>
      {why() ? (
        <Text numberOfLines={3} style={{ color: C.d }}>
          {why()}
        </Text>
      ) : (
        // Blank cells, not only a fill: the panes' edges under the popup showed through its empty rows.
        <Text>{Array(Math.max(0, b().h - 1)).fill(" ".repeat(b().w)).join("\n")}</Text>
      )}
    </View>
  );
}
