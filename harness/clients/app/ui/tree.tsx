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
//
// A child whose `props.slot` is set goes to its parent as that prop (`Modal`'s
// `footer`), and a style value `$name` is the kit's token of that name: what a
// TypeScript view draws, a Rust view draws too.
import { batch, computed, host, Image, keymap, List, Scroll, signal, Text, View } from "nsh";
import * as ui from "./sdk/ui.js";

type El = {
  kind: string;
  props: Record<string, unknown>;
  text: string | null;
  children: number[];
  on: Record<string, string>;
  key: string | null;
};

// One signal per node (`cell`), set only when that node changed: a new tree that differs in one row wakes that row,
// not the 16,000 nodes of a dialog of 300 files. `cur` is the tree as last taken, read without subscribing.
let cur: El[] = [];
/** `shape(cur[i])`. */
let shapes: string[] = [];
/** What `cur[i]`'s parent lists it by (key, slot, shape): a change of it wakes the parent. */
let sigs: string[] = [];
const cells: { (): El | undefined; set(v: El | undefined): void }[] = [];
/** The root's shape, or null with no tree: the root is made again when it changes. */
const rootShape = signal<string | null>(null);
function cell(at: number) {
  // `equals: false`: a parent is woken with its own unchanged node when a child's key, slot or shape moved.
  while (cells.length <= at) cells.push(signal<El | undefined>(cur[cells.length], { equals: false }));
  return cells[at];
}

/** Deep equality of JSON values. */
function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object" || Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a as object);
  if (ka.length !== Object.keys(b as object).length) return false;
  return ka.every((k) => k in (b as object) && same((a as any)[k], (b as any)[k]));
}

function take(next: El[]) {
  const prev = cur;
  const prevSigs = sigs;
  // A node equal to the last one keeps its object, and its cell is not set.
  cur = next.map((n, i) => (prev[i] && same(prev[i], n) ? prev[i] : n));
  shapes = cur.map(shape);
  sigs = cur.map((n, i) => `${n.key ?? ""}\u0000${slotOf(i) ?? ""}\u0000${shapes[i]}`);
  const parent: number[] = [];
  cur.forEach((n, i) => n.children.forEach((c) => (parent[c] = i)));
  const wake = new Set<number>();
  cur.forEach((n, i) => {
    if (n !== prev[i]) wake.add(i);
    if (sigs[i] !== prevSigs[i] && parent[i] !== undefined) wake.add(parent[i]);
  });
  batch(() => {
    for (const i of wake) if (i < cells.length) cells[i].set(cur[i]);
    for (let i = cur.length; i < Math.min(prev.length, cells.length); i++) cells[i].set(undefined);
    rootShape.set(cur.length > 0 ? shapes[0] : null);
  });
}
// A reply to the first ask that comes in after a newer tree was heard is dropped: the host sends no tree twice,
// so an old one taken over a new one would stay.
let heardTree = false;
host.on("wasm.tree", (t: any) => {
  heardTree = true;
  take(t?.nodes ?? []);
});
host.call("orrery.wasm", { op: "tree" }).then((t: any) => t?.nodes && !heardTree && take(t.nodes), () => {});

function fire(handler: string, data: unknown) {
  host.call("orrery.wasm", { op: "event", handler, data: data ?? null }).catch(() => {});
}

// Globals nsh has that ./nsh-host.d.ts does not declare.
declare function clearInterval(id: number | undefined): void;
declare const console: { warn(...args: unknown[]): void };

// What the view asked to hear about, as `handle` events (orrery-view.wit `event`).
const bound = new Set<string>();
/** Running timers by id (`after`'s id; `tick` for every `every`), each with how to stop it. */
const timers = new Map<string, (() => void)[]>();
function stop(id: string) {
  for (const s of timers.get(id) ?? []) s();
  timers.delete(id);
}
/** The numbers of what was asked and is taken in: live and caught up, each once. */
const heard = new Set<number>();
function asked(k: any) {
  if (heard.has(k?.n)) return;
  heard.add(k?.n);
  const chord = String(k?.chord ?? "");
  // `orrery_view::after(ms, id)`: the event `id` once; asked again before it fires, the newer one replaces it.
  const after = /^after:(\d+):(.+)$/.exec(chord);
  if (after) {
    const id = after[2];
    stop(id);
    const t = setTimeout(() => {
      timers.delete(id);
      fire(id, null);
    }, Number(after[1]));
    timers.set(id, [() => clearTimeout(t)]);
    return;
  }
  // `orrery_view::cancel(id)`; `tick` stops every `every`, which may then be asked for again.
  if (chord.startsWith("cancel:")) {
    const id = chord.slice("cancel:".length);
    stop(id);
    if (id === "tick") for (const c of [...bound]) if (c.startsWith("every:")) bound.delete(c);
    return;
  }
  if (!chord || bound.has(chord)) return;
  bound.add(chord);
  // `orrery_view::every(n)` asks here too: a `tick` event every n seconds, for as long as the view runs.
  const every = /^every:(\d+)$/.exec(chord);
  if (every) {
    const t = setInterval(() => fire("tick", null), Math.max(1, Number(every[1])) * 1000);
    timers.set("tick", [...(timers.get("tick") ?? []), () => clearInterval(t)]);
    return;
  }
  // As a JSX view's keys: not while an input or editor of the view has them; `bind_key_always` even then.
  const always = chord.startsWith("always:");
  const key = always ? chord.slice("always:".length) : chord;
  keymap.bind(key, () => fire(`key:${key}`, null), { when: always ? "always" : "notEditing" });
}
host.on("wasm.keys", asked);
// What the view asked before this was listening (it starts first when the window does): its keys, its timers, and
// the `after` its first read waits for. Without them a dialog stayed on its loading notice, with no keys.
host.call("orrery.wasm", { op: "asked" }).then((l: any) => {
  for (const k of Array.isArray(l) ? l : []) asked(k);
}, () => {});
host.on("app.state", () => fire("state", null));
host.on("tab.props", () => fire("state", null));
host.on("shared", () => fire("state", null));
host.on("view.changed", (f: any) => fire(`watch:${f?.watch}`, f?.path ?? null));
// A described command's call (decision 0186) carries its id: the view answers it with `orrery_view::answer`.
host.on("command", (c: any) => fire(`command:${c?.name}`, c?.call === undefined ? (c?.args ?? []) : { input: c.input ?? {}, caller: c.caller, call: c.call }));

/** A component of `@getorrery/app/ui` by its name (Orrery's, else nsh's), or null for a name the desktop app does not draw. */
function pick(kind: string): any {
  if (!/^[A-Z]/.test(kind)) return null;
  const c = HOME[kind] ?? (ui as any)[kind];
  return typeof c === "function" ? c : null;
}
// nsh makes a primitive in place only where its own tag is written. Called by name (`<C>`, as `Node` does) it is a
// component, which evaluates its children twice: every node under `d` Views was made `2^d` times.
const HOME: Record<string, (p: any) => unknown> = {
  View: (p) => <View {...p}>{p.children}</View>,
  Text: (p) => <Text {...p}>{p.children}</Text>,
  Scroll: (p) => <Scroll {...p}>{p.children}</Scroll>,
  Image: (p) => <Image {...p} />,
};

/** What an event carries back: an input's `{ value }` as the value, anything else as JSON. */
function value(v: unknown): unknown {
  const x = v && typeof v === "object" && "value" in (v as any) ? (v as any).value : v;
  try {
    return JSON.parse(JSON.stringify(x ?? null));
  } catch {
    return null;
  }
}

/**
 * A style value `$name` (orrery_view::token): the kit's token of that name, as the TypeScript views use them —
 * `palette` through `tone()` (none without colour), else `ds` (a colour none without colour; a font always). It
 * follows light and dark (`look`). An unknown name draws nothing and is logged once with the names there are.
 */
const warned = new Set<string>();
function token(v: unknown): unknown {
  if (typeof v !== "string" || !v.startsWith("$")) return v;
  const name = v.slice(1);
  ui.look();
  if (name in ui.palette) return ui.tone(name as ui.Token);
  if (name in ui.ds) {
    const x = String((ui.ds as any)[name]);
    return x.startsWith("#") && !ui.colour() ? undefined : x;
  }
  if (!warned.has(name)) {
    warned.add(name);
    console.warn(`a Rust view asked for the token \`$${name}\`, which is none: use one of ${[...Object.keys(ui.palette), ...Object.keys(ui.ds)].join(", ")}`);
  }
  return undefined;
}
/** `style`, `hoverStyle`, …: their `$` values resolved. */
function styled(k: string, v: unknown): unknown {
  if (!/style$/i.test(k) || !v || typeof v !== "object" || Array.isArray(v)) return v;
  const out: Record<string, unknown> = {};
  for (const [key, x] of Object.entries(v)) out[key] = token(x);
  return out;
}

/** The prop a child is handed to its parent as (`Node::slot`), or null for a child. */
function slotOf(at: number): string | null {
  const s = cur[at]?.props?.slot;
  return typeof s === "string" && s ? s : null;
}

/** An element's identity: a change of it makes the element again. */
function shape(n: El): string {
  const slots = [...new Set(n.children.map(slotOf).filter((s) => s))].sort().join(",");
  return [n.kind, n.text == null ? "" : "t", n.children.length > 0 ? "c" : "", Object.keys(n.props).sort().join(","), Object.keys(n.on).sort().join(","), slots].join("|");
}

type Slot = { at: number; id: string };

/** `n`'s children in `slot` (null: its plain children); an entry equal to the last one keeps its object. */
function kids(n: El | undefined, slot: string | null, last: Slot[] | undefined): Slot[] {
  const next = (n?.children ?? []).filter((at) => slotOf(at) === slot).map((at, i) => ({ at, id: `${cur[at]?.key ?? `#${i}`}|${shapes[at] ?? ""}` }));
  if (last && last.length === next.length && next.every((s, i) => s.at === last[i].at && s.id === last[i].id)) return last;
  return next.map((s) => last?.find((l) => l.at === s.at && l.id === s.id) ?? s);
}

function Node(p: { at: () => number }) {
  const n = () => cell(p.at())();
  const first = n();
  if (!first) return null;
  const C = pick(first.kind);
  const txt = () => n()?.text ?? "";
  if (first.kind === "List") return list(n);
  const each = (slot: string | null) => {
    const list = computed<Slot[]>((last) => kids(n(), slot, last));
    return (
      <Each of={list()} key={(s: Slot) => s.id}>
        {(s: () => Slot) => <Node at={() => s().at} />}
      </Each>
    );
  };
  // A child with a slot is not a child: it is the prop of that name (the shape holds the slots' names).
  const plain = first.children.some((at) => slotOf(at) === null);
  // Made once, here: nsh runs a child expression again when the tree changes, and a list made there is a new list,
  // every node under it made again (79,000 nodes for a dialog of two files).
  const children = plain ? each(null) : null;
  if (!C)
    return (
      <View style={{ flexDirection: "column" }}>
        {first.text != null ? <Text>{txt()}</Text> : null}
        {children}
        <Text style={{ color: "#8b949e" }}>{`(${first.kind} is not a component this desktop app draws)`}</Text>
      </View>
    );
  const props: Record<string, unknown> = {};
  for (const k of Object.keys(first.props)) {
    // The last value while equal: an object prop (`style`, `git`) made anew is no change for the component.
    const v = computed<unknown>((last) => {
      const x = styled(k, n()?.props[k]);
      return same(last, x) ? last : x;
    });
    Object.defineProperty(props, k, { enumerable: true, get: v });
  }
  for (const slot of new Set(first.children.map(slotOf))) if (slot) props[slot] = each(slot);
  for (const event of Object.keys(first.on)) {
    const name = `on${event[0].toUpperCase()}${event.slice(1)}`;
    // A press carries its position, modifiers and clicks where the component reports them.
    props[name] = (v: unknown) => fire(n()?.on[event] ?? first.on[event], value(v));
  }
  if (first.text != null && plain)
    return (
      <C {...props}>
        {txt()}
        {children}
      </C>
    );
  if (first.text != null) return <C {...props}>{txt()}</C>;
  if (plain) return <C {...props}>{children}</C>;
  return <C {...props} />;
}

/**
 * A `List` node: nsh's windowed list, its plain children the rows; only those near the viewport are made. nsh
 * recycles a cell across rows (its item changes, the cell stays), so each cell holds one `Node` keyed by its row's
 * shape: a row of the same shape updates in place, one of another shape is made again. Its props: `style`,
 * `contentStyle`, `estimatedItemSize` (22 when unset); children in a slot are not drawn.
 */
function list(n: () => El | undefined) {
  const prop = (k: string) =>
    computed<unknown>((last) => {
      const x = styled(k, n()?.props[k]);
      return same(last, x) ? last : x;
    });
  const style = prop("style");
  const contentStyle = prop("contentStyle");
  const size = prop("estimatedItemSize");
  const rows = computed<Slot[]>((last) => kids(n(), null, last));
  return (
    <List style={style()} contentStyle={contentStyle()} estimatedItemSize={typeof size() === "number" ? size() : 22} each={rows()} keyExtractor={(s: Slot) => s.id}>
      {(s: () => Slot | undefined) => {
        const one = computed<Slot[]>(() => {
          const x = s();
          return x ? [x] : [];
        });
        return (
          <View style={{ flexDirection: "column" }}>
            <Each of={one()} key={(x: Slot) => shapes[x.at] ?? ""}>
              {(x: () => Slot) => <Node at={() => x().at} />}
            </Each>
          </View>
        );
      }}
    </List>
  );
}

/** The view's block: its tree, from the root. */
export function Tree() {
  const root = (): Slot[] => {
    const id = rootShape();
    return id == null ? [] : [{ at: 0, id }];
  };
  return (
    <View style={{ flexDirection: "column", flexGrow: 1, ...ui.windowText }}>
      <Each of={root()} key={(s: Slot) => s.id}>
        {(s: () => Slot) => <Node at={() => s().at} />}
      </Each>
    </View>
  );
}
