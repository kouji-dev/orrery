// The desktop drawing of an Orrery tab (plan 58): the board's Agent mode transcript (`design/ade/ade.dc.html`,
// `<ds-session>` in design/ds/orrery) in points and proportional type. Same projection, same requests, same order
// as the cell drawing (screen.tsx, node.tsx): only the look differs. A kind with no desktop drawing here is drawn
// by the cell catalog in the mono font, so nothing is ever missing.
import { cleanup, computed, effect, keymap, signal, untracked, type Signal } from "nsh";
import { AgentIcon, Badge, Button, Check, ds, Empty, focusRing, Icon, Input, Kbd, Loading, Notice, OnOff, palette, Row, Scroll, StatusMark, Tab, TableView, Tabs, Text, View, type Mark, type Tint, fs, radius } from "../sdk/ui.js";
import { call, explain, on, params, post } from "../orrery.js";
import { LOCAL, tabs, views } from "../state.js";
import { CatalogNode as CellNode, fromSurface, type Act } from "./node.js";
import { pending, type Send } from "./screen.js";
import { text as plain, tone as toneOf, view } from "./look.js";
import { StateMark } from "./state-mark.js";

const col = { flexDirection: "column" as const };
const rowS = { flexDirection: "row" as const, alignItems: "center" as const };
/** The transcript's column (`.col`): 768 points at most, centred. */
const COLUMN = { width: "100%", maxWidth: 768, alignSelf: "center" as const, minWidth: 0 };
const MONO = { fontFamily: ds.mono, fontSize: fs.meta };
const ink = palette;

// ── Small pieces the kit has no form of ────────────────────────────────────────────────────────────────────

/** A tool's status as the window's one state mark: running a ring, failed a square, the rest a dot. */
const Dot = (p: { st?: string | null }) => <StateMark state={p.st === "running" ? "working" : p.st} />;

/** A card (`.card`): a header line (`icon`, `title`, `right`) over its body; `ring` tints the border. */
function Card(p: { icon?: string; iconColor?: string; title?: any; right?: any; ring?: string; children?: any }) {
  return (
    <View style={{ ...col, borderWidth: 1, borderColor: p.ring ?? ds.hair2, borderRadius: radius.md, backgroundColor: ds.panel, overflow: "hidden", marginVertical: 2 }}>
      {p.title != null ? (
        <View style={{ ...rowS, gap: 8, paddingVertical: 8, paddingHorizontal: 12 }}>
          {p.icon ? <Icon name={p.icon} size={14} color={p.iconColor ?? ink.d} /> : null}
          <View style={{ ...rowS, gap: 8, flexGrow: 1, flexShrink: 1, minWidth: 0 }}>{typeof p.title === "string" ? <Text style={{ fontSize: fs.meta, color: ink.ink, flexShrink: 1 }}>{p.title}</Text> : p.title}</View>
          {p.right != null ? (typeof p.right === "string" ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{p.right}</Text> : p.right) : null}
        </View>
      ) : null}
      <View style={{ ...col, gap: 8, paddingHorizontal: 12, paddingBottom: 10, paddingTop: p.title != null ? 0 : 10 }}>{p.children}</View>
    </View>
  );
}

/** A small button with its key (`.o-btn--sm` holding an `.o-kbd`): the consent card's and the question's. */
function KeyButton(p: { text: string; k?: string; kind?: "primary" | "outline" | "ghost"; onPress?: () => void }) {
  const kind = p.kind ?? "primary";
  const fg = kind === "primary" ? ink.onPri : ink.d2;
  return (
    <View
      onPress={p.onPress}
      focusVisibleStyle={focusRing()}
      hoverStyle={{ backgroundColor: kind === "primary" ? ds.priHover : ink.chip }}
      style={{ ...rowS, height: 22, gap: 4, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: kind === "outline" ? ds.hair : "transparent", backgroundColor: kind === "primary" ? ink.pri : "transparent", cursor: "pointer", flexShrink: 0 }}
    >
      <Text style={{ fontSize: fs.badge, fontWeight: kind === "primary" ? "600" : "400", color: fg }}>{p.text}</Text>
      {p.k ? <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: kind === "primary" ? `${ink.onPri}99` : ink.d }}>{p.k}</Text> : null}
    </View>
  );
}

/** A composer chip (`.chip`): 24 high, a hairline, the panel's ground. */
function BarChip(p: { children?: any; tip?: string; onPress?: () => void }) {
  return (
    <View
      onPress={p.onPress}
      focusVisibleStyle={focusRing()}
      tooltip={p.tip}
      hoverStyle={p.onPress ? { borderColor: ink.dd } : undefined}
      style={{ ...rowS, height: 24, gap: 6, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar, cursor: p.onPress ? "pointer" : "default", flexShrink: 1, minWidth: 0 }}
    >
      {p.children}
    </View>
  );
}

/** A mono box of output (`.out` / `.cmdbox`): lines, an error or a pass in its colour. */
function OutBox(p: { lines: string[]; indent?: boolean }) {
  return (
    <View style={{ ...col, marginLeft: p.indent ? 13 : 0, marginVertical: 2, paddingVertical: 6, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: ink.bar }}>
      {p.lines.map((l) => (
        <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, lineHeight: 18, color: /^✗|error|failed/i.test(l) ? ink.er : /^✓|passed/.test(l) ? ink.ok : ink.d2 }}>{l === "" ? " " : l}</Text>
      ))}
    </View>
  );
}

// ── Text ──────────────────────────────────────────────────────────────────────────────────────────────────

/** One line of prose with its `code` and **bold** drawn: nested runs of one paragraph. */
function Inline(p: { line: string; style?: any }) {
  const runs: any[] = [];
  const re = /`([^`]+)`|\*\*(.+?)\*\*|\[([^\]]+)\]\(([^)]+)\)/g;
  let at = 0;
  let m: RegExpExecArray | null;
  while ((m = re.exec(p.line))) {
    if (m.index > at) runs.push(<Text>{p.line.slice(at, m.index)}</Text>);
    if (m[1] != null) runs.push(<Text style={{ fontFamily: ds.mono, fontSize: fs.meta, backgroundColor: ink.chip, color: ink.ink }}>{` ${m[1]} `}</Text>);
    else if (m[2] != null) runs.push(<Text style={{ fontWeight: "600" }}>{m[2]}</Text>);
    else runs.push(<Text style={{ color: ink.ac }}>{m[3]}</Text>);
    at = m.index + m[0].length;
  }
  if (at < p.line.length) runs.push(<Text>{p.line.slice(at)}</Text>);
  return <Text style={{ fontSize: fs.body, lineHeight: 22, color: ink.ink, ...(p.style ?? {}) }}>{runs}</Text>;
}

/** Markdown as the board's answer: paragraphs, headings, bullets, fenced code in a well. */
function Markdown(p: { value: string; complete?: boolean }) {
  const lines = String(p.value ?? "").replace(/\n+$/, "").split("\n");
  const out: any[] = [];
  let fence: string[] | null = null;
  let lang = "";
  const flush = () => {
    out.push(<CodeBox code={fence!.join("\n")} language={lang} />);
    fence = null;
  };
  for (const raw of lines) {
    const f = /^\s*```(.*)$/.exec(raw);
    if (f) {
      if (fence) flush();
      else {
        fence = [];
        lang = f[1] ?? "";
      }
      continue;
    }
    if (fence) {
      fence.push(raw);
      continue;
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(raw);
    const b = /^(\s*)[-*]\s+(.*)$/.exec(raw);
    const n = /^(\s*)(\d+)\.\s+(.*)$/.exec(raw);
    if (h) out.push(<Inline line={h[2]} style={{ fontSize: h[1].length === 1 ? 17 : 15, fontWeight: "600", marginTop: 4 }} />);
    else if (b || n)
      out.push(
        <View style={{ flexDirection: "row", gap: 8, paddingLeft: 4 + ((b ?? n)![1].length * 6) }}>
          <Text style={{ fontSize: fs.body, lineHeight: 22, color: ink.d, width: n ? 18 : 8 }}>{n ? `${n[2]}.` : "•"}</Text>
          <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0 }}>
            <Inline line={b ? b[2] : n![3]} />
          </View>
        </View>,
      );
    else if (raw.trim() === "") out.push(<View style={{ height: 6 }} />);
    else out.push(<Inline line={raw} />);
  }
  // A half-open fence while streaming is drawn open: the text is not trusted yet.
  if (fence) flush();
  if (p.complete === false) out.push(<Text style={{ fontSize: fs.body, color: ink.ac }}>▍</Text>);
  return <View style={{ ...col, gap: 2, minWidth: 0 }}>{out}</View>;
}

function CodeBox(p: { code: string; language?: string; start?: number; numbers?: boolean; highlight?: number[] }) {
  const rows = String(p.code ?? "").replace(/\n+$/, "").split("\n");
  const first = p.start ?? 1;
  const nw = String(first + rows.length - 1).length;
  const hl = p.highlight ?? [];
  return (
    <View style={{ ...col, marginVertical: 4, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well, overflow: "hidden" }}>
      {p.language ? <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: ink.d, paddingHorizontal: 10, paddingTop: 6 }}>{p.language}</Text> : null}
      <View style={{ ...col, paddingVertical: 6 }}>
        {rows.map((r, i) => (
          <View style={{ flexDirection: "row", paddingHorizontal: 10, backgroundColor: hl.includes(first + i) ? ink.bgAc : undefined }}>
            {p.numbers ? <Text style={{ ...MONO, fontSize: fs.badge, lineHeight: 18, color: ink.d, width: nw * 8 + 10 }}>{String(first + i)}</Text> : null}
            <Text style={{ ...MONO, fontSize: fs.badge, lineHeight: 18, color: ink.ink, flexShrink: 1 }}>{r === "" ? " " : r}</Text>
          </View>
        ))}
      </View>
    </View>
  );
}

// ── The catalog ───────────────────────────────────────────────────────────────────────────────────────────

const TINT: Record<string, Tint> = { ok: "ok", er: "er", at: "at", lv: "lv", d: "d" };
const NOTICE: Record<string, "ok" | "at" | "er" | "info"> = { success: "ok", error: "er", warning: "at", info: "info" };

function kids(n: any, at: string, act?: Act) {
  return (n.children ?? []).map((k: any, i: number) => <DeskNode node={k} at={`${at}/${i}`} act={act} />);
}

/** A tool call's arguments in one line: the value a person reads (`command`, `path`...), else the JSON. */
export function argsLine(raw: string): string {
  try {
    const v = JSON.parse(raw);
    if (v && typeof v === "object") {
      for (const k of ["command", "cmd", "path", "file", "pattern", "query", "url", "name"]) if (typeof v[k] === "string") return v[k];
      return JSON.stringify(v);
    }
  } catch {
    // Still streaming, or not JSON: what has arrived.
  }
  return raw.replace(/\s+/g, " ");
}

/** A tool call (a stack with a title and a status) as the board's row: dot, name, arguments, size, chevron. */
function ToolRow(p: { n: any; at: string; act?: Act }) {
  const n = p.n;
  const all: any[] = n.children ?? [];
  const args = all[0]?.type === "text" ? all[0] : null;
  const rest = args ? all.slice(1) : all;
  const outText = rest.length === 1 && rest[0]?.type === "text" ? String(rest[0].value ?? "").replace(/\n+$/, "") : null;
  const count = outText != null && outText !== "" ? outText.split("\n").length : 0;
  // A running call shows what it does; a finished one folds, as the board's.
  const open = view(`dtool:${p.at}`, n.collapsed === false && n.status !== "done");
  const has = rest.length > 0 && (outText == null || outText !== "");
  const failed = n.status === "failed";
  return (
    <View style={col}>
      <View
        onPress={() => has && open.set(!open())}
        focusVisibleStyle={focusRing()}
        hoverStyle={{ backgroundColor: ink.bar }}
        style={{ ...rowS, gap: 7, minWidth: 0, paddingVertical: 2, paddingHorizontal: 4, marginHorizontal: -4, borderRadius: radius.sm, cursor: has ? "pointer" : "default" }}
      >
        <Dot st={n.status} />
        <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.meta, color: ink.d2, flexShrink: 0 }}>{n.title}</Text>
        {args ? <Text style={{ numberOfLines: 1, minWidth: 0, ...MONO, color: ink.d, flexShrink: 1 }}>{argsLine(String(args.value ?? ""))}</Text> : null}
        <Text style={{ numberOfLines: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: failed ? ink.er : ink.d, flexShrink: 0 }}>
          {[count ? `${count} line${count === 1 ? "" : "s"}` : "", failed ? "failed" : n.status === "running" ? "running" : ""].filter(Boolean).join(" · ")}
        </Text>
        {has ? <Icon name={open() ? "chevron-up" : "chevron-down"} size={12} color={ink.dd} /> : null}
      </View>
      {has && open() ? (
        outText != null ? (
          <OutBox lines={outText.split("\n")} indent />
        ) : (
          <View style={{ ...col, gap: 6, marginLeft: 13, marginVertical: 2 }}>{rest.map((k, i) => <DeskNode node={k} at={`${p.at}/${i + 1}`} act={p.act} />)}</View>
        )
      ) : null}
    </View>
  );
}

function Diff(p: { n: any }) {
  const hunks: any[] = p.n.hunks ?? [];
  const add = hunks.reduce((s, h) => s + (h.lines ?? []).filter((l: any) => l.kind === "add").length, 0);
  const del = hunks.reduce((s, h) => s + (h.lines ?? []).filter((l: any) => l.kind === "remove").length, 0);
  return (
    <View style={{ ...col, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, overflow: "hidden" }}>
      <View style={{ ...rowS, gap: 8, height: 28, paddingHorizontal: 10, backgroundColor: ink.bar, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Icon name="file" size={13} color={ink.d} />
        <Text style={{ numberOfLines: 1, minWidth: 0, ...MONO, color: ink.ink, flexShrink: 1 }}>{p.n.path}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ok }}>{`+${add}`}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.er }}>{`−${del}`}</Text>
      </View>
      <View style={{ ...col, backgroundColor: ds.well, paddingVertical: 4 }}>
        {hunks.map((h) => [
          <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, lineHeight: 18, color: ink.d, paddingHorizontal: 10 }}>{`@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@`}</Text>,
          ...(h.lines ?? []).map((l: any) => {
            const [m, fg, bg] = l.kind === "add" ? ["+", ink.ok, ink.bgOk] : l.kind === "remove" ? ["-", ink.er, ink.bgEr] : [" ", ink.d2, undefined];
            return <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, lineHeight: 18, color: fg, backgroundColor: bg, paddingHorizontal: 10 }}>{`${m} ${l.text}`}</Text>;
          }),
        ])}
      </View>
    </View>
  );
}

function Command(p: { n: any }) {
  const n = p.n;
  const st = n.status === "running" || n.status === "pending" ? "running" : n.status === "failed" || (n.exit != null && n.exit !== 0) ? "failed" : "done";
  const out = String(n.output ?? "").replace(/\n+$/, "");
  return (
    <View style={col}>
      <View style={{ ...rowS, gap: 7 }}>
        <Dot st={st} />
        <Text style={{ numberOfLines: 1, minWidth: 0, ...MONO, color: ink.ink, flexShrink: 1 }}>{`$ ${n.line}`}</Text>
        {n.exit != null ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: n.exit === 0 ? ink.d : ink.er }}>{`exit ${n.exit}`}</Text> : null}
      </View>
      {out === "" ? null : <OutBox lines={out.split("\n")} indent />}
    </View>
  );
}

function Tasks(p: { n: any }) {
  const items: any[] = p.n.items ?? [];
  if (items.length === 0) return p.n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={(p.n.empty ?? "Nothing yet")} />;
  const done = items.filter((i) => i.status === "done").length;
  const mark = (s: string): [string, string] =>
    s === "done" ? ["check-circle", ink.ok] : s === "running" ? ["dot", ink.lv] : s === "failed" ? ["x-circle", ink.er] : s === "cancelled" ? ["stop", ink.d] : ["circle", ink.dd];
  return (
    <Card icon="check" iconColor={ink.ac} title="Plan" right={`${done}/${items.length}`}>
      <View style={{ ...col, gap: 4 }}>
        {items.map((it) => (
          <View style={{ ...rowS, gap: 8 }}>
            <Icon name={mark(it.status)[0]} size={14} color={mark(it.status)[1]} />
            <Text style={{ fontSize: fs.meta, color: it.status === "done" ? ink.d : ink.ink, flexShrink: 1 }}>{it.label}</Text>
          </View>
        ))}
      </View>
    </Card>
  );
}

function Muted(p: { text: string }) {
  return <Text style={{ fontSize: fs.meta, color: ink.d }}>{p.text}</Text>;
}

/** A question the run asks: its choices as the board's options; with none, a line to type the answer. */
function Question(p: { n: any; act?: Act }) {
  const n = p.n;
  const typed = signal("");
  const answer = () => typed().trim() !== "" && p.act?.("answer", typed().trim());
  return (
    <Card icon="help" iconColor={ink.ac} ring={`${ink.ac}73`} title="Orrery asks" right={n.deadline_ms ? `${Math.round(n.deadline_ms / 1000)} s` : undefined}>
      <Inline line={String(n.prompt ?? "")} />
      {(n.choices ?? []).length > 0 ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
          {(n.choices ?? []).map((c: any, i: number) => (
            <View
              onPress={() => p.act?.("answer", c.value)}
              focusVisibleStyle={focusRing()}
              hoverStyle={{ borderColor: ds.ind, backgroundColor: ink.bgAc }}
              style={{ ...rowS, height: 28, gap: 6, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, cursor: "pointer" }}
            >
              <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: ink.d }}>{String(i + 1)}</Text>
              <Text style={{ fontSize: fs.meta, color: ink.d2 }}>{c.label}</Text>
              {n.default === c.value ? <Text style={{ fontSize: fs.tag, color: ink.d }}>default</Text> : null}
            </View>
          ))}
        </View>
      ) : (
        <Input
          value={typed()}
          onChange={({ value }: any) => typed.set(value)}
          onSubmit={answer}
          placeholder="Type the answer"
          style={{ height: 30, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar, color: ink.ink, fontSize: fs.meta, placeholderColor: ink.d }}
        />
      )}
      {(n.choices ?? []).length === 0 ? (
        <View style={{ ...rowS, gap: 6 }}>
          <KeyButton text="Answer" k="↵" onPress={answer} />
        </View>
      ) : null}
    </Card>
  );
}

/** Several values at once: a field per input, the submit button sends them all (`{name: value}`). */
function Form(p: { n: any; act?: Act }) {
  const fields: any[] = p.n.fields ?? [];
  const vals = signal<Record<string, string>>(Object.fromEntries(fields.map((f) => [f.name, f.default ?? ""])));
  const missing = () => fields.filter((f) => f.required && String(vals()[f.name] ?? "").trim() === "").map((f) => f.label);
  const said = signal<string | null>(null);
  const submit = () => {
    if (missing().length) return said.set(`Fill in ${missing().join(", ")} first.`);
    said.set(null);
    p.act?.("submit", vals());
  };
  return (
    <Card icon="help" iconColor={ink.ac} ring={`${ink.ac}73`} title="Orrery asks">
      {fields.map((f) => {
        const k = f.kind?.t;
        const set = (v: string) => vals.set({ ...vals(), [f.name]: v });
        return (
          <View style={{ ...col, gap: 4 }}>
            <Text style={{ fontSize: fs.badge, color: ink.d }}>{`${f.label}${f.required ? " *" : ""}`}</Text>
            {k === "bool" ? (
              <OnOff on={vals()[f.name] === "true"} onChange={(o) => set(String(o))} />
            ) : k === "choice" ? (
              <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
                {(f.kind.choices ?? []).map((c: any) => (
                  <Check checked={vals()[f.name] === c.value} label={c.label} onChange={() => set(c.value)} />
                ))}
              </View>
            ) : (
              <Input
                value={vals()[f.name] ?? ""}
                masked={k === "secret"}
                onChange={({ value }: any) => set(value)}
                style={{ height: 30, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar, color: ink.ink, fontSize: fs.meta }}
              />
            )}
          </View>
        );
      })}
      {said() ? <Text style={{ fontSize: fs.badge, color: ink.er }}>{said()}</Text> : null}
      <View style={{ ...rowS, gap: 6 }}>
        <KeyButton text={p.n.submit ?? "Submit"} onPress={submit} />
      </View>
    </Card>
  );
}

/** One bound catalog node on the desktop; a kind it has no form of goes to the cell drawing, in the mono font. */
export function DeskNode(p: { node: any; at?: string; act?: Act }) {
  const n = p.node;
  if (n == null) return null;
  const at = n.key ?? p.at ?? "";
  switch (n.type) {
    case "row":
      return <View style={{ flexDirection: "row", flexWrap: n.wrap ? "wrap" : "nowrap", alignItems: "center", gap: (n.gap ?? 1) * 8 }}>{kids(n, at, p.act)}</View>;
    case "column":
    case "stack": {
      if (n.type === "stack" && n.title) return <ToolRow n={n} at={at} act={p.act} />;
      return <View style={{ ...col, gap: Math.max(6, (n.gap ?? 0) * 12), flexDirection: n.dir === "row" ? "row" : "column", minWidth: 0 }}>{kids(n, at, p.act)}</View>;
    }
    case "box":
      return <Card title={n.title ?? undefined}>{kids(n, at, p.act)}</Card>;
    case "tabs": {
      const tabs: any[] = n.tabs ?? [];
      const on = view(`tabs:${at}`, n.selected ?? tabs[0]?.key);
      const cur = tabs.find((t) => t.key === on()) ?? tabs[0];
      return (
        <View style={{ ...col, gap: 8 }}>
          <Tabs>{tabs.map((t) => <Tab title={t.label} on={t === cur} onPress={() => on.set(t.key)} />)}</Tabs>
          {cur ? kids(cur, `${at}/${cur.key}`, p.act) : null}
        </View>
      );
    }
    case "collapsible": {
      const open = view(`open:${at}`, n.open === true);
      return (
        <View style={col}>
          <View focusVisibleStyle={focusRing()} onPress={() => open.set(!open())} style={{ ...rowS, gap: 6, paddingVertical: 2, cursor: "pointer" }}>
            <Icon name={open() ? "chevron-down" : "chevron-right"} size={12} color={ink.d} />
            <Text style={{ fontSize: fs.meta, color: ink.ink }}>{n.title}</Text>
            {(n.children ?? []).length === 0 ? <Text style={{ fontSize: fs.badge, color: ink.d }}>empty</Text> : null}
          </View>
          {open() ? <View style={{ ...col, gap: 6, paddingLeft: 18 }}>{kids(n, at, p.act)}</View> : null}
        </View>
      );
    }
    case "divider":
      return (
        <View style={{ ...rowS, gap: 8, marginVertical: 4 }}>
          {n.label ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{n.label}</Text> : null}
          <View style={{ flexGrow: 1, height: 1, backgroundColor: ds.hair }} />
        </View>
      );
    case "text": {
      const c: Record<string, string | undefined> = { muted: ink.d, error: ink.er, success: ink.ok, warning: ink.at, emphasis: ink.ac, code: ink.ink };
      const base = { fontSize: fs.body, lineHeight: 22, color: c[n.style] ?? ink.ink, fontWeight: n.style === "emphasis" ? "600" : "400", ...(n.style === "code" ? MONO : {}) };
      const spans: any[] = n.spans ?? [];
      if (spans.length === 0) return <Text style={base}>{n.value}</Text>;
      return (
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 0 }}>
          {spans.map((s) =>
            s.style === "kbd" ? (
              <Kbd k={s.text} />
            ) : (
              <Text style={{ ...base, ...(s.style === "code" || s.style === "file" ? { ...MONO, color: ink.ac } : {}), ...(s.style === "dim" || s.style === "elapsed" ? { color: ink.d } : {}), fontWeight: s.style === "bold" ? "600" : base.fontWeight }}>{s.text}</Text>
            ),
          )}
        </View>
      );
    }
    case "heading":
      return <Text style={{ fontSize: (n.level ?? 1) === 1 ? 18 : (n.level ?? 1) === 2 ? 15 : 14, fontWeight: "600", color: ink.ink, marginTop: 4 }}>{n.text}</Text>;
    case "link":
      return <Text tooltip={n.href} style={{ fontSize: fs.body, color: ink.ac }}>{n.label}</Text>;
    case "badge": {
      const [g, c] = toneOf(n.tone);
      return (
        <View style={{ flexDirection: "row" }}>
          <Badge text={`${g} ${n.text}`} tint={TINT[c] ?? "d"} />
        </View>
      );
    }
    case "callout":
      return (
        <Notice kind={NOTICE[n.tone] ?? "info"}>
          {n.title != null ? `${n.title} · ${n.text}` : n.text}
        </Notice>
      );
    case "kv": {
      const items: any[] = n.items ?? [];
      if (items.length === 0) return n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={(n.empty ?? "Nothing yet")} />;
      return (
        <View style={{ ...col, gap: 2 }}>
          {items.map((i) => (
            <View style={{ flexDirection: "row", gap: 12 }}>
              <Text style={{ numberOfLines: 1, minWidth: 0, width: 140, fontSize: fs.meta, color: ink.d }}>{plain(i.label)}</Text>
              <Text style={{ fontSize: fs.meta, color: ink.ink, flexShrink: 1 }}>{plain(i.value)}</Text>
            </View>
          ))}
        </View>
      );
    }
    case "code":
      return <CodeBox code={n.code} language={n.language} start={n.start} numbers={n.lineNumbers} highlight={n.highlight} />;
    case "markdown":
      return <Markdown value={n.value} complete={n.complete} />;
    case "table": {
      const cols: string[] = (n.columns ?? []).map((c: any) => (typeof c === "string" ? c : c.title));
      const rows: any[][] = (n.rows ?? []).map((r: any) => (Array.isArray(r) ? r : (r.cells ?? [])));
      if (rows.length === 0 && (n.loading || n.empty)) return n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={n.empty} />;
      const tint = (c: any) => {
        const st = typeof c === "object" && c ? c.style : null;
        return st === "error" ? ink.er : st === "success" ? ink.ok : st === "warning" ? ink.at : st === "muted" ? ink.d : ink.d2;
      };
      return (
        <TableView
          columns={cols.map((t, i) => ({ key: String(i), title: t }))}
          rows={rows.map((r) => Object.fromEntries(cols.map((_, i) => [String(i), <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.meta, color: tint(r[i]) }}>{plain(r[i])}</Text>])))}
        />
      );
    }
    case "list": {
      const items: any[] = n.items ?? [];
      if (items.length === 0) return n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={(n.empty ?? "Nothing yet")} />;
      const cur = view(`list:${at}`, n.selected ?? null);
      return (
        <View style={col}>
          {items.map((it, i) => (
            <Row
              text={String(it.label)}
              note={it.detail ?? undefined}
              glyph={n.style === "bullet" ? "•" : n.style === "number" ? `${i + 1}.` : undefined}
              selected={n.style !== "bullet" && n.style !== "number" && cur() === it.value}
              dim={it.disabled}
              onPress={() => {
                if (it.disabled) return;
                cur.set(it.value);
                if (n.action) p.act?.(n.action, it.value);
              }}
            />
          ))}
        </View>
      );
    }
    case "stream": {
      const lines: any[] = n.lines ?? [];
      if (lines.length === 0) return n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={(n.empty ?? "Nothing yet")} />;
      return <OutBox lines={lines.map((l) => (l.level === "error" ? `✗ ${l.text}` : l.text))} />;
    }
    case "stat": {
      const c = n.tone ? (palette as any)[toneOf(n.tone)[1]] : ink.d;
      return (
        <View style={{ ...col, gap: 2 }}>
          <Text style={{ fontSize: fs.badge, color: ink.d }}>{n.label}</Text>
          {n.value === "" ? (
            n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={n.empty ?? "Nothing yet"} />
          ) : (
            <View style={{ ...rowS, gap: 6 }}>
              <Text style={{ fontSize: fs.lg, fontWeight: "600", color: ink.ink }}>{n.value}</Text>
              {n.change ? <Text style={{ fontSize: fs.meta, color: c }}>{n.change}</Text> : null}
            </View>
          )}
        </View>
      );
    }
    case "task":
      return <Tasks n={n} />;
    case "button": {
      const kind = n.tone === "danger" ? "danger" : n.tone === "primary" ? "primary" : "secondary";
      return (
        <View style={{ flexDirection: "row" }}>
          <Button text={n.label} kind={kind} size="sm" disabled={n.disabled} onPress={() => p.act?.(n.action, null)} />
        </View>
      );
    }
    case "textfield":
      return (
        <View style={{ ...col, gap: 4 }}>
          {n.label ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{n.label}</Text> : null}
          <View style={{ ...rowS, height: 30, paddingHorizontal: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar }}>
            <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.meta, color: n.value ? ink.ink : ink.d }}>
              {n.value ? (n.secret || n.variant === "obscured" ? "•".repeat(String(n.value).length) : n.value) : (n.placeholder ?? "")}
            </Text>
          </View>
        </View>
      );
    case "checkbox":
      return n.style === "toggle" ? <OnOff on={n.value === true} label={n.label} /> : <Check checked={n.value === true} label={n.label} />;
    case "choicepicker": {
      const picks: string[] = n.value ?? [];
      return (
        <View style={{ ...col, gap: 2 }}>
          {n.label ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{n.label}</Text> : null}
          {(n.options ?? []).map((o: any) => <Check checked={picks.includes(o.value)} label={o.label} />)}
        </View>
      );
    }
    case "question":
      return <Question n={n} act={p.act} />;
    case "form":
      return <Form n={n} act={p.act} />;
    case "progress": {
      if (n.total == null)
        return (
          <View style={{ ...rowS, gap: 8 }}>
            <Dot st="running" />
            <Text style={{ fontSize: fs.meta, color: ink.d2 }}>{n.label}</Text>
          </View>
        );
      const k = n.total === 0 ? 0 : Math.min(1, (n.done ?? 0) / n.total);
      return (
        <View style={{ ...rowS, gap: 10 }}>
          <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.meta, color: ink.d2, flexShrink: 1 }}>{n.label}</Text>
          <View style={{ width: 160, height: 6, borderRadius: radius.pill, backgroundColor: ink.chip, overflow: "hidden" }}>
            <View style={{ width: 160 * k, height: 6, backgroundColor: ink.pri }} />
          </View>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{`${n.done ?? 0}/${n.total}`}</Text>
        </View>
      );
    }
    case "image":
      // shortcut: an image is drawn as its words here as in a terminal; draw the picture once nsh's Image takes the host's bytes.
      return (
        <View style={{ ...rowS, gap: 8 }}>
          <Icon name="box" size={14} color={ink.d} />
          <Text style={{ fontSize: fs.meta, color: ink.d2 }}>{`${n.title ? `${n.title} · ` : ""}${n.alt ?? ""}`}</Text>
        </View>
      );
    case "files": {
      const files: any[] = n.files ?? [];
      if (files.length === 0) return n.loading ? <Loading text="Loading" rows={1} /> : <Muted text={(n.empty ?? "No changes yet")} />;
      return (
        <View style={col}>
          {files.map((f) => (
            <View focusVisibleStyle={focusRing()} onPress={() => n.action && p.act?.(n.action, f.path)} hoverStyle={{ backgroundColor: ink.bar }} style={{ ...rowS, gap: 8, height: 24, paddingHorizontal: 4, borderRadius: radius.xs, cursor: n.action ? "pointer" : "default" }}>
              <StatusMark mark={markOf(f.status ?? f.kind)} />
              <Text style={{ numberOfLines: 1, minWidth: 0, ...MONO, color: ink.ink, flexShrink: 1 }}>{f.path}</Text>
              {f.add != null ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ok }}>{`+${f.add}`}</Text> : null}
              {f.del != null ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.er }}>{`−${f.del}`}</Text> : null}
            </View>
          ))}
        </View>
      );
    }
    case "diff":
      return <Diff n={n} />;
    case "command":
      return <Command n={n} />;
    case "custom":
      return (
        <View style={{ ...col, gap: 4 }}>
          <Text style={{ fontSize: fs.badge, color: ink.d }}>{`◇ ${n.kind}`}</Text>
          {n.fallback ? <DeskNode node={n.fallback} at={`${at}/fallback`} act={p.act} /> : <Props props={n.props} />}
        </View>
      );
    case "tree":
    case "chart":
    case "raster":
      // Drawn in cells: their bars and indents line up only in a monospace font.
      return (
        <View style={{ fontFamily: ds.mono, fontSize: fs.meta, lineHeight: 18, color: ink.d2 }}>
          <CellNode node={n} at={at} act={p.act} />
        </View>
      );
    default:
      return <Props props={n} />;
  }
}

/** A git change's letter: modified, added, deleted, renamed, untracked. */
export function markOf(k: string | undefined): Mark {
  return k === "added" ? "A" : k === "deleted" ? "D" : k === "renamed" ? "R" : k === "untracked" ? "?" : "M";
}

/** What any kind without a drawing shows: its props as sorted `key value` lines. */
function Props(p: { props: any }) {
  const entries = Object.entries(p.props ?? {}).sort(([a], [b]) => (a < b ? -1 : 1));
  return (
    <View style={{ ...col, gap: 2 }}>
      {entries.map(([k, v]) => (
        <View style={{ flexDirection: "row", gap: 10 }}>
          <Text style={{ fontSize: fs.meta, color: ink.d }}>{k}</Text>
          <Text style={{ fontSize: fs.meta, color: ink.ink, flexShrink: 1 }}>{typeof v === "string" ? v : JSON.stringify(v)}</Text>
        </View>
      ))}
    </View>
  );
}

// ── The session ───────────────────────────────────────────────────────────────────────────────────────────

interface Desk {
  s: () => any;
  conn: () => unknown;
  send: Send;
  draft: Signal<string>;
  /** The tab's id: the Review view keys its queue by it. */
  id: string;
  /** The shell's view opener, when the shell gives one. */
  open?: (viewKey: string) => void;
  /** The agent's folder and machine, for the composer's file picker. */
  folder: () => string;
  machine: () => string;
}
const nodes = (d: Desk) => d.s()?.ui?.nodes ?? {};

/** Who said a block (`.who`): the person's `you` pill, or Orrery's mark. */
function Who(p: { you?: boolean }) {
  return (
    <View style={{ ...rowS, gap: 7, height: 18 }}>
      {p.you ? (
        <View style={{ height: 16, paddingHorizontal: 5, borderRadius: radius.xs, backgroundColor: ink.bgAc, justifyContent: "center" }}>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: ink.ac }}>you</Text>
        </View>
      ) : (
        [<AgentIcon glyph="agent" color={ink.ac} size={14} />, <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>orrery</Text>]
      )}
    </View>
  );
}

/** A message (`.msg .box`): the person's on --panel-2, the answer on --panel. */
function Bubble(p: { you?: boolean; failed?: boolean; children?: any }) {
  return (
    <View style={{ paddingVertical: 9, paddingHorizontal: 12, borderWidth: 1, borderColor: p.failed ? `${ink.er}80` : ds.hair2, borderRadius: radius.md, backgroundColor: p.you ? ink.bar : ds.panel, minWidth: 0 }}>
      {p.children}
    </View>
  );
}

/** One surface of a turn: an answer is a bubble, a tool call a row, the rest the catalog's. */
function Block(p: { d: Desk; s: any; first: boolean }) {
  const s = p.s;
  const k = s.kind ?? {};
  const mine = s.requester == null || s.requester.conn === p.d.conn();
  if (k.t === "question" && !mine) {
    return <Muted text={`? ${k.prompt}  · ${s.requester.client ?? "another client"} is choosing…`} />;
  }
  const act: Act = (_action, value) => p.d.send({ t: "intent", surface: s.id, value });
  const node = <DeskNode node={fromSurface(s)} at={s.id} act={act} />;
  const note = s.note ? <Text style={{ fontSize: fs.badge, color: ink.d, marginLeft: 13 }}>{s.note.text}</Text> : null;
  if (k.t === "markdown" || k.t === "text") {
    return (
      <View style={{ ...col, gap: 4, marginTop: 4 }}>
        {p.first ? <Who /> : null}
        <Bubble failed={s.status === "failed"}>{node}</Bubble>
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

function Settled(p: { pr: any }) {
  const a = p.pr.resolved.answer;
  const ok = a === "allow-once" || a === "allow-always";
  const by = p.pr.resolved.by;
  const why = by === "fallback" ? ` — no answer in ${Math.round((p.pr.deadline_ms ?? 0) / 1000)} s` : by === "cancelled" ? " — the run was stopped" : "";
  return (
    <View style={{ ...rowS, gap: 7 }}>
      <Icon name={ok ? "check" : "x"} size={12} color={ok ? ink.ok : ink.d} />
      <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ok ? ink.ok : ink.d, flexShrink: 1 }}>{`${ok ? "allowed" : "denied"}${a === "allow-always" || a === "deny-always" ? " always" : ""}${why} · ${p.pr.reason}`}</Text>
    </View>
  );
}

/** A turn: the person's message, the thought, the blocks, the prompts answered, how it ended, what it cost. */
function Turn(p: { d: Desk; t: any }) {
  const t = p.t;
  const meta = p.d.s()?.ui?.turns?.[t.id];
  const out: any[] = [];
  if (meta?.echo)
    out.push(
      <View style={{ ...col, gap: 4, marginTop: 4 }}>
        <Who you />
        <Bubble you>
          <Inline line={meta.echo} />
        </Bubble>
      </View>,
    );
  if (t.reasoning) {
    const r = t.reasoning;
    const ms = r.ended_ms != null && r.started_ms != null ? r.ended_ms - r.started_ms : null;
    const open = view(`dthought:${t.id}`, false);
    out.push(
      <View style={col}>
        <View focusVisibleStyle={focusRing()} onPress={() => open.set(!open())} hoverStyle={{ opacity: 1 }} style={{ ...rowS, gap: 6, paddingVertical: 2, cursor: "pointer", alignSelf: "flex-start" }}>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ac }}>✻</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{r.complete ? `Thought${ms != null ? ` for ${Math.max(1, Math.round(ms / 1000))}s` : ""}` : "Thinking…"}</Text>
          <Icon name={open() ? "chevron-down" : "chevron-right"} size={11} color={ink.d} />
        </View>
        {open() && r.text ? (
          <View style={{ marginLeft: 6, marginVertical: 2, paddingLeft: 12, borderLeftWidth: 1, borderColor: ds.hair2 }}>
            <Text style={{ fontSize: fs.meta, lineHeight: 20, color: ink.d, fontStyle: "italic" }}>{r.text}</Text>
          </View>
        ) : null}
      </View>,
    );
  }
  let first = true;
  for (const s of t.surfaces ?? []) {
    const k = s.kind?.t;
    out.push(<Block d={p.d} s={s} first={first && (k === "markdown" || k === "text")} />);
    if (k === "markdown" || k === "text") first = false;
  }
  for (const pr of t.prompts ?? []) if (pr.resolved) out.push(<Settled pr={pr} />);
  if (t.cancelled) out.push(<Muted text="■ cancelled" />);
  if (t.error) out.push(<Notice kind="er">{`${t.error.message}${t.error.code ? ` (${t.error.code})` : ""}`}</Notice>);
  if (meta && t.settled && (meta.ms != null || meta.tokens != null)) {
    const bits = [meta.ms != null ? `${(meta.ms / 1000).toFixed(1)}s` : "", meta.tools ? `${meta.tools} tools` : "", meta.tokens != null ? `${meta.tokens} tok` : ""].filter(Boolean);
    out.push(<Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{bits.join(" · ")}</Text>);
  }
  return <View style={{ ...col, gap: 6, paddingBottom: 10 }}>{out}</View>;
}

/** The edited-files card (`.card` edits): the count and totals, a chip per file, four then `show all`. */
function Changes(p: { d: Desk; ch: any }) {
  const files: any[] = p.ch.files ?? [];
  if (files.length === 0) return <Muted text="⟡ no changes yet" />;
  const all = view("dchanges:all", false);
  const add = files.reduce((n, f) => n + (f.add ?? 0), 0);
  const del = files.reduce((n, f) => n + (f.del ?? 0), 0);
  const shown = all() ? files : files.slice(0, 4);
  const open = p.d.open;
  return (
    <Card
      icon="commit"
      title={[
        <Text style={{ fontSize: fs.meta, color: ink.ink }}>{`edited ${files.length} ${files.length === 1 ? "file" : "files"}`}</Text>,
        <Text style={{ fontFamily: ds.mono, fontSize: fs.meta, color: ink.ok }}>{`+${add}`}</Text>,
        <Text style={{ fontFamily: ds.mono, fontSize: fs.meta, color: ink.er }}>{`−${del}`}</Text>,
      ]}
      right={
        open ? (
          <View focusVisibleStyle={focusRing()} onPress={() => open(changesView())} hoverStyle={{ backgroundColor: ink.chip }} style={{ paddingVertical: 2, paddingHorizontal: 4, borderRadius: radius.xs, cursor: "pointer", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>open changes →</Text>
          </View>
        ) : undefined
      }
    >
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
        {shown.map((f) => (
          <View tooltip={f.path} style={{ ...rowS, height: 24, gap: 6, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar }}>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ink }}>{String(f.path).split("/").pop()}</Text>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ok }}>{`+${f.add ?? 0}`}</Text>
            {f.del ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.er }}>{`−${f.del}`}</Text> : null}
          </View>
        ))}
        {files.length > 4 && !all() ? (
          <View focusVisibleStyle={focusRing()} onPress={() => all.set(true)} hoverStyle={{ borderColor: ink.dd }} style={{ ...rowS, height: 24, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ink.bar, cursor: "pointer" }}>
            <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.ink }}>{`show all ${files.length}`}</Text>
          </View>
        ) : null}
      </View>
    </Card>
  );
}

/** The welcome (`banner`): who answers, where, the model; and, with no turn yet, the empty state. */
function Banner(p: { n: any; empty: boolean }) {
  const n = p.n;
  return (
    <View style={{ ...col, gap: 10, paddingTop: 8 }}>
      <Card>
        <View style={{ ...rowS, gap: 10 }}>
          <AgentIcon brand="orrery" label="Orrery" glyph="agent" color={ink.ac} size={28} />
          <View style={{ ...col, gap: 2, flexGrow: 1, flexShrink: 1, minWidth: 0 }}>
            <View style={{ ...rowS, gap: 8 }}>
              <Text style={{ fontSize: fs.body, fontWeight: "600", color: ink.ink }}>{String(n.name ?? "Orrery")}</Text>
              {n.version ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{n.version}</Text> : null}
            </View>
            <Text style={{ numberOfLines: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{[n.workspace, n.branch ? `⎇ ${n.branch}` : ""].filter(Boolean).join("  ·  ")}</Text>
          </View>
          <Badge text={n.trusted ? "✓ trusted workspace" : "! untrusted workspace"} tint={n.trusted ? "ok" : "at"} />
        </View>
        <Text style={{ numberOfLines: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: n.model ? ink.d2 : ink.at }}>{`${n.model ? `✦ ${n.model}` : "✦ no model · /model to pick one"}${n.provider ? ` · ${n.provider}` : ""}`}</Text>
      </Card>
      {n.error ? <Notice kind="er">{n.error}</Notice> : null}
      {p.empty ? <Empty icon="chat" text="Nothing said yet" body="Type a message below: @ a file, / a command." /> : null}
    </View>
  );
}

/** The run's status line (`.working`): what it does now, and that Esc stops it. */
function Status(p: { n: any }) {
  const n = p.n;
  const busy = n.state === "working" || n.state === "running";
  if (n.state === "idle" && !n.detail) return null;
  const st = n.state === "error" ? "failed" : n.state === "waiting" ? "needs-you" : busy ? "working" : "idle";
  return (
    <View style={{ ...rowS, gap: 8, paddingVertical: 4 }}>
      <StateMark state={st} />
      <Text style={{ numberOfLines: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: ink.d, flexShrink: 1 }}>{`${n.title ?? ""}${n.detail ? ` · ${n.detail}` : ""}`}</Text>
      {busy ? (
        <View style={{ ...rowS, gap: 4 }}>
          <Kbd k="Esc" />
          <Text style={{ fontSize: fs.badge, color: ink.d }}>to stop</Text>
        </View>
      ) : null}
    </View>
  );
}

/** The footer's words: mode, agents, background work, the view switcher, the extensions' status. */
function Footer(p: { d: Desk; n: any }) {
  const n = p.n;
  const left: string[] = [];
  if (n.mode) left.push(n.mode);
  if (n.agents) left.push(`${n.agents} agent${n.agents === 1 ? "" : "s"}`);
  if (n.tasks) left.push(`${n.tasks} background task${n.tasks === 1 ? "" : "s"}`);
  const views: string[] = n.views ?? [];
  const states = n.view_states ?? {};
  const mark = (v: string) => (states[v] === "done" ? " ✓" : states[v] === "failed" ? " ✗" : states[v] === "stopped" ? " ■" : "");
  return (
    <View style={{ ...col, gap: 2 }}>
      {(n.children ?? []).map((id: string) => <DocNode d={p.d} id={id} />)}
      {views.length > 0 ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 10 }}>
          {views.map((v) => <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: v === n.view ? ink.ac : ink.d }}>{`${v}${mark(v)}`}</Text>)}
        </View>
      ) : null}
      {left.length || (n.ext_status ?? []).length ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 12 }}>
          {left.length ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{left.join(" · ")}</Text> : null}
          {(n.ext_status ?? []).map((e: any) => <Text style={{ fontSize: fs.badge, color: ink.d }}>{`${e.ext} · ${e.text}`}</Text>)}
        </View>
      ) : null}
    </View>
  );
}

/** The welcome under the banner (`.empty`): the repo's suggestions (a press puts one in the composer), tips, what is missing. */
function Welcome(p: { d: Desk; props: any }) {
  const w = p.props;
  return (
    <View style={{ ...col, gap: 8, paddingVertical: 12 }}>
      {w.state === "scanning" ? <Loading text="Reading the repo for suggestions…" rows={3} /> : null}
      {w.state === "empty" ? <Muted text="This folder is empty. Ask for a new project, or /help." /> : null}
      {w.state !== "scanning" && w.state !== "empty"
        ? (w.suggestions ?? []).map((s: string, i: number) => (
            <View
              onPress={() => p.d.draft.set(s)}
              focusVisibleStyle={focusRing()}
              hoverStyle={{ borderColor: ink.dd }}
              style={{ ...rowS, gap: 10, paddingVertical: 9, paddingHorizontal: 12, borderRadius: radius.md, borderWidth: 1, borderColor: w.selected === i ? ds.ind : ds.hair2, backgroundColor: ds.panel, cursor: "pointer" }}
            >
              <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{String(i + 1)}</Text>
              <Text style={{ fontSize: fs.meta, color: ink.d2, flexShrink: 1, minWidth: 0 }}>{s}</Text>
            </View>
          ))
        : null}
      {(w.tips ?? []).map((t: string) => <Text style={{ fontSize: fs.badge, color: ink.d }}>{`· ${t}`}</Text>)}
      {w.warn ? <Notice kind="at">{w.warn}</Notice> : null}
      {(w.hint ?? []).length ? (
        <Text style={{ fontSize: fs.badge, color: ink.d }}>
          {(w.hint as [string, string][]).map(([t, c]) => <Text style={{ color: /ac|b/.test(c ?? "") ? ink.ink : ink.d, ...(/code|mono/.test(c ?? "") ? MONO : {}) }}>{t}</Text>)}
        </Text>
      ) : null}
    </View>
  );
}

/** An element the host names: the welcome, a toast as a notice, the rest as their words. */
function Element(p: { d: Desk; n: any }) {
  const el = p.n.el;
  const props = p.n.props ?? {};
  if (el === "firstrun") return <Welcome d={p.d} props={props} />;
  if (el === "toast")
    return <View style={{ ...col, gap: 6 }}>{(props.toasts ?? []).map((t: any) => <Notice kind={t.level === "warn" ? "at" : t.level === "error" ? "er" : "info"}>{`${t.text}${t.source ? `  · ${t.source}` : ""}`}</Notice>)}</View>;
  // shortcut: as in the cell drawing, an element without its own drawing shows its props' words; give each its own when the boards draw it.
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
    <Card title={String(el)}>
      {words.map((w) => <Text style={{ fontSize: fs.meta, color: ink.d2 }}>{w}</Text>)}
    </Card>
  );
}

/** A node of the UI document, by id: a placed surface says who placed it and how it is doing first. */
function DocNode(p: { d: Desk; id: string }) {
  const placed = p.d.s()?.ui?.placed?.[p.id];
  if (!placed) return <Node d={p.d} id={p.id} />;
  const state = placed.state && placed.state !== "live" ? ` · ${placed.state}` : "";
  return (
    <View style={{ ...col, gap: 4 }}>
      <Text style={{ fontSize: fs.badge, color: ink.d }}>{`${placed.title ?? placed.owner ?? p.id}${state}`}</Text>
      {placed.state === "loading" ? <Loading rows={1} /> : <Node d={p.d} id={p.id} />}
    </View>
  );
}

function Node(p: { d: Desk; id: string }) {
  const d = p.d;
  const n = nodes(d)[p.id];
  if (!n) return null;
  const children = (ids: string[] | undefined) => (ids ?? []).map((id) => <DocNode d={d} id={id} />);
  const act: Act = (action, value) => d.send({ t: "ui.intent", node: p.id, action, value });
  switch (n.type) {
    case "layout":
      // A layout inside the thread (the root's is split by the tab): its parts in order, its sides after.
      return <View style={{ ...col, gap: 6 }}>{children([...(n.children ?? []), ...(n.left ?? []), ...(n.right ?? [])])}</View>;
    case "banner":
      // The welcome, when the host sent one, is the empty state.
      return <Banner n={n} empty={(d.s()?.turns ?? []).length === 0 && !Object.values(nodes(d)).some((x: any) => x?.el === "firstrun")} />;
    case "thread":
      return <Thread d={d} n={n} />;
    case "dock":
      return <View style={{ ...col, gap: 6 }}>{children([...(n.band ?? []), ...(n.children ?? [])])}</View>;
    case "overlay":
      return (n.children ?? []).length === 0 ? null : (
        <View style={{ ...col, gap: 6, padding: 8, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>{children(n.children)}</View>
      );
    case "input":
      return null; // The composer: mounted once by the tab, never rebuilt.
    case "footer":
      return <Footer d={d} n={n} />;
    case "status":
      return <Status n={n} />;
    case "element":
      return <Element d={d} n={n} />;
    case "surface": {
      const k = n.surface?.kind;
      const fb = d.s()?.ui?.placed?.[p.id]?.fallback;
      const surface = k?.t === "custom" && !k.fallback && fb ? { ...n.surface, kind: { ...k, fallback: fb } } : n.surface;
      return <DeskNode node={fromSurface(surface)} at={p.id} act={act} />;
    }
    case "component": {
      const b = d.s()?.bound?.[p.id] ?? {};
      if (b.node) return <DeskNode node={b.node} at={p.id} act={act} />;
      if (b.refused) return <Notice kind="er">{`${n.component}: ${b.refused}`}</Notice>;
      return b.hidden ? null : <Loading text={`${n.component} · loading`} rows={1} />;
    }
    case "collapsible": {
      const open = view(`open:${p.id}`, n.open === true);
      return (
        <View style={col}>
          <View focusVisibleStyle={focusRing()} onPress={() => open.set(!open())} style={{ ...rowS, gap: 6, paddingVertical: 2, cursor: "pointer" }}>
            <Icon name={open() ? "chevron-down" : "chevron-right"} size={12} color={ink.d} />
            <Text style={{ fontSize: fs.meta, color: ink.ink }}>{n.title}</Text>
          </View>
          {open() ? <View style={{ ...col, gap: 6, paddingLeft: 18 }}>{children(n.children)}</View> : null}
        </View>
      );
    }
    default:
      return <DeskNode node={n} at={p.id} act={act} />;
  }
}

function Thread(p: { d: Desk; n: any }) {
  const s = p.d.s();
  return (
    <View style={{ ...col, gap: 6 }}>
      {(s.turns ?? []).map((t: any) => <Turn d={p.d} t={t} />)}
      {(p.n.children ?? []).map((id: string) => <DocNode d={p.d} id={id} />)}
      {s.changes ? <Changes d={p.d} ch={s.changes} /> : null}
    </View>
  );
}

/** The permission card (`.card.consent`): the first open prompt, its four answers with their keys. */
function Consent(p: { d: Desk }) {
  const open = pending(p.d.s());
  const pr = open[0];
  const answer = (a: string) => () => p.d.send({ t: "consent.answer", prompt: pr.id, answer: a });
  return (
    <Card icon="zap" iconColor={ink.at} ring={`${ink.at}80`} title={pr.reason} right={pr.deadline_ms ? `${Math.round(pr.deadline_ms / 1000)} s` : undefined}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6 }}>
        {/* The window's confirm order (UX C17): the safe answers first, the act last; the terminal keeps the TUI's. */}
        <KeyButton text="Deny" k="N" kind="ghost" onPress={answer("deny")} />
        <KeyButton text="Never" k="D" kind="ghost" onPress={answer("deny-always")} />
        <KeyButton text="Always" k="A" kind="outline" onPress={answer("allow-always")} />
        <KeyButton text="Allow once" k="Y" onPress={answer("allow-once")} />
        {open.length > 1 ? <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d, marginLeft: 6 }}>{`+${open.length - 1} queued`}</Text> : null}
      </View>
    </Card>
  );
}

/** The ids of the root layout's parts: the scrolled transcript, then what sits under it, split at the input. */
export function split(s: any): { top: string[]; above: string[]; below: string[]; input: any } {
  const ns = s?.ui?.nodes ?? {};
  const root = s?.ui?.root;
  if (!root) return { top: [], above: [], below: [], input: null };
  const r = ns[root];
  if (r?.type !== "layout") return { top: [root], above: [], below: [], input: null };
  const kids: string[] = r.children ?? [];
  const fixed = (id: string) => ["dock", "input", "footer", "overlay", "status"].includes(ns[id]?.type);
  const at = kids.findIndex((id) => ns[id]?.type === "input");
  const top = [...kids.filter((id) => !fixed(id)), ...(r.left ?? []), ...(r.right ?? [])];
  const rest = kids.filter(fixed);
  const cut = at < 0 ? rest.length : rest.indexOf(kids[at]);
  return { top, above: rest.slice(0, cut), below: rest.slice(cut + 1), input: at < 0 ? null : ns[kids[at]] };
}

/** The Changes view's key: the one installed (the JS or the Rust example), else the JS one, which the shell names when missing. */
export function changesView(): string {
  return views().find((v) => /^changes(-rs)?:/.test(v.key))?.key ?? "changes:panel";
}

// ── The composer's file picker (`@`) ──────────────────────────────────────────────────────────────────────────

/** The `@word` the draft ends with: where its `@` is and what follows it; nothing when the draft ends otherwise. */
export function mention(draft: string): { at: number; query: string } | null {
  const m = /(^|\s)@([^\s@]*)$/.exec(draft);
  return m ? { at: m.index + m[1].length, query: m[2] } : null;
}

/** The draft with its ending `@word` replaced by `@<path> `. */
export function insertPath(draft: string, at: number, path: string): string {
  return `${draft.slice(0, at)}@${path} `;
}

/** The draft with an `@` added to start a mention (a space before it unless the draft is empty or ends in one). */
export function addAt(draft: string): string {
  return draft === "" || /\s$/.test(draft) ? `${draft}@` : `${draft} @`;
}

/** The paths that hold `query` (case aside), those whose name holds it first, then the shorter; `max` at most. */
export function matchFiles(paths: string[], query: string, max = 8): string[] {
  const q = query.toLowerCase();
  const byName: string[] = [];
  const rest: string[] = [];
  // One pass over the listing in its kept order (shortest first), stopped at `max` matches by name: sorting the
  // matches at each key, with 4 000 files, held the tab for seconds.
  for (const f of ordered(paths)) {
    if (f.name.includes(q)) {
      if (byName.push(f.path) === max) break;
    } else if (rest.length < max && f.low.includes(q)) rest.push(f.path);
  }
  return [...byName, ...rest].slice(0, max);
}
type Listed = { path: string; low: string; name: string };
const orders = new WeakMap<string[], Listed[]>();
/** A listing's paths, shortest first then by name, with what a match reads: made once for each listing. */
function ordered(paths: string[]): Listed[] {
  let o = orders.get(paths);
  if (!o) {
    o = paths
      .map((path) => {
        const low = path.toLowerCase();
        return { path, low, name: low.slice(low.lastIndexOf("/") + 1) };
      })
      .sort((a, b) => a.path.length - b.path.length || (a.path < b.path ? -1 : 1));
    orders.set(paths, o);
  }
  return o;
}

type Files = { state: "idle" | "loading" | "ready" | "failed"; paths: string[]; capped?: boolean; why?: string };

/** The picker over the composer: the agent folder's files that match, the picked one tinted. */
function FilePicker(p: { files: () => Files; query: () => string; hits: () => string[]; pick: () => number; choose: (path: string) => void }) {
  // Everything it shows is read here, where it is drawn: read by the composer and handed over as values, each
  // typed letter drew the composer's parts again, the message field with them, and the field lost the keys.
  const f = p.files;
  const line = (text: string, color = ink.d) => <Text style={{ fontSize: fs.meta, color, paddingVertical: 4, paddingHorizontal: 8 }}>{text}</Text>;
  return (
    <View style={{ ...col, gap: 2, padding: 4, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
      <View style={{ ...rowS, gap: 8, paddingHorizontal: 8, paddingVertical: 3 }}>
        <Icon name="attach" size={12} color={ink.d} />
        <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontSize: fs.badge, color: ink.d }}>{p.query() ? `Files matching “${p.query()}”` : "Files in the agent's folder"}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: ink.d }}>↑↓ · ↵ insert · Esc close</Text>
      </View>
      {f().state === "loading" || f().state === "idle"
        ? line("Listing the files…")
        : f().state === "failed"
          ? <Notice kind="er">{`The files could not be listed: ${f().why ?? "no answer"}. Type the path after @ instead.`}</Notice>
          : f().paths.length === 0
            ? line("This folder has no files to attach.")
            : p.hits().length === 0
              ? line(`No file matches “${p.query()}”. Type less of the path, or Esc to keep the text.`)
              : p.hits().map((h, i) => (
                  <View focusable={false} onPress={() => p.choose(h)} hoverStyle={{ backgroundColor: ink.chip }} style={{ ...rowS, gap: 8, height: 26, paddingHorizontal: 8, borderRadius: radius.sm, backgroundColor: i === p.pick() ? ink.bgAc : undefined, cursor: "pointer" }}>
                    <Icon name="file" size={13} color={i === p.pick() ? ink.ac : ink.d} />
                    <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, ...MONO, color: ink.ink }}>{h}</Text>
                  </View>
                ))}
      {f().state === "ready" && f().capped ? line("Only part of the folder is listed: type more of the path.") : null}
    </View>
  );
}

// ── The review card: the Review view's queued comments for this agent ──────────────────────────────────────

/** The Review view's `queue` shared value, as the host tells the shell (`view.shared`): comments per agent id. */
const reviewQueue = signal<Record<string, any>>({});
let hearing = false;
function hearReview() {
  if (hearing) return;
  hearing = true;
  const take = (f: any) => {
    if (f?.ext === "review" && f?.key === "queue") reviewQueue.set(f.value && typeof f.value === "object" ? f.value : {});
  };
  on("view.shared", take);
  // What the Review view queued before this tab opened: the host kept it.
  call<any[]>("viewShared").then((all) => (all ?? []).forEach(take), () => undefined);
}
/** The Review view's key, and the command it hears to drop an agent's comments (`args: [agent id]`). */
const REVIEW = "review:review";
const REVIEW_DISCARD = "review.discard";

/** `line 3` as the board's `L3`; a hunk's `lines 12-19` as `L12-19`; a deleted line keeps its word. */
const lineLabel = (where: string) => String(where ?? "").replace(/^lines? /, "L");

/** The board's Review card: the comments by file, the note, Send (as one turn here) and Discard. */
function ReviewCard(p: { d: Desk; q: any }) {
  const q = p.q;
  const comments: any[] = q.comments ?? [];
  const byFile = new Map<string, any[]>();
  for (const c of comments) byFile.set(c.path, [...(byFile.get(c.path) ?? []), c]);
  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  const drop = () => post("viewCommand", { key: REVIEW, name: REVIEW_DISCARD, args: [p.d.id] });
  const sendIt = () => {
    // shortcut: without the message in the shared value, the Review view sends it; draw it here once the view shares `message`.
    if (typeof q.message !== "string" || q.message.trim() === "") return p.d.open?.(REVIEW);
    p.d.send({ t: "turn.submit", input: { text: q.message } });
    drop();
  };
  return (
    <View style={{ ...col, gap: 7, paddingVertical: 9, paddingHorizontal: 12, borderRadius: radius.md, borderWidth: 1, borderColor: `${ink.pri}73`, backgroundColor: ds.panel }}>
      <View style={{ ...rowS, gap: 8 }}>
        <Icon name="feedback" size={15} color={ink.ac} />
        <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontSize: fs.meta, color: ink.ink }}>{`Review · ${plural(comments.length, "comment")} in ${plural(byFile.size, "file")}`}</Text>
        <Text style={{ fontSize: fs.badge, color: ink.d }}>sent as one turn</Text>
      </View>
      <View style={{ ...col, gap: 4 }}>
        {[...byFile].map(([path, list]) => (
          <View style={{ ...col, gap: 4 }}>
            <View style={{ ...rowS, gap: 6 }}>
              <Icon name="file" size={11} color={ink.dd} />
              <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontFamily: ds.mono, fontSize: fs.badge, color: ink.d2 }}>{path}</Text>
            </View>
            {list.map((c) => (
              <View style={{ ...rowS, gap: 7, paddingLeft: 16 }}>
                <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d, flexShrink: 0 }}>{lineLabel(c.where)}</Text>
                <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, paddingVertical: 4, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: ink.bar }}>
                  <Text style={{ fontSize: fs.meta, color: ink.ink }}>{c.text}</Text>
                </View>
              </View>
            ))}
          </View>
        ))}
      </View>
      {q.note ? <Text style={{ fontSize: fs.meta, color: ink.d2 }}>{q.note}</Text> : null}
      <View style={{ ...rowS, gap: 8, flexWrap: "wrap" }}>
        <Button text="Discard" size="sm" onPress={drop} />
        <Button text={`Send review to ${q.name ?? "the agent"}`} icon="enter" kind="primary" size="sm" onPress={sendIt} />
      </View>
    </View>
  );
}

/** The composer (`.cmp`): the message, then the launcher, the model, the use, Stop and Send. Mounted once. */
const listings = new Map<string, Signal<Files>>();
function listingOf(key: string): Signal<Files> {
  let l = listings.get(key);
  if (!l) listings.set(key, (l = signal<Files>({ state: "idle", paths: [] })));
  return l;
}
const pickers = new Map<string, { shut: Signal<number>; pick: Signal<number> }>();

function Composer(p: { d: Desk; draft: Signal<string>; queued: Signal<string[]> }) {
  const d = p.d;
  const n = () => {
    const sp = split(d.s());
    return d.s()?.ui?.root ? (sp.input ?? null) : {};
  };
  const live = () => d.s()?.live ?? null;
  const disabled = () => n()?.mode === "disabled";
  const has = () => p.draft().trim() !== "";
  const find = (type: string) => Object.values(nodes(d)).find((x: any) => x?.type === type) as any;
  const model = () => find("footer")?.model ?? find("banner")?.model ?? null;
  const tokens = () => find("footer")?.tokens;
  // `@`: the picker over the composer while the draft ends in `@word`, unless Escape closed that one.
  // One listing per folder, kept outside the component: the composer is drawn again when the tab's state moves,
  // and a listing started anew each time asked the host for the files over and over.
  // Looked up where it is used, never while the composer is set up: read here, the tab list (the folder comes
  // from it) made the tab build the composer again at each of its changes, and the work piled up.
  const listing = () => listingOf(`${d.machine()}|${d.folder()}`);
  const files = () => listing()();
  // Which `@` Escape closed, and the row picked, kept per tab for the same reason: drawn again, a fresh `shut`
  // reopened the picker Escape had just closed.
  let kept = pickers.get(d.id);
  if (!kept) pickers.set(d.id, (kept = { shut: signal(-1), pick: signal(0) }));
  const { shut, pick } = kept;
  const at = computed(() => {
    const m = mention(p.draft());
    return m && m.at !== shut() ? m : null;
  });
  /** Whether the picker shows: the layout reads this alone, so it is drawn again only when it opens or closes. */
  const open = computed(() => !!at());
  const hits = computed(() => {
    const m = at();
    return m && files().state === "ready" ? matchFiles(files().paths, m.query) : [];
  });
  effect(() => {
    if (!at() || untracked(files).state !== "idle") return;
    const l = untracked(listing);
    l.set({ state: "loading", paths: [] });
    call<{ paths?: string[]; capped?: boolean }>("files", { folder: untracked(d.folder), machine: untracked(d.machine) }).then(
      (r) => l.set({ state: "ready", paths: r?.paths ?? [], capped: !!r?.capped }),
      (e) => l.set({ state: "failed", paths: [], why: explain(e) }),
    );
  });
  let field: any = null;
  const choose = (path: string) => {
    const m = at();
    if (!m) return;
    p.draft.set(insertPath(p.draft(), m.at, path));
    pick.set(0);
    field?.focus?.();
  };
  const close = () => {
    shut.set(at()?.at ?? -1);
    // A failed listing is asked again at the next `@`.
    if (files().state === "failed") listing().set({ state: "idle", paths: [] });
    // Escape took the keyboard from the field in the window: typing goes on where it was.
    for (const ms of [0, 50, 200, 400]) setTimeout(() => field?.focus?.(), ms);
  };
  const count = () => Math.max(1, hits().length);
  // The picker's keys, bound while it is open and taken away as it closes (the newest binding of a key runs, so
  // these are the picker's only then). Bound and removed by hand: a `cleanup` inside an effect froze the view.
  let stopKeys: (() => void) | null = null;
  effect(() => {
    const on = open();
    untracked(() => {
      if (on && !stopKeys) {
        stopKeys = keymap.bind(
          { up: () => pick.set((pick() + count() - 1) % count()), down: () => pick.set((pick() + 1) % count()), escape: close },
          { when: "always" },
        );
      } else if (!on && stopKeys) {
        stopKeys();
        stopKeys = null;
      }
    });
  });
  cleanup(() => stopKeys?.());
  const attach = () => {
    shut.set(-1);
    pick.set(0);
    p.draft.set(addAt(p.draft()));
    for (const ms of [0, 50, 200]) setTimeout(() => field?.focus?.(), ms);
  };
  const submit = () => {
    if (at() && hits().length) return choose(hits()[Math.min(pick(), hits().length - 1)]);
    const text = p.draft().trim();
    if (text === "" || disabled()) return;
    p.draft.set("");
    if (live()) p.queued.set([...p.queued(), text]);
    d.send({ t: "turn.submit", input: { text } });
  };
  return (
    <View style={{ ...col, ...COLUMN, gap: 6 }}>
      {n()?.label ? <Text style={{ fontSize: fs.badge, color: ink.ac }}>{n().label}</Text> : null}
      {open() ? <FilePicker files={files} query={() => at()?.query ?? ""} hits={hits} pick={() => Math.min(pick(), Math.max(0, hits().length - 1))} choose={choose} /> : null}
      <View style={{ ...col, borderWidth: 1, borderColor: live() ? ink.lv : ds.hair2, borderRadius: radius.pill, backgroundColor: ds.panel, opacity: disabled() ? 0.7 : 1 }}>
        <Input
          ref={(r: any) => (field = r)}
          value={p.draft()}
          onChange={({ value }: any) => p.draft.set(value)}
          onSubmit={submit}
          multiline
          submitBehavior="submit"
          readonly={disabled()}
          autoFocus
          placeholder={disabled() ? (n()?.placeholder ?? "") : live() ? "Turn running · ↵ queues · ⇧↵ newline" : (n()?.placeholder ?? "Type a message, or / for commands")}
          focusStyle={{ borderColor: "transparent" }}
          style={{ minHeight: 42, maxHeight: 220, paddingTop: 10, paddingBottom: 4, paddingHorizontal: 12, borderWidth: 0, backgroundColor: "transparent", color: ink.ink, fontFamily: ds.mono, fontSize: fs.meta, lineHeight: 19, placeholderColor: ink.d }}
        />
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6, paddingHorizontal: 8, paddingTop: 4, paddingBottom: 8 }}>
          <View
            focusable={false}
            onPress={disabled() ? undefined : attach}
            tooltip="Attach a file · @"
            accessibilityLabel="Attach a file"
            hoverStyle={{ backgroundColor: ink.chip }}
            style={{ ...rowS, width: 24, height: 22, justifyContent: "center", borderRadius: radius.sm, cursor: disabled() ? "default" : "pointer", flexShrink: 0 }}
          >
            <Icon name="attach" size={14} color={ink.d} />
          </View>
          <BarChip tip="Orrery's own agent">
            <AgentIcon glyph="agent" color={ink.ac} size={14} />
            <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.meta, color: ink.d2 }}>Orrery</Text>
          </BarChip>
          <BarChip tip="Model · pick another" onPress={() => d.send({ t: "command", name: "model" })}>
            <Icon name="spark" size={12} color={model() ? ink.d2 : ink.at} />
            <Text style={{ numberOfLines: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.meta, color: model() ? ink.d2 : ink.at, flexShrink: 1 }}>{model() ?? "no model"}</Text>
            <Icon name="chevron-down" size={11} color={ink.d} />
          </BarChip>
          {tokens() != null ? (
            <View style={{ ...rowS, height: 22, paddingHorizontal: 6, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair }}>
              <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: ink.d }}>{`${tokens()} tok`}</Text>
            </View>
          ) : null}
          <View style={{ flexGrow: 1 }} />
          <View tooltip="Stop the turn · Esc">
            <Button text="Stop" icon="stop" size="sm" disabled={!live()} onPress={() => live() && d.send({ t: "turn.cancel", turn: live() })} />
          </View>
          <View tooltip={live() ? "Queue · runs after this turn" : "Send · ↵"}>
            <Button text={live() && has() ? "Queue" : "Send"} icon="send" kind="primary" size="sm" disabled={!has() || disabled()} onPress={submit} />
          </View>
        </View>
      </View>
      {n()?.hint ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{n().hint}</Text> : null}
      {(n()?.keys ?? []).length > 0 ? <Text style={{ fontSize: fs.badge, color: ink.d }}>{n().keys.map((k: any) => `${k.key} ${k.label ?? k.command}`).join(" · ")}</Text> : null}
    </View>
  );
}

/** The tab on the desktop: the transcript scrolls and follows its end unless scrolled up; the composer stays. */
export function DeskTab(p: { id: string; open?: (viewKey: string) => void; state: () => any; conn: () => unknown; failed: () => string | null; said: () => string | null; send: Send; draft: Signal<string> }) {
  const me = () => tabs().find((t) => t.id === p.id);
  const d: Desk = { s: p.state, conn: p.conn, send: p.send, draft: p.draft, id: p.id, open: p.open, folder: () => me()?.cwd ?? params.cwd, machine: () => me()?.machine ?? LOCAL };
  hearReview();
  const review = () => {
    const q = reviewQueue()[p.id];
    return q && (q.comments ?? []).length > 0 ? q : null;
  };
  const queued = signal<string[]>([]);
  let scroller: any = null;
  let stick = true;
  // A queued message leaves the row when the turn it starts opens.
  let lastLive: string | null | undefined;
  effect(() => {
    const l = p.state()?.live ?? null;
    if (l && lastLive !== undefined && l !== lastLive && untracked(queued).length) queued.set(untracked(queued).slice(1));
    lastLive = l;
  });
  effect(() => {
    p.state();
    if (!stick) return;
    const t = setTimeout(() => scroller?.scrollToEnd?.({ animated: false }), 0);
    cleanup(() => clearTimeout(t));
  });
  const onScroll = (e: any) => {
    const v = e?.nativeEvent ?? e ?? {};
    if (typeof v.contentHeight === "number") stick = v.contentHeight - (v.y ?? 0) - (v.height ?? 0) < 48;
  };
  const parts = () => split(p.state());
  const doc = () => !!p.state()?.ui?.root;
  const failedView = () => (
    <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", paddingHorizontal: 24 }}>
      <Empty tone="error" icon="alert" text="Orrery is not attached" body={`${p.failed()} · Press Start session above (Stop session first, when it still reads as running); if it fails again, check that the node is running.`} />
    </View>
  );
  // Made once, outside the layout below: placed among parts that are drawn again with the tab's state, the
  // composer was built anew with each of them, and every copy stayed alive and did the picker's work again.
  const composer = <Composer d={d} draft={p.draft} queued={queued} />;
  const composerBox = <View style={{ ...col, display: !doc() || parts().input ? "flex" : "none" }}>{composer}</View>;
  return (
    <View style={{ ...col, flexGrow: 1, minHeight: 0, fontFamily: ds.ui, fontSize: fs.body, color: ink.ink, backgroundColor: ds.bg }}>
      {p.failed() ? (
        failedView()
      ) : !p.state() ? (
        <View style={{ flexGrow: 1, paddingHorizontal: 16, paddingTop: 16 }}>
          <View style={COLUMN}>
            <Loading text="Attaching to the session…" rows={3} />
          </View>
        </View>
      ) : (
        <Scroll ref={(r: any) => (scroller = r)} onScroll={onScroll} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
          <View style={{ paddingHorizontal: 16, paddingTop: 10, paddingBottom: 14 }}>
            <View style={{ ...col, ...COLUMN, gap: 6 }}>
              {doc() ? parts().top.map((id) => <DocNode d={d} id={id} />) : <Thread d={d} n={{}} />}
            </View>
          </View>
        </Scroll>
      )}
      {/* `.cwrap`: always mounted, so the composer in it (and the message and its focus) survives every frame of the run. */}
      <View style={{ ...col, gap: 6, paddingHorizontal: 16, paddingTop: 8, paddingBottom: 12, borderTopWidth: 1, borderColor: ds.hair, display: p.state() && !p.failed() ? "flex" : "none" }}>
          <View style={{ ...col, ...COLUMN, gap: 6 }}>{p.state() ? parts().above.map((id) => <DocNode d={d} id={id} />) : null}</View>
          {p.state() && pending(p.state()).length > 0 ? (
            <View style={COLUMN}>
              <Consent d={d} />
            </View>
          ) : null}
          {queued().length > 0 ? (
            <View style={{ ...COLUMN, flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
              {queued().map((q) => (
                <View tooltip="Runs after this turn" style={{ ...rowS, height: 24, gap: 6, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderStyle: "dashed", borderColor: ds.hair2, maxWidth: "100%" }}>
                  <Icon name="clock" size={12} color={ink.d} />
                  <Text style={{ numberOfLines: 1, minWidth: 0, fontSize: fs.badge, color: ink.d, flexShrink: 1 }}>{q}</Text>
                </View>
              ))}
            </View>
          ) : null}
          {p.said() ? (
            <View style={COLUMN}>
              <Notice kind="er">{p.said()!}</Notice>
            </View>
          ) : null}
          {review() ? (
            <View style={COLUMN}>
              <ReviewCard d={d} q={review()} />
            </View>
          ) : null}
          {composerBox}
          <View style={{ ...col, ...COLUMN, gap: 6 }}>{p.state() ? parts().below.map((id) => <DocNode d={d} id={id} />) : null}</View>
      </View>
    </View>
  );
}
