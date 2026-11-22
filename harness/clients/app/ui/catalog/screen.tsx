// An Orrery session's screen, drawn from what the host projects
// (src/session.rs `project`): the store's turns and the UI document, every
// component node already bound. The layout, banner, thread, dock, input,
// footer and overlay as the harness declares them (decision 0004); the
// catalog draws every block in them (node.tsx).
import { Text, View } from "nsh";
import { Input } from "nsh/base";
import { CatalogNode, fromSurface, type Act } from "./node.js";
import { accent, color, frame, mono, muted, tone, view } from "./look.js";

const rowStyle = { flexDirection: "row" as const };
const col = { flexDirection: "column" as const };

/** What a screen sends: a request the host completes and checks. */
export type Send = (request: { t: string; [k: string]: unknown }) => void;

export interface Ctx {
  /** The projection: `{turns, live, ui, bound, …}`. */
  s: any;
  /** This connection's number (decision 0058): a question asked by another is read-only here. */
  conn: unknown;
  send: Send;
  draft: { (): string; set(v: string): void };
}

const nodeOf = (c: Ctx, id: string) => c.s.ui?.nodes?.[id];

/** The thread: each turn, the person's line, its blocks, its prompts. */
function Turn(p: { c: Ctx; t: any }) {
  const t = p.t;
  const meta = p.c.s.ui?.turns?.[t.id];
  const out: any[] = [];
  if (meta?.echo) out.push(<Text style={{ fontWeight: "700" }}>{`› ${meta.echo}`}</Text>);
  if (t.reasoning) {
    const ms = t.reasoning.ended_ms != null && t.reasoning.started_ms != null ? t.reasoning.ended_ms - t.reasoning.started_ms : null;
    out.push(<Text style={{ color: muted }}>{t.reasoning.complete ? `∴ Thought${ms != null ? ` for ${Math.max(1, Math.round(ms / 1000))}s` : ""}` : "∴ Thinking…"}</Text>);
  }
  for (const s of t.surfaces ?? []) out.push(<Block c={p.c} s={s} />);
  for (const pr of t.prompts ?? []) if (pr.resolved) out.push(<Settled pr={pr} />);
  if (t.cancelled) out.push(<Text style={{ color: muted }}>■ cancelled</Text>);
  if (t.error) out.push(<Text style={{ color: color("er") }}>{`✗ ${t.error.message}${t.error.code ? ` (${t.error.code})` : ""}`}</Text>);
  if (meta && t.settled && (meta.ms != null || meta.tokens != null)) {
    const bits = [meta.ms != null ? `${(meta.ms / 1000).toFixed(1)}s` : "", meta.tools ? `${meta.tools} tools` : "", meta.tokens != null ? `${meta.tokens} tok` : ""].filter(Boolean);
    out.push(<Text style={{ color: frame }}>{bits.join(" · ")}</Text>);
  }
  return <View style={{ ...col, paddingBottom: 16 }}>{out}</View>;
}

/** One surface of a turn: an answer leads with `⏺`, a tool call is a stack. */
function Block(p: { c: Ctx; s: any }) {
  const s = p.s;
  const k = s.kind ?? {};
  const mine = s.requester == null || s.requester.conn === p.c.conn;
  if (k.t === "question" && !mine) {
    return <Text style={{ color: muted }}>{`? ${k.prompt}  · ${s.requester.client ?? "another client"} is choosing…`}</Text>;
  }
  const act: Act = (_action, value) => p.c.send({ t: "intent", surface: s.id, value });
  const node = <CatalogNode node={fromSurface(s)} at={s.id} act={act} />;
  const note = s.note ? <Text style={{ color: muted }}>{`  ${s.note.text}`}</Text> : null;
  if (k.t === "markdown" || k.t === "text") {
    return (
      <View style={col}>
        <View style={rowStyle}>
          <Text style={{ color: s.status === "failed" ? color("er") : undefined }}>⏺ </Text>
          <View style={{ ...col, flexShrink: 1 }}>{node}</View>
        </View>
        {note}
      </View>
    );
  }
  return (
    <View style={col}>
      {node}
      {note}
    </View>
  );
}

/** A prompt already answered: how, and by whom. */
function Settled(p: { pr: any }) {
  const a = p.pr.resolved.answer;
  const ok = a === "allow-once" || a === "allow-always";
  const by = p.pr.resolved.by;
  const why = by === "fallback" ? ` — no answer in ${Math.round((p.pr.deadline_ms ?? 0) / 1000)} s` : by === "cancelled" ? " — the run was stopped" : "";
  return <Text style={{ color: color(ok ? "ok" : "d") }}>{`${ok ? "✓ allowed" : "✗ denied"}${a === "allow-always" || a === "deny-always" ? " always" : ""}${why} · ${p.pr.reason}`}</Text>;
}

/** The open prompts: the first is asked, the rest wait (decision 0041). Drawn by the app, answered only through the host. */
export function pending(s: any): any[] {
  return (s?.turns ?? []).flatMap((t: any) => (t.prompts ?? []).filter((p: any) => !p.resolved));
}

function Consent(p: { c: Ctx }) {
  const open = pending(p.c.s);
  const pr = open[0];
  const answer = (a: string) => p.c.send({ t: "consent.answer", prompt: pr.id, answer: a });
  const keys: [string, string, string][] = [
    ["y", "allow once", "allow-once"],
    ["a", "always", "allow-always"],
    ["n", "deny", "deny"],
    ["d", "never", "deny-always"],
  ];
  return (
    <View style={{ ...col, borderWidth: 1, borderColor: color("at"), paddingLeft: 8, paddingRight: 8 }}>
      <Text style={{ fontWeight: "700" }}>{`◆ ${pr.reason}`}</Text>
      <View style={rowStyle}>
        {keys.map(([k, label, a]) => (
          <View style={rowStyle} onPress={() => answer(a)}>
            <Text style={{ color: accent }}>{mono ? `[${k}]` : k}</Text>
            <Text>{` ${label}   `}</Text>
          </View>
        ))}
        {pr.deadline_ms ? <Text style={{ color: muted }}>{`${Math.round(pr.deadline_ms / 1000)} s`}</Text> : null}
        {open.length > 1 ? <Text style={{ color: muted }}>{`   +${open.length - 1} queued`}</Text> : null}
      </View>
    </View>
  );
}

/** The input: the host's (a view never reads it); a prompt takes its place while it is asked. */
function InputBox(p: { c: Ctx; n: any }) {
  if (pending(p.c.s).length > 0) return <Consent c={p.c} />;
  const n = p.n ?? {};
  const disabled = n.mode === "disabled";
  const submit = () => {
    const text = p.c.draft().trim();
    if (text === "" || disabled) return;
    p.c.draft.set("");
    p.c.send({ t: "turn.submit", input: { text } });
  };
  return (
    <View style={col}>
      {n.label ? <Text style={{ color: accent }}>{n.label}</Text> : null}
      <View style={{ ...rowStyle, borderWidth: 1, borderColor: frame, borderRadius: 4, paddingLeft: 8 }}>
        <Text style={{ color: accent }}>› </Text>
        {disabled ? (
          <Text style={{ color: muted }}>{n.placeholder ?? ""}</Text>
        ) : (
          <Input
            value={p.c.draft()}
            onChange={({ value }: any) => p.c.draft.set(value)}
            onSubmit={submit}
            placeholder={p.n && p.c.s.live ? "Turn running · enter queues" : (n.placeholder ?? "Type a message, or / for commands")}
            autoFocus
            style={{ flexGrow: 1 }}
          />
        )}
      </View>
      {n.hint ? <Text style={{ color: muted }}>{`  ${n.hint}`}</Text> : null}
      {(n.keys ?? []).length > 0 ? <Text style={{ color: muted }}>{`  ${n.keys.map((k: any) => `${k.key} ${k.label ?? k.command}`).join(" · ")}`}</Text> : null}
    </View>
  );
}

function Banner(p: { n: any }) {
  const n = p.n;
  const facts = [n.workspace, n.branch ? `⎇ ${n.branch}` : "", n.trusted ? "✓ trusted workspace" : "! untrusted workspace"].filter(Boolean);
  return (
    <View style={{ ...col, borderWidth: 1, borderColor: frame, borderRadius: 4, paddingLeft: 8 }}>
      <Text style={{ fontWeight: "700" }}>{`◉ ${String(n.name ?? "orrery").toLowerCase()} ${n.version ?? ""}`}</Text>
      {facts.map((f) => <Text style={{ color: muted }}>{f}</Text>)}
      <Text style={{ color: muted }}>{`${n.model ? `▲ ${n.model}` : "▲ none · /model to pick one"}${n.provider ? ` · ${n.provider}` : ""}`}</Text>
      {n.error ? <Text style={{ color: color("er") }}>{`✗ ${n.error}`}</Text> : null}
    </View>
  );
}

function StatusLine(p: { n: any }) {
  const n = p.n;
  const g = n.state === "idle" ? "·" : n.state === "error" ? "✗" : n.state === "waiting" ? "◆" : "●";
  return (
    <View style={col}>
      <Line runs={[[`${g}  `, n.state === "error" ? "er" : "lv"], [n.title ?? "", undefined], [n.detail ? ` · ${n.detail}` : "", "d"]]} />
      {n.state === "working" || n.state === "running" ? <Text style={{ color: muted }}>   esc to cancel</Text> : null}
    </View>
  );
}

function Line(p: { runs: [string, any?, boolean?][] }) {
  return (
    <View style={rowStyle}>
      {p.runs.map(([s, c, b]) => (
        <Text style={{ color: color(c), fontWeight: b ? "700" : "400" }}>{s}</Text>
      ))}
    </View>
  );
}

function Footer(p: { c: Ctx; n: any }) {
  const n = p.n;
  const left: string[] = [];
  if (n.mode) left.push(n.mode);
  if (n.agents) left.push(`${n.agents} agent${n.agents === 1 ? "" : "s"}`);
  if (n.tasks) left.push(`${n.tasks} background task${n.tasks === 1 ? "" : "s"}`);
  const views: string[] = n.views ?? [];
  const states = n.view_states ?? {};
  const mark = (v: string) => (states[v] === "done" ? " ✓" : states[v] === "failed" ? " ✗" : states[v] === "stopped" ? " ■" : "");
  const right = [n.tokens != null ? `${n.tokens} tok` : "— tok", n.model ?? "no model"];
  return (
    <View style={col}>
      {(n.children ?? []).map((id: string) => <DocNode c={p.c} id={id} />)}
      {views.length > 0 ? <Text>{views.map((v) => (v === n.view ? `›${v}${mark(v)}` : `${v}${mark(v)}`)).join("  ")}</Text> : null}
      <View style={rowStyle}>
        <Text style={{ color: muted, flexGrow: 1 }}>{left.join(" · ")}</Text>
        {(n.ext_status ?? []).map((e: any) => <Text style={{ color: muted }}>{`${e.ext} · ${e.text}  `}</Text>)}
        <Text style={{ color: n.model_error ? color("er") : muted }}>{right.join("   ")}</Text>
      </View>
    </View>
  );
}

/** An element the host names (`el`): the ones with a shape here, the rest as their words. */
function Element(p: { c: Ctx; id: string; n: any }) {
  const el = p.n.el;
  const props = p.n.props ?? {};
  if (el === "toast") {
    return (
      <View style={col}>
        {(props.toasts ?? []).map((t: any) => {
          const [g, c] = tone(t.level === "warn" ? "warning" : t.level === "error" ? "error" : "info");
          return <Line runs={[[`${g} `, c], [t.text, undefined], [t.source ? `  ${t.source}` : "", "d"]]} />;
        })}
      </View>
    );
  }
  // shortcut: an element without its own drawing shows its props' words; give each Tier 2 element its own when the boards are drawn here.
  const words: string[] = [];
  const walk = (v: any, k: string) => {
    if (typeof v === "string") {
      if (v !== "" && !/^(id|key|action|node|el|type|icon)$/.test(k)) words.push(v);
    } else if (typeof v === "number" && /count|tasks|agents|turns/.test(k)) words.push(`${k} ${v}`);
    else if (Array.isArray(v)) v.forEach((x) => walk(x, k));
    else if (v && typeof v === "object") for (const [kk, vv] of Object.entries(v)) walk(vv, kk);
  };
  walk(props, "");
  return (
    <View style={col}>
      <Text style={{ color: frame }}>{`── ${el} ──`}</Text>
      {words.map((w) => <Text>{w}</Text>)}
    </View>
  );
}

/** A node of the UI document, by id. */
export function DocNode(p: { c: Ctx; id: string }) {
  const placed = p.c.s.ui?.placed?.[p.id];
  if (!placed) return <Node c={p.c} id={p.id} />;
  // A placed surface (decisions 0087-0089): who placed it, how it is doing, then its content.
  const state = placed.state && placed.state !== "live" ? ` · ${placed.state}` : "";
  return (
    <View style={col}>
      <Text style={{ color: muted }}>{`${placed.title ?? placed.owner ?? p.id}${state}`}</Text>
      {placed.state === "loading" ? null : <Node c={p.c} id={p.id} />}
    </View>
  );
}

function Node(p: { c: Ctx; id: string }) {
  const c = p.c;
  const n = nodeOf(c, p.id);
  if (!n) return null;
  const children = (ids: string[] | undefined) => (ids ?? []).map((id) => <DocNode c={c} id={id} />);
  const act: Act = (action, value) => c.send({ t: "ui.intent", node: p.id, action, value });
  switch (n.type) {
    case "layout": {
      const side = (ids: string[] | undefined) =>
        (ids ?? []).length > 0 ? <View style={{ ...col, width: 30 * 8, borderWidth: 1, borderColor: frame, paddingLeft: 8 }}>{children(ids)}</View> : null;
      return (
        <View style={{ ...rowStyle, flexGrow: 1 }}>
          {side(n.left)}
          <View style={{ ...col, flexGrow: 1, flexShrink: 1 }}>{children(n.children)}</View>
          {side(n.right)}
        </View>
      );
    }
    case "banner":
      return <Banner n={n} />;
    case "thread":
      return <Thread c={c} n={n} />;
    case "dock":
      return (
        <View style={col}>
          {children(n.band)}
          {children(n.children)}
        </View>
      );
    case "overlay":
      return (n.children ?? []).length === 0 ? null : <View style={{ ...col, borderWidth: 1, borderColor: accent, paddingLeft: 8 }}>{children(n.children)}</View>;
    case "input":
      return <InputBox c={c} n={n} />;
    case "footer":
      return <Footer c={c} n={n} />;
    case "status":
      return <StatusLine n={n} />;
    case "element":
      return <Element c={c} id={p.id} n={n} />;
    case "surface": {
      // An unknown kind with no fallback of its own takes its placement's (decision 0086).
      const k = n.surface?.kind;
      const fb = c.s.ui?.placed?.[p.id]?.fallback;
      const surface = k?.t === "custom" && !k.fallback && fb ? { ...n.surface, kind: { ...k, fallback: fb } } : n.surface;
      return <CatalogNode node={fromSurface(surface)} at={p.id} act={act} />;
    }
    case "component": {
      const b = c.s.bound?.[p.id] ?? {};
      if (b.node) return <CatalogNode node={b.node} at={p.id} act={act} />;
      if (b.refused) return <Text style={{ color: color("er") }}>{`✗ ${n.component}: ${b.refused}`}</Text>;
      return b.hidden ? null : <Text style={{ color: muted }}>{`${n.component} · loading`}</Text>;
    }
    case "collapsible": {
      // Its children are node ids here, not nodes.
      const open = view(`open:${p.id}`, n.open === true);
      return (
        <View style={col}>
          <View style={rowStyle} onPress={() => open.set(!open())}>
            <Text style={{ color: muted }}>{open() ? "▾ " : "▸ "}</Text>
            <Text>{n.title}</Text>
          </View>
          {open() ? <View style={{ ...col, paddingLeft: 16 }}>{children(n.children)}</View> : null}
        </View>
      );
    }
    default:
      // `list`, `button`, `command` share the catalog's shape; anything newer shows its text.
      return <CatalogNode node={n} at={p.id} act={act} />;
  }
}

function Thread(p: { c: Ctx; n: any }) {
  const s = p.c.s;
  return (
    <View style={{ ...col, flexGrow: 1 }}>
      {(s.turns ?? []).map((t: any) => <Turn c={p.c} t={t} />)}
      {(p.n.children ?? []).map((id: string) => <DocNode c={p.c} id={id} />)}
      {s.changes ? <Changes ch={s.changes} /> : null}
    </View>
  );
}

function Changes(p: { ch: any }) {
  const files: any[] = p.ch.files ?? [];
  if (files.length === 0) return <Text style={{ color: muted }}>no changes yet</Text>;
  return <CatalogNode node={{ type: "files", files }} />;
}

/** The whole screen: the document when the harness sent one, else the thread and an input. */
export function Screen(p: { c: Ctx }) {
  const s = p.c.s;
  if (s.ui?.root) return <DocNode c={p.c} id={s.ui.root} />;
  return (
    <View style={{ ...col, flexGrow: 1 }}>
      <Thread c={p.c} n={{}} />
      <InputBox c={p.c} n={null} />
    </View>
  );
}

