// Orrery's own agent, drawn natively in its tab (plan 53 F2, F3): the
// session the host attached (src/session.rs), the catalog drawing every
// block, the input and consent the app's own. And an extension's JSON
// surface (decision 0124, F6) drawn by the same catalog in its block.
//
// Mount, for a tab whose launcher is `orrery`:
//   <OrreryTab id={tab.id} session="new" visible={() => current()?.id === tab.id} />
// and call `orrery_app::session::serve(&core, node, token)` once in main.rs.
import { cleanup, effect, keymap, signal, Text, View } from "nsh";
import { call, explain, on } from "../orrery.js";
import { turns } from "../panels.js";
import { CatalogNode } from "./node.js";
import { color, muted } from "./look.js";
import { pending, Screen, type Ctx, type Send } from "./screen.js";
import type { Status } from "../state.js";
import { desktop } from "../sdk/ui.js";
import { DeskNode, DeskTab } from "./desktop.js";

export { CatalogNode, fromSurface } from "./node.js";

const col = { flexDirection: "column" as const };

export interface OrreryTabProps {
  /** The tab's own id: the host keys the session by it. */
  id: string;
  /** A session id on the node, or `new` (the default) to start one. */
  session?: string;
  /** The folder a new session works in; none: the node's own. */
  folder?: string;
  /** Keys reach this tab only while it shows. */
  visible?: () => boolean;
  /** The session's id once attached, for the tab's name. */
  onSession?: (id: string) => void;
  /** What its agent does, as it changes. */
  onStatus?: (s: Status) => void;
  /** The shell's view opener (the desktop's "open changes →", the review card): a view's `<ext>:<surface>` key. */
  open?: (viewKey: string) => void;
}

/** One Orrery session in an app tab. */
export function OrreryTab(p: OrreryTabProps) {
  const state = signal<any>(null);
  const conn = signal<unknown>(null);
  const failed = signal<string | null>(null);
  const said = signal<string | null>(null);
  const draft = signal("");
  const visible = p.visible ?? (() => true);

  const stopState = on("session.state", (f: any) => {
    if (f?.key !== p.id) return;
    conn.set(f.conn);
    state.set(f.state);
    p.onStatus?.(pending(f.state).length ? "needs-you" : f.state?.live ? "working" : "idle");
  });
  const stopLost = on("session.lost", (f: any) => {
    if (f?.key !== p.id) return;
    failed.set(f.why);
    p.onStatus?.("idle");
  });
  // A JSON surface's `prompt.stage` (decision 0155): the input of the tab that shows.
  const stopStage = on("surface.stage", (f: any) => visible() && typeof f?.text === "string" && draft.set(f.text));
  call<any>("session.open", { key: p.id, session: p.session ?? "new", folder: p.folder })
    .then((ack) => {
      if (ack?.conn != null) conn.set(ack.conn);
      if (ack?.session) p.onSession?.(ack.session);
    })
    .catch((e) => {
      failed.set(explain(e));
      p.onStatus?.("exited");
    });

  const send: Send = (request) => {
    said.set(null);
    call("session.send", { key: p.id, request }).catch((e) => said.set(explain(e)));
  };
  // What `sendText` sends this agent (its comments): a turn, after the same question.
  turns.set(p.id, (text) => call("session.send", { key: p.id, request: { t: "turn.submit", input: { text } } }));
  cleanup(() => turns.delete(p.id));

  // While a prompt is asked and this tab shows: y a n d answer it, Esc stops the turn.
  effect(() => {
    const s = state();
    if (!visible() || !s) return;
    const open = pending(s);
    const binds: Record<string, () => void> = {};
    if (open.length > 0) {
      const answer = (a: string) => () => send({ t: "consent.answer", prompt: open[0].id, answer: a });
      Object.assign(binds, { y: answer("allow-once"), a: answer("allow-always"), n: answer("deny"), d: answer("deny-always") });
    }
    if (s.live) binds.escape = () => send({ t: "turn.cancel", turn: s.live });
    if (Object.keys(binds).length === 0) return;
    const stop = keymap.bind(binds);
    cleanup(stop);
  });

  cleanup(() => {
    stopState();
    stopLost();
    stopStage();
    call("session.close", { key: p.id }).catch(() => {});
  });

  // The desktop draws the board's transcript (desktop.tsx): mounted once, its parts follow the signals.
  if (desktop) return <DeskTab id={p.id} open={p.open} state={state} conn={conn} failed={failed} said={said} send={send} draft={draft} />;
  const body = () => {
    if (failed()) {
      return (
        <View style={col}>
          <Text style={{ color: color("er"), fontWeight: "700" }}>◆ Orrery is not attached</Text>
          <Text>{failed()}</Text>
        </View>
      );
    }
    const s = state();
    if (!s) return <Text style={{ color: muted }}>◌ attaching to the session…</Text>;
    const c: Ctx = { s, conn: conn(), send, draft };
    return <Screen c={c} />;
  };
  return (
    <View style={{ ...col, flexGrow: 1 }}>
      {body()}
      {said() ? <Text style={{ color: color("er") }}>{`✗ ${said()}`}</Text> : null}
    </View>
  );
}

/**
 * One JSON surface as `orrery.surfaces` lists it (decision 0155): `{key,
 * title, detail: {node, refused, problems}}`, bound by the host. A press goes
 * to the host (`orrery.surface.press`), which runs the host's events; each
 * feed that failed says why and the fix under it. `onPressed` runs after
 * every press, so the shell can give the keys back.
 */
export function JsonSurface(p: { surface: any; onPressed?: () => void }) {
  const said = signal<string | null>(null);
  const s = () => p.surface;
  const d = () => s().detail ?? {};
  const act = (action: string, value: unknown) => {
    said.set(null);
    call("surface.press", { key: s().key, action, value: value ?? null }).catch((e) => said.set(explain(e)));
    p.onPressed?.();
  };
  return (
    <View style={col}>
      {d().refused ? (
        <View style={col}>
          <Text style={{ color: color("er"), fontWeight: "700" }}>◆ Refused</Text>
          <Text>{d().refused}</Text>
        </View>
      ) : d().node ? (
        desktop ? <DeskNode node={d().node} at={s().key} act={act} /> : <CatalogNode node={d().node} at={s().key} act={act} />
      ) : (
        <Text style={{ color: muted }}>{`${s().title ?? s().surface} · nothing to show`}</Text>
      )}
      <Each of={d().problems ?? []}>{(line: () => string) => <Text style={{ color: color("er") }}>{`✗ ${line()}`}</Text>}</Each>
      {said() ? <Text style={{ color: color("er") }}>{`✗ ${said()}`}</Text> : null}
    </View>
  );
}

/** Every installed extension's JSON surfaces, bound by the host. */
export function loadSurfaces(): Promise<any[]> {
  return call<any[]>("surfaces");
}
