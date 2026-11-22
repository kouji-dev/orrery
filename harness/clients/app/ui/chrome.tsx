// The host's chrome (decision 0146 §1): the title bar, the tab's header, the
// key bar, the status row, and the frame of each view's block. Drawn as in
// design/ade-terminal (sections agent, tabs, extension-view, view-states,
// narrow).
import { Text, View } from "nsh";
import { post } from "./orrery.js";
import {
  CH,
  CW,
  active,
  clip,
  cols,
  current,
  home,
  innerTab,
  label,
  leaderPending,
  mono,
  notice,
  screen,
  shape,
  spread,
  statusColor,
  statusWord,
  tabs,
  viewFocus,
  viewsHidden,
  type Tab,
} from "./state.js";
import { bodyTop, inner, type Block } from "./geometry.js";

const row = { height: CH, flexDirection: "row" as const };
const muted = mono ? undefined : "#8b949e";
const accent = mono ? undefined : "#58a6ff";

function tabLabel(t: Tab, i: number, full: boolean): string {
  const where = t.machine === "this computer" ? "" : ` @${t.machine}`;
  return full ? `${i + 1} ${shape(t.status())} ${t.name}${where}` : `${i + 1} ${shape(t.status())}`;
}

/** `◉ orrery   1 ● claude · shop   2 ◆ …          + New agent   Extensions   Machines`. */
export function TitleBar(p: { onNew: () => void; onExtensions: () => void; onMachines: () => void }) {
  const wide = () => cols() >= 100;
  const tiny = () => cols() < 60;
  return (
    <View style={{ ...row, width: cols() * CW }}>
      <Text style={{ fontWeight: "700" }}>{tiny() ? " ◉ " : " ◉ orrery "}</Text>
      <View style={{ ...row, flexGrow: 1, overflow: "hidden" }}>
        <Each of={tabs()}>
          {(t: () => Tab, i: () => number) => (
            <Text
              onPress={() => active.set(i())}
              numberOfLines={1}
              style={{
                fontWeight: i() === active() ? "700" : "400",
                color: i() === active() ? undefined : muted,
              }}
            >
              {"  "}
              {tabLabel(t(), i(), i() === active() || (wide() && tabs().length <= 4))}
            </Text>
          )}
        </Each>
      </View>
      {wide() ? (
        <View style={row}>
          <Text onPress={p.onNew}>{label("+ New agent")}   </Text>
          <Text onPress={p.onExtensions}>{label("Extensions")}   </Text>
          <Text onPress={p.onMachines}>{label("Machines")}  </Text>
        </View>
      ) : (
        <View style={row}>
          <Text onPress={p.onNew}>{label("+")}   </Text>
          {tiny() ? null : <Text onPress={() => screen.set("commands")}>{label("⋯")}  </Text>}
        </View>
      )}
    </View>
  );
}

/** ` claude · shop    this computer · ~/projects/shop            ● working`, then the rule. */
export function TabHeader() {
  const text = () => {
    const t = current();
    if (!t) return { left: " orrery", right: "" };
    const where = cols() >= 60 ? `    ${t.machine} · ${home(t.cwd)}` : "";
    return { left: clip(` ${t.name}${where}`, cols() - 14), right: t.kind === "agent" ? `${statusWord(t.status())}  ` : "" };
  };
  return (
    <View style={{ height: CH * 2 }}>
      <View style={{ ...row, width: cols() * CW }}>
        <Text style={{ flexGrow: 1 }} numberOfLines={1}>
          {text().left}
        </Text>
        {current()?.kind === "agent" ? (
          <Text style={{ color: statusColor(current()!.status()) }}>
            {shape(current()!.status())} {text().right}
          </Text>
        ) : null}
      </View>
      <Text style={{ color: muted }}>{"─".repeat(cols())}</Text>
    </View>
  );
}

/** Under 100 columns: ` Terminal   Changes 3`, then a rule. */
export function InnerTabs() {
  return (
    <View style={{ height: CH * 2 }}>
      <View style={row}>
        <Text
          onPress={() => {
            innerTab.set("terminal");
            post("viewFocus", { key: null });
          }}
          style={{ fontWeight: innerTab() === "terminal" ? "700" : "400" }}
        >
          {" Terminal   "}
        </Text>
        <Each of={inner()}>
          {(v: () => any) => (
            <Text
              onPress={() => {
                innerTab.set(v().key);
                post("viewFocus", { key: v().key });
              }}
              style={{ fontWeight: innerTab() === v().key ? "700" : "400" }}
            >
              {v().title}
              {"   "}
            </Text>
          )}
        </Each>
      </View>
      <Text style={{ color: muted }}>{"─".repeat(cols())}</Text>
    </View>
  );
}

/** The keys of what is on screen, and the machine on the right. */
export function KeyBar() {
  const keys = () => {
    if (leaderPending()) return "  ctrl+space …   t new agent   1-9 tab   w close   e extensions   : commands   ? keys   q quit";
    switch (screen()) {
      case "start":
        return " ↑↓ choose   tab folder   enter start";
      case "new-agent":
        return " ↑↓ choose   tab next   enter start   esc cancel";
      case "close":
      case "quit":
        return " ←→ choose   enter confirm   esc cancel";
      case "extensions":
        return " ↑↓ choose   i install   esc close";
      case "commands":
      case "keys":
        return " ↑↓ choose   enter run   esc close";
      default:
        if (cols() < 60) return "  ctrl+space   ? keys";
        if (cols() < 100) return "  ctrl+space   t new   : commands   ? keys";
        return "  ctrl+space   t new agent   e extensions   m machines   : commands   ? keys";
    }
  };
  return (
    <View style={{ ...row, width: cols() * CW }}>
      <Text style={{ flexGrow: 1, color: muted }} numberOfLines={1}>
        {keys()}
      </Text>
      {cols() >= 60 ? <Text style={{ color: mono ? undefined : "#22c55e" }}>● this computer  </Text> : null}
    </View>
  );
}

/** What just happened, or the other tab that needs you, with the way there. */
export function Banner() {
  const waiting = () => {
    const here = current();
    const i = tabs().findIndex((t) => t !== here && t.status() === "needs-you");
    return i < 0 ? null : { i, t: tabs()[i] };
  };
  return (
    <View style={{ ...row, width: cols() * CW }}>
      {notice() ? (
        <Text numberOfLines={1}>{` ${notice()}`}</Text>
      ) : waiting() ? (
        <View style={{ ...row, flexGrow: 1 }}>
          <Text style={{ flexGrow: 1, color: mono ? undefined : "#f59e0b" }} numberOfLines={1}>
            {` ◆ ${waiting()!.t.name} needs you`}
          </Text>
          <Text onPress={() => active.set(waiting()!.i)}>{label(`Go to tab ${waiting()!.i + 1}`)}  </Text>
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
  const header = () => {
    const width = side() === "right" ? b().w - 1 : b().w;
    const title = `${v().title}${v().dev ? "  dev" : ""}`;
    return spread(` ${title}`, "✕ ", width);
  };
  const focused = () => viewFocus() === v().key;
  const body = () => {
    const s = v().state;
    if (s === "stopped")
      return (
        <View style={{ paddingLeft: CW }}>
          <Text style={{ color: mono ? undefined : "#f85149" }}>✗ This view stopped</Text>
          <Text numberOfLines={3}>{`  ${clip(String(v().detail ?? ""), b().w * 3 - 4)}`}</Text>
          <Text onPress={() => post("reload", { key: v().key })} style={{ color: accent }}>
            {label("Reload")}
          </Text>
        </View>
      );
    if (s === "refused")
      return (
        <View style={{ paddingLeft: CW }}>
          <Text style={{ color: mono ? undefined : "#f59e0b" }}>◆ Refused</Text>
          <Text numberOfLines={3}>{`  ${v().detail?.why ?? "a call it did not declare"}. Nothing ran.`}</Text>
          <Text numberOfLines={3} style={{ color: muted }}>{`  ${v().detail?.fix ?? ""}`}</Text>
          <Text onPress={() => post("reload", { key: v().key })} style={{ color: accent }}>
            {label("Reload")}
          </Text>
        </View>
      );
    if (s === "stale")
      return (
        <Text numberOfLines={1} style={{ color: mono ? undefined : "#f85149" }}>
          {` ✗ ${clip(String(v().detail ?? ""), b().w - 4)} (the last good view still runs)`}
        </Text>
      );
    return null;
  };
  return (
    <View style={{ position: "absolute", left: b().x * CW, top: (b().y - bodyTop) * CH, width: b().w * CW, height: b().h * CH, flexDirection: "row" }}>
      {side() === "right" ? <Text style={{ color: muted, width: CW }}>{"│\n".repeat(b().h).trimEnd()}</Text> : null}
      <View style={{ flexGrow: 1 }}>
        {side() === "below" ? <Text style={{ color: muted }}>{"─".repeat(b().w)}</Text> : null}
        {side() === "tab" || side() === "inner" ? null : (
          <View style={row}>
            <Text numberOfLines={1} style={{ flexGrow: 1, fontWeight: focused() ? "700" : "400" }} onPress={() => post("viewFocus", { key: v().key })}>
              {header().slice(0, -2)}
            </Text>
            <Text onPress={() => viewsHidden.set(true)}>✕ </Text>
          </View>
        )}
        {body()}
      </View>
      {side() === "left" ? <Text style={{ color: muted, width: CW }}>{"│\n".repeat(b().h).trimEnd()}</Text> : null}
    </View>
  );
}

