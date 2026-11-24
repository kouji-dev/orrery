// A view written in Rust (decision 0157, plan 54 R2.3), in its block: the
// WebAssembly component answers `render` with a tree of nsh components by name
// (src/wasm_views.rs sends it as `wasm.tree`); this draws it with the set
// `@getorrery/app/ui` exports (`./sdk/ui.js`, decision 0158), and sends the person's input back as `handle`
// events (`orrery.wasm`): an element's `on` events, the keys it bound, its
// commands, its watches and the app's state.
//
// Elements keep their identity across trees by key (`key`, else their place
// among their siblings) and shape (kind, props and events named, text or
// children): a new value of the same element updates it in place, so an
// input keeps its focus and a scroll its position.
import { host, keymap, signal, Text, View } from "nsh";
import * as ui from "./sdk/ui.js";

type El = {
  kind: string;
  props: Record<string, unknown>;
  text: string | null;
  children: number[];
  on: Record<string, string>;
  key: string | null;
};

const nodes = signal<El[]>([]);
host.on("wasm.tree", (t: any) => nodes.set(t?.nodes ?? []));
host.call("orrery.wasm", { op: "tree" }).then((t: any) => t?.nodes && nodes.set(t.nodes), () => {});

function fire(handler: string, data: unknown) {
  host.call("orrery.wasm", { op: "event", handler, data: data ?? null }).catch(() => {});
}

// What the view asked to hear about, as `handle` events (orrery-view.wit `event`).
const bound = new Set<string>();
host.on("wasm.keys", (k: any) => {
  const chord = String(k?.chord ?? "");
  if (!chord || bound.has(chord)) return;
  bound.add(chord);
  // `orrery_view::every(n)` asks here too: a `tick` event every n seconds, for as long as the view runs.
  const every = /^every:(\d+)$/.exec(chord);
  if (every) {
    setInterval(() => fire("tick", null), Math.max(1, Number(every[1])) * 1000);
    return;
  }
  // As a JSX view's keys: not while an input or editor of the view has them.
  keymap.bind(chord, () => fire(`key:${chord}`, null), { when: "notEditing" });
});
host.on("app.state", () => fire("state", null));
host.on("tab.props", () => fire("state", null));
host.on("shared", () => fire("state", null));
host.on("view.changed", (f: any) => fire(`watch:${f?.watch}`, f?.path ?? null));
host.on("command", (c: any) => fire(`command:${c?.name}`, c?.args ?? []));

/** A component of `@getorrery/app/ui` by its name (Orrery's, else nsh's), or null for a name the ADE does not draw. */
function pick(kind: string): any {
  if (!/^[A-Z]/.test(kind)) return null;
  const c = (ui as any)[kind];
  return typeof c === "function" ? c : null;
}

/** What an event carries back: an input's `{ value }` as the value, anything else as JSON. */
function value(v: unknown): unknown {
  const x = v && typeof v === "object" && "value" in (v as any) ? (v as any).value : v;
  try {
    return JSON.parse(JSON.stringify(x ?? null));
  } catch {
    return null;
  }
}

/** An element's identity: a change of it makes the element again. */
function shape(n: El): string {
  return [n.kind, n.text == null ? "" : "t", n.children.length > 0 ? "c" : "", Object.keys(n.props).sort().join(","), Object.keys(n.on).sort().join(",")].join("|");
}

type Slot = { at: number; id: string };

function kids(n: El | undefined): Slot[] {
  const all = nodes();
  return (n?.children ?? []).map((at, i) => ({ at, id: `${all[at]?.key ?? `#${i}`}|${all[at] ? shape(all[at]) : ""}` }));
}

function Node(p: { at: () => number }) {
  const n = () => nodes()[p.at()];
  const first = n();
  if (!first) return null;
  const C = pick(first.kind);
  const txt = () => n()?.text ?? "";
  const children = () => (
    <Each of={kids(n())} key={(s: Slot) => s.id}>
      {(s: () => Slot) => <Node at={() => s().at} />}
    </Each>
  );
  if (!C)
    return (
      <View style={{ flexDirection: "column" }}>
        {first.text != null ? <Text>{txt()}</Text> : null}
        {first.children.length > 0 ? children() : null}
        <Text style={{ color: "#8b949e" }}>{`(${first.kind} is not a component this ADE draws)`}</Text>
      </View>
    );
  const props: Record<string, unknown> = {};
  for (const k of Object.keys(first.props)) Object.defineProperty(props, k, { enumerable: true, get: () => n()?.props[k] });
  for (const event of Object.keys(first.on)) {
    const name = `on${event[0].toUpperCase()}${event.slice(1)}`;
    props[name] = (v: unknown) => fire(n()?.on[event] ?? first.on[event], event === "press" ? null : value(v));
  }
  if (first.text != null && first.children.length > 0)
    return (
      <C {...props}>
        {txt()}
        {children()}
      </C>
    );
  if (first.text != null) return <C {...props}>{txt()}</C>;
  if (first.children.length > 0) return <C {...props}>{children()}</C>;
  return <C {...props} />;
}

/** The view's block: its tree, from the root. */
export function Tree() {
  const root = (): Slot[] => (nodes().length > 0 ? [{ at: 0, id: shape(nodes()[0]) }] : []);
  return (
    <View style={{ flexDirection: "column", flexGrow: 1, ...ui.windowText }}>
      <Each of={root()} key={(s: Slot) => s.id}>
        {(s: () => Slot) => <Node at={() => s().at} />}
      </Each>
    </View>
  );
}
