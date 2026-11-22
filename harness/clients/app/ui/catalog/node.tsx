// The catalog orrery/1 (decision 0123, 33 components) drawn once, on nsh: a
// bound node (orrery-bind's tree, lowercase kinds) to JSX, the way
// orrery-cells draws it for ratatui. Surfaces (SurfaceKind) reach here too,
// through `fromSurface`: one drawing for both.
//
// A press sends `act(action, value)`; what it reaches is the owner's
// business (an Orrery tab sends `ui.intent`). Focus, open and the selected
// tab are local (look.ts `view`), never sent.
import { Text, View } from "nsh";
import { accent, color, frame, mono, muted, status, text, tone, view } from "./look.js";

export type Act = (action: string, value: unknown) => void;
export interface P {
  node: any;
  /** The node's path from its root: the key of its local state when it has none. */
  at?: string;
  act?: Act;
}

const rowStyle = { flexDirection: "row" as const };
const col = { flexDirection: "column" as const };

/** One line of runs: `[text, colour class?, bold?]`. */
function Line(p: { runs: [string, any?, boolean?][]; onPress?: () => void }) {
  return (
    <View style={rowStyle} onPress={p.onPress}>
      {p.runs.map(([s, c, b]) => (
        <Text style={{ color: color(c), fontWeight: b ? "700" : "400" }}>{s}</Text>
      ))}
    </View>
  );
}

function Empty(p: { n: any }) {
  return <Text style={{ color: muted }}>{p.n.loading ? "◌ loading" : (p.n.empty ?? "nothing yet")}</Text>;
}

function kids(n: any, at: string, act?: Act) {
  return (n.children ?? []).map((k: any, i: number) => <CatalogNode node={k} at={`${at}/${i}`} act={act} />);
}

/** A surface (`{kind: {t, …}}`) as a catalog node: the shared fields keep their names. */
export function fromSurface(s: any): any {
  const k = s?.kind ?? s;
  switch (k?.t) {
    case "stack":
      return { type: "stack", dir: k.dir, title: k.title, collapsed: k.collapsed, status: s.status, children: (k.children ?? []).map(fromSurface) };
    case "custom":
      return { type: "custom", kind: k.kind, props: k.payload, fallback: k.fallback ? fromSurface(k.fallback) : null };
    case "table":
      return { type: "table", columns: k.columns, rows: k.rows };
    case "stream":
      return { type: "stream", id: k.id, lines: [], empty: `stream ${k.id} · ${s.status === "running" ? "open" : "closed"}` };
    case "form":
      return { type: "form", fields: k.fields, submit: k.submit };
    case undefined:
      return k;
    default:
      return { ...k, type: k.t };
  }
}

/** A table cell's text and class. */
function cell(c: any): [string, any] {
  const style = typeof c === "object" && c ? c.style : null;
  const cls = style === "error" ? "er" : style === "success" ? "ok" : style === "warning" ? "at" : style === "muted" ? "d" : undefined;
  return [text(c), cls];
}

function Table(p: { n: any }) {
  const cols: string[] = (p.n.columns ?? []).map((c: any) => (typeof c === "string" ? c : c.title));
  const rows: any[][] = (p.n.rows ?? []).map((r: any) => (Array.isArray(r) ? r : (r.cells ?? [])));
  if (rows.length === 0 && (p.n.loading || p.n.empty)) return <Empty n={p.n} />;
  const width = cols.map((c, i) => Math.min(32, Math.max(c.length, ...rows.map((r) => text(r[i]).length))));
  const pad = (s: string, w: number) => (s.length > w ? `${s.slice(0, w - 1)}…` : s.padEnd(w));
  return (
    <View style={col}>
      <Line runs={cols.map((c, i) => [`${pad(c, width[i] ?? 0)}  `, "d", true])} />
      {rows.map((r) => (
        <Line runs={cols.map((_, i) => { const [s, c] = cell(r[i]); return [`${pad(s, width[i] ?? 0)}  `, c]; })} />
      ))}
    </View>
  );
}

function Tree(p: { n: any; at: string; act?: Act }) {
  const out: any[] = [];
  const walk = (nodes: any[], depth: number, at: string) =>
    nodes.forEach((t: any, i: number) => {
      const key = `${at}/${i}`;
      const open = view(`tree:${key}`, t.expanded === true);
      const has = (t.children ?? []).length > 0;
      out.push(
        <Line
          onPress={() => (has ? open.set(!open()) : p.n.action && p.act?.(p.n.action, t.id ?? t.label))}
          runs={[["  ".repeat(depth), undefined], [has ? (open() ? "▾ " : "▸ ") : "  ", "d"], [t.label, undefined]]}
        />,
      );
      if (has && open()) walk(t.children, depth + 1, key);
    });
  walk(p.n.nodes ?? [], 0, p.at);
  if (out.length === 0) return <Empty n={p.n} />;
  return <View style={col}>{out}</View>;
}

function Markdown(p: { value: string; complete?: boolean }) {
  const lines = String(p.value ?? "").replace(/\n+$/, "").split("\n");
  let fence = false;
  const out: any[] = [];
  for (const raw of lines) {
    const f = /^\s*```(.*)$/.exec(raw);
    if (f) {
      out.push(<Text style={{ color: frame }}>{fence ? "└" : `┌ ${f[1] ?? ""}`}</Text>);
      fence = !fence;
      continue;
    }
    if (fence) {
      out.push(<Line runs={[["│ ", "dd"], [raw, undefined]]} />);
      continue;
    }
    const plain = raw.replace(/\*\*(.+?)\*\*/g, "$1").replace(/`([^`]+)`/g, "$1").replace(/\[([^\]]+)\]\(([^)]+)\)/g, "$1 ($2)");
    const h = /^(#{1,6})\s+(.*)$/.exec(plain);
    if (h) out.push(<Text style={{ fontWeight: "700", color: accent }}>{h[2]}</Text>);
    else if (/^\s*[-*]\s+/.test(plain)) out.push(<Text>{plain.replace(/^(\s*)[-*]\s+/, "$1• ")}</Text>);
    else out.push(<Text>{plain}</Text>);
  }
  // A half-open fence while streaming is drawn open: the text is not trusted yet.
  if (fence && p.complete !== false) out.push(<Text style={{ color: frame }}>└</Text>);
  return <View style={col}>{out}</View>;
}

function Chart(p: { n: any }) {
  const n = p.n;
  const unit = n.unit ?? "";
  const series: any[] = n.series ?? [];
  if (series.every((s) => (s.values ?? []).length === 0)) return <Empty n={n} />;
  const max = Math.max(1, ...series.flatMap((s) => (s.values ?? []).map((v: number) => Math.abs(v))));
  const out: any[] = [];
  if (n.title) out.push(<Text style={{ fontWeight: "700" }}>{n.title}</Text>);
  if (n.kind === "gauge") {
    const [v, top] = [series[0]?.values?.[0] ?? 0, series[0]?.values?.[1] ?? 100];
    const k = Math.round((Math.min(v, top) / Math.max(top, 1)) * 20);
    out.push(<Line runs={[[`${series[0]?.label ?? ""} `, "d"], ["█".repeat(k), "ac"], ["░".repeat(20 - k), "dd"], [` ${v}${unit}/${top}${unit}`, undefined]]} />);
    return <View style={col}>{out}</View>;
  }
  for (const s of series) {
    out.push(<Text style={{ color: muted }}>{s.label}</Text>);
    (s.values ?? []).forEach((v: number, i: number) => {
      const k = Math.max(0, Math.round((Math.abs(v) / max) * 24));
      out.push(<Line runs={[[`  ${(n.labels?.[i] ?? String(i + 1)).padEnd(10)} `, "d"], ["█".repeat(k), "ac"], [` ${v}${unit}`, undefined]]} />);
    });
  }
  return <View style={col}>{out}</View>;
}

function Raster(p: { n: any }) {
  const n = p.n;
  const rows: any[] = [];
  for (let y = 0; y < (n.h ?? 0) && !mono; y++) {
    const runs: [string, any?][] = [];
    if (n.labels?.rows?.[y]) runs.push([`${n.labels.rows[y]} `]);
    rows.push(
      <View style={rowStyle}>
        {runs.map(([s]) => <Text style={{ color: muted }}>{s}</Text>)}
        {Array.from({ length: n.w ?? 0 }, (_, x) => {
          const c = n.cells?.[y * n.w + x] ?? 0;
          return <Text style={{ color: `#${c.toString(16).padStart(6, "0")}` }}>██</Text>;
        })}
      </View>,
    );
  }
  return (
    <View style={col}>
      {n.labels?.cols ? <Text style={{ color: muted }}>{n.labels.cols.join(" ")}</Text> : null}
      {rows}
      {(n.legend ?? []).map((l: any) => (
        <Line runs={[mono ? ["■ ", undefined] : ["■ ", undefined], [l.label, "d"]]} />
      ))}
      <Text style={{ color: muted }}>{n.alt}</Text>
    </View>
  );
}

function Diff(p: { n: any }) {
  const out: any[] = [<Line runs={[["▸ ", "d"], [p.n.path, undefined, true], [`  ${(p.n.hunks ?? []).length} hunks`, "d"]]} />];
  for (const h of p.n.hunks ?? []) {
    out.push(<Text style={{ color: muted }}>{`@@ -${h.old_start},${h.old_lines} +${h.new_start},${h.new_lines} @@`}</Text>);
    for (const l of h.lines ?? []) {
      const [m, c] = l.kind === "add" ? ["+", "ok"] : l.kind === "remove" ? ["-", "er"] : [" ", "d"];
      out.push(<Line runs={[[`${m} ${l.text}`, c]]} />);
    }
  }
  return <View style={col}>{out}</View>;
}

function Command(p: { n: any }) {
  const n = p.n;
  const st = n.status === "running" || n.status === "pending" ? "running" : n.status === "failed" || (n.exit != null && n.exit !== 0) ? "failed" : n.status === "done" || n.exit === 0 ? "done" : null;
  const [g, c] = status(st);
  const out = String(n.output ?? "").replace(/\n+$/, "");
  return (
    <View style={col}>
      <Line runs={[[`${g} `, c], ["$ ", "d"], [n.line, undefined, true], [n.exit != null ? `  exit ${n.exit}` : "", "d"]]} />
      {out === "" ? null : out.split("\n").map((l) => <Line runs={[["│ ", "dd"], [l, "d"]]} />)}
    </View>
  );
}

function Field(p: { label?: string | null; value: string; hint?: string }) {
  return (
    <View style={col}>
      {p.label ? <Text style={{ color: muted }}>{p.label}</Text> : null}
      <Line runs={[["[ ", "dd"], [p.value === "" ? (p.hint ?? "") : p.value, p.value === "" ? "d" : undefined], [" ]", "dd"]]} />
    </View>
  );
}

/** What any `custom` without a renderer shows: its props as sorted `key value` lines (decision 0086). */
function Props(p: { props: any }) {
  const entries = Object.entries(p.props ?? {}).sort(([a], [b]) => (a < b ? -1 : 1));
  return (
    <View style={col}>
      {entries.map(([k, v]) => (
        <Line runs={[[`${k} `, "d"], [typeof v === "string" ? v : JSON.stringify(v), undefined]]} />
      ))}
    </View>
  );
}

/** One bound catalog node, any of the 33 kinds (plus `stack`, `custom` and the surfaces' `form`). */
export function CatalogNode(p: P) {
  const n = p.node;
  const at = n?.key ?? p.at ?? "";
  if (n == null) return null;
  switch (n.type) {
    case "row":
      return <View style={{ flexDirection: "row", flexWrap: n.wrap ? "wrap" : "nowrap", columnGap: (n.gap ?? 2) * 8 }}>{kids(n, at, p.act)}</View>;
    case "column":
    case "stack": {
      const folded = n.type === "stack" && n.collapsed;
      const open = view(`stack:${at}`, !folded);
      const head = n.title ? (
        <Line onPress={() => open.set(!open())} runs={[[open() ? "▾ " : "▸ ", "d"], [`${n.status ? `${status(n.status)[0]} ` : ""}`, n.status ? status(n.status)[1] : undefined], [n.title, undefined, true]]} />
      ) : null;
      return (
        <View style={{ ...col, rowGap: (n.gap ?? 0) * 16, flexDirection: n.dir === "row" ? "row" : "column" }}>
          {head}
          {open() ? kids(n, at, p.act) : null}
        </View>
      );
    }
    case "box":
      return (
        <View style={{ ...col, borderWidth: 1, borderColor: frame, borderRadius: 4, paddingLeft: 8, paddingRight: 8 }}>
          {n.title ? <Text style={{ fontWeight: "700" }}>{n.title}</Text> : null}
          {kids(n, at, p.act)}
        </View>
      );
    case "tabs": {
      const tabs: any[] = n.tabs ?? [];
      const on = view(`tabs:${at}`, n.selected ?? tabs[0]?.key);
      const cur = tabs.find((t) => t.key === on()) ?? tabs[0];
      return (
        <View style={col}>
          <View style={rowStyle}>
            {tabs.map((t) => (
              <Text onPress={() => on.set(t.key)} style={{ fontWeight: t === cur ? "700" : "400", color: t === cur ? accent : muted }}>
                {t === cur ? `[${t.label}] ` : ` ${t.label}  `}
              </Text>
            ))}
          </View>
          {cur ? kids(cur, `${at}/${cur.key}`, p.act) : null}
        </View>
      );
    }
    case "collapsible": {
      const open = view(`open:${at}`, n.open === true);
      return (
        <View style={col}>
          <Line onPress={() => open.set(!open())} runs={[[open() ? "▾ " : "▸ ", "d"], [n.title, undefined], [(n.children ?? []).length === 0 ? "  empty" : "", "d"]]} />
          {open() ? <View style={{ ...col, paddingLeft: 16 }}>{kids(n, at, p.act)}</View> : null}
        </View>
      );
    }
    case "divider":
      return <Text style={{ color: frame }}>{n.label ? `── ${n.label} ${"─".repeat(40)}` : "─".repeat(60)}</Text>;
    case "text": {
      const spans: any[] = n.spans ?? [];
      const c = n.style === "muted" ? "d" : n.style === "error" ? "er" : n.style === "success" ? "ok" : n.style === "warning" ? "at" : n.style === "code" || n.style === "emphasis" ? "ac" : undefined;
      if (spans.length === 0) return <Text style={{ color: color(c), fontWeight: n.style === "emphasis" ? "700" : "400" }}>{n.value}</Text>;
      return (
        <Line
          runs={spans.map((s) => [
            s.style === "kbd" ? `[${s.text}]` : mono && s.style === "code" ? `\`${s.text}\`` : s.text,
            s.style === "dim" || s.style === "elapsed" ? "d" : s.style === "code" || s.style === "file" ? "ac" : c,
            s.style === "bold",
          ])}
        />
      );
    }
    case "heading":
      return (
        <View style={col}>
          <Text style={{ fontWeight: "700", color: accent }}>{n.text}</Text>
          {(n.level ?? 1) <= 2 ? <Text style={{ color: (n.level ?? 1) === 1 ? accent : frame }}>{((n.level ?? 1) === 1 ? "━" : "─").repeat(Math.min(String(n.text).length, 60))}</Text> : null}
        </View>
      );
    case "link":
      return <Line runs={[[n.label, "ac"], [n.href !== n.label ? ` (${n.href})` : "", "d"]]} />;
    case "badge": {
      const [g, c] = tone(n.tone);
      return <Text style={{ color: color(c) }}>{`${g} ${n.text}`}</Text>;
    }
    case "callout": {
      const [g, c, word] = tone(n.tone);
      return (
        <View style={col}>
          <Line runs={[[mono ? `${word} ` : `${g} `, c], [n.title ?? n.text, undefined, n.title != null]]} />
          {n.title != null ? <Text>{`  ${n.text}`}</Text> : null}
        </View>
      );
    }
    case "kv": {
      const items: any[] = n.items ?? [];
      if (items.length === 0) return <Empty n={n} />;
      const w = Math.min(24, Math.max(...items.map((i) => String(i.label).length)));
      return <View style={col}>{items.map((i) => <Line runs={[[`${String(i.label).padEnd(w)}  `, "d"], [i.value, undefined]]} />)}</View>;
    }
    case "code": {
      const first = n.start ?? 1;
      const rows = String(n.code ?? "").replace(/\n+$/, "").split("\n");
      const nw = String(first + rows.length - 1).length;
      const hl: number[] = n.highlight ?? [];
      return (
        <View style={col}>
          <Line runs={[["┌ ", "dd"], [n.language ?? "", "d"]]} />
          {rows.map((r, i) => (
            <Line runs={[[hl.includes(first + i) ? "┃ " : "│ ", hl.includes(first + i) ? "ac" : "dd"], [n.lineNumbers ? `${String(first + i).padStart(nw)} ` : "", "d"], [r, undefined, hl.includes(first + i)]]} />
          ))}
          <Text style={{ color: frame }}>└</Text>
        </View>
      );
    }
    case "markdown":
      return <Markdown value={n.value} complete={n.complete} />;
    case "table":
      return <Table n={n} />;
    case "list": {
      const items: any[] = n.items ?? [];
      if (items.length === 0) return <Empty n={n} />;
      const cur = view(`list:${at}`, n.selected ?? null);
      return (
        <View style={col}>
          {items.map((it, i) => {
            const lead = n.style === "bullet" ? "• " : n.style === "number" ? `${String(i + 1).padStart(2)}. ` : cur() === it.value ? "❯ " : "  ";
            return (
              <Line
                onPress={() => {
                  if (it.disabled) return;
                  cur.set(it.value);
                  if (n.action) p.act?.(n.action, it.value);
                }}
                runs={[[lead, "d"], [String(it.label).padEnd(18), it.disabled ? "dd" : undefined], [it.detail ?? "", "d"]]}
              />
            );
          })}
        </View>
      );
    }
    case "tree":
      return <Tree n={n} at={at} act={p.act} />;
    case "stream": {
      const lines: any[] = n.lines ?? [];
      if (lines.length === 0) return <Empty n={n} />;
      return (
        <View style={col}>
          {lines.map((l) => {
            const [g, c] = l.level === "error" ? ["✗", "er"] : l.level === "warn" ? ["!", "at"] : l.level === "info" ? ["●", "lv"] : ["", "d"];
            return <Line runs={[[g ? `${g} ` : "", c], [l.text, l.level === "error" ? "er" : undefined]]} />;
          })}
        </View>
      );
    }
    case "chart":
      return <Chart n={n} />;
    case "stat": {
      if (n.value === "") return <View style={col}><Text style={{ color: muted }}>{n.label}</Text><Empty n={n} /></View>;
      const c = n.tone ? tone(n.tone)[1] : "d";
      return (
        <View style={col}>
          <Text style={{ color: muted }}>{n.label}</Text>
          <Line runs={[[n.value, undefined, true], [n.change ? ` ${n.change}` : "", c]]} />
        </View>
      );
    }
    case "task": {
      const items: any[] = n.items ?? [];
      if (items.length === 0) return <Empty n={n} />;
      return (
        <View style={col}>
          {items.map((it, i) => {
            const [g, c] = it.status === "pending" ? ["○", "d"] : status(it.status);
            return (
              <View style={col}>
                {i > 0 && n.style === "pipeline" ? <Text style={{ color: frame }}>│</Text> : null}
                <Line runs={[[`${g} `, c], [it.label, it.status === "done" ? "d" : undefined]]} />
              </View>
            );
          })}
        </View>
      );
    }
    case "button": {
      const lab = n.tone === "danger" ? `! ${n.label}` : n.label;
      return <Line onPress={() => !n.disabled && p.act?.(n.action, null)} runs={[["[ ", "dd"], [lab, n.disabled ? "dd" : n.tone === "danger" ? "er" : n.tone === "primary" ? "ac" : undefined, n.tone === "primary"], [" ]", "dd"]]} />;
    }
    case "textfield":
      return <Field label={n.label} value={n.secret || n.variant === "obscured" ? "•".repeat(String(n.value ?? "").length) : (n.value ?? "")} hint={n.placeholder ?? ""} />;
    case "checkbox": {
      const on = n.value === true;
      const box = n.style === "toggle" ? (mono ? (on ? "[on]" : "[off]") : on ? "◉ on" : "○ off") : mono ? (on ? "[x]" : "[ ]") : on ? "■" : "□";
      return <Line runs={[[`${box} `, on ? "ac" : "d"], [n.label, undefined]]} />;
    }
    case "choicepicker": {
      const picks: string[] = n.value ?? [];
      return (
        <View style={col}>
          {n.label ? <Text style={{ color: muted }}>{n.label}</Text> : null}
          {(n.options ?? []).map((o: any) => {
            const on = picks.includes(o.value);
            const g = n.multi ? (mono ? (on ? "[x]" : "[ ]") : on ? "■" : "□") : on ? "◉" : "○";
            return <Line runs={[[`${g} `, on ? "ac" : "d"], [o.label, undefined]]} />;
          })}
        </View>
      );
    }
    case "question":
      return (
        <View style={col}>
          <Line runs={[["? ", "ac", true], [n.prompt, undefined, true]]} />
          {(n.choices ?? []).map((c: any, i: number) => (
            <Line onPress={() => p.act?.("answer", c.value)} runs={[[`  ${i + 1}. `, "d"], [c.label, undefined], [n.default === c.value ? "  default" : "", "d"]]} />
          ))}
          {(n.choices ?? []).length === 0 ? <Text style={{ color: muted }}>  enter to type an answer</Text> : null}
        </View>
      );
    case "form":
      return (
        <View style={col}>
          {(n.fields ?? []).map((f: any) => <Field label={`${f.label}${f.required ? " *" : ""}`} value={f.default ?? ""} hint={f.kind?.t ?? ""} />)}
          <Line runs={[["[ ", "dd"], [n.submit, "ac", true], [" ]", "dd"]]} />
        </View>
      );
    case "progress": {
      if (n.total == null) return <Line runs={[["◌ ", "lv"], [n.label, undefined]]} />;
      const k = n.total === 0 ? 0 : Math.round(((n.done ?? 0) / n.total) * 20);
      return <Line runs={[[`${n.label} `, undefined], ["█".repeat(k), "ac"], ["░".repeat(20 - k), "dd"], [` ${n.done ?? 0}/${n.total}`, "d"]]} />;
    }
    case "image":
      // A terminal draws a picture as its words (decision 0141 Limits).
      return <Line runs={[["▣ ", "d"], [n.title ? `${n.title} · ` : "", undefined, true], [n.alt, "d"]]} />;
    case "raster":
      return <Raster n={n} />;
    case "files": {
      const files: any[] = n.files ?? [];
      if (files.length === 0) return <Empty n={n} />;
      return (
        <View style={col}>
          {files.map((f) => {
            const [m, c] = f.status === "added" ? ["A", "ok"] : f.status === "deleted" ? ["D", "er"] : f.status === "renamed" ? ["R", "ac"] : f.status === "untracked" ? ["?", "d"] : ["M", "at"];
            return <Line onPress={() => n.action && p.act?.(n.action, f.path)} runs={[[`${m} `, c], [f.path, undefined], [f.add != null ? `  +${f.add}` : "", "ok"], [f.del != null ? ` -${f.del}` : "", "er"]]} />;
          })}
        </View>
      );
    }
    case "diff":
      return <Diff n={n} />;
    case "command":
      return <Command n={n} />;
    case "custom":
      // No renderer here for a kind outside the catalog: its fallback, else its props (decision 0093).
      return (
        <View style={col}>
          <Text style={{ color: muted }}>{`◇ ${n.kind}`}</Text>
          {n.fallback ? <CatalogNode node={n.fallback} at={`${at}/fallback`} act={p.act} /> : <Props props={n.props} />}
        </View>
      );
    default:
      // A kind newer than this build: whatever text it carries (decision 0086).
      return <Props props={n} />;
  }
}
