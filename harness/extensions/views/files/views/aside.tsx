// The File tab's panels beside the text, each read only: a Markdown file's preview, who last changed each line
// (Blame), the commits that changed the file (History) and the copies kept at each save (Local history). A version
// picked shows as its changes against the text in the tab, or as the file then; Restore asks first (the File tab's
// question) and keeps the tab's text in local history before it writes. None of them changes the text in the tab.
//
// Limits:
// - Blame is of the file as saved: unsaved edits are not in it (the panel says so while there are some). None over 2 MB.
// - A version is not compared with the tab when too many lines may differ (`tooMany` in files.ts): nsh's diff would hold
//   the view. The lines are counted from the two texts, moved ones too, as git is not asked; in texts of over 200,000
//   lines, every line between the first difference and the last counts.
// - No history nor local history beside a file over 4 MB: its text is too long to compare with a version's.
// - History lists the newest 200 commits; a version over 2 MB or binary is named, not shown.
// - The preview shows a file's images (png, jpg, gif, webp, svg up to 5 MB, under the extension's read grant; an
//   HTML `<img>` as its alt text); one that cannot be shown is its alt text. A web image shows only if the app lets
//   views load it. A web or mail link opens in the browser (`openUrl`); a link to a file inside the folder opens it
//   in a tab; any other link does nothing. It draws the first 256 KB, a block at a time (`blocksOf`), a table or code
//   block in a sideways scroll of its own (`Wide`, its bar shown while it overflows). The middle button autoscrolls
//   as in a browser: held, or clicked then moved, the page goes the pointer's way, faster the farther from where it
//   started, and a table or code block it started on goes sideways; a release (held), any press, esc or the pointer
//   leaving ends it. nsh reports no middle press, so a hold starts at its first move. Text selected in a block shows Comment at
//   the selection's end, which comments on the block's lines (`comment.tsx`;
//   a selection stays inside one block, each a document of its own to nsh). The page keys scroll it while it shows
//   alone (the hidden Editor keeps the focus); with Source beside it they are the Editor's.
// - Local history keeps the newest 30 copies of a file, 5 MB together, in the agent's folder: on a remote machine,
//   on that machine.

import { agents, focused, mdImages, notify, openUrl, type Result } from "@getorrery/app";
import {
  Button,
  CH,
  Close,
  CW,
  cleanup,
  computed,
  desktop,
  DiffView,
  ds,
  Editor,
  effect,
  Empty,
  Icon,
  IconButton,
  Input,
  keymap,
  Loading,
  Markdown,
  Muted,
  Notice,
  palette,
  radius,
  Row,
  Scroll,
  Section,
  signal,
  Text,
  Toggle,
  tone,
  untracked,
  View,
} from "@getorrery/app/ui";
import { Outline } from "./outline";
import * as kit from "@getorrery/app/ui";
import { askPicked, asking, marks, picked, read, reading, type Box } from "./comment";
import type { Spot } from "./review";
import { baseName, hasLongLine, openInPane, sessionAt, tooMany, type Doc } from "./files";
import {
  age,
  committed,
  loadAt,
  loadBlame,
  loadLog,
  loadSnaps,
  readSnap,
  short,
  size,
  when,
  type BlameGroup,
  type Commit,
  type Got,
  type Snap,
} from "./history";
import { AUTO_DEAD, autoSpeed, blocksOf, capped, forPreview, gapAbove, headingsOf, linkTo, PREVIEW_CAP, whereOf, type Block } from "./markdown";

/** By namespace: an older app's kit has no `DiffStay`; there a short diff ends under its last line. */
export const Diff = (kit as { DiffStay?: typeof kit.DiffStay }).DiffStay ?? DiffView;

export type Aside = "blame" | "history" | "local";
export const ASIDE_TITLE: Record<Aside, string> = { blame: "Blame", history: "History", local: "Local history" };

export interface PanelProps {
  path: string;
  root: string;
  /** What the file holds as saved: the panel reads again when it changes. */
  saved: () => string;
  /** The text in the tab, with `\n` line ends. */
  now: () => string;
  dirty: () => boolean;
  large: () => boolean;
  /** The file is read, or why not is known. */
  isRead: () => boolean;
  /** Read in parts (`parts.ts`): no version is compared with it. The panel is made again when this changes. */
  big: boolean;
  onClose: () => void;
  /** Put the caret on `line` (from 1). */
  onGoto: (line: number) => void;
  /** Ask, then write `text` to the file; `label` names the version in the question. */
  onRestore: (text: string, label: string) => void;
}

/** The machine the file is on, when it is not this one. */
const remote = () => {
  const m = focused()?.machine;
  return m && m !== "local" ? m : undefined;
};

// ── The preview ─────────────────────────────────────────────────────────────

/** How far an arrow moves the preview, in points: about two lines of its text. */
const STEP = 44;

/** A failed call said as one line: the refusal's why and fix, or the error. */
const failText = (r: Result<unknown>) => (r.ok ? "" : "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);

type Mouse = { pressedButton?: string | null; button?: string | null; position?: { x: number; y: number } };

/** Moves a table or code block sideways by `dx` points: an autoscroll started on it (`Preview`). */
type Sideways = (dx: number) => void;

/**
 * nsh's own sideways bar, shown always while the content is wider than the view (nsh's `ScrollbarMode` "always"
 * never shows while the content fits). A view whose axis has no look keeps the platform's fading indicator.
 */
const SIDEWAYS = {
  mode: "always",
  horizontal: {
    style: { position: "absolute", left: 0, right: 0, bottom: 0, height: 10, padding: 2 },
    thumbStyle: { backgroundColor: palette.dd, borderRadius: radius.pill },
    accessibilityLabel: "Scroll sideways",
  },
};

/**
 * A table or code block in a sideways scroll of its own, laid out at its content's width (never narrower than the
 * view): its bar shows whenever it is wider. `onMiddle` hears a middle-button move or release on it, before the
 * page does (nsh gives a mouse event to the innermost view first), with how to move it sideways.
 */
function Wide(p: { children?: unknown; onMiddle?: (by: Sideways) => void }) {
  let sv: any;
  let x = 0;
  let content = 0;
  const width = signal(0);
  const by: Sideways = (dx) => {
    x = Math.max(0, Math.min(Math.max(0, content - width()), x + dx));
    sv?.scrollTo({ x, animated: false });
  };
  return (
    <Scroll
      horizontal
      // Only once it answers: nsh runs a child expression more than once and keeps one Scroll; the others never do.
      ref={(r: any) => void r?.measure?.().then(() => (sv = r), () => {})}
      scrollbar={SIDEWAYS}
      onLayout={(e: { bounds?: { size?: { width: number } } }) => width.set(e?.bounds?.size?.width ?? 0)}
      onScroll={(e: { offset?: { x: number } }) => (x = e?.offset?.x ?? x)}
      onMouseMove={(e: Mouse) => e?.pressedButton === "middle" && p.onMiddle?.(by)}
      onMouseUp={(e: Mouse) => e?.button === "middle" && p.onMiddle?.(by)}
      style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }}
    >
      {/* Room under the content for the bar, so it never covers the last row. */}
      <View onLayout={(e: { bounds?: { size?: { width: number } } }) => (content = e?.bounds?.size?.width ?? content)} style={{ minWidth: width(), paddingBottom: desktop ? 10 : 0 }}>
        {p.children}
      </View>
    </Scroll>
  );
}

/** What nsh's TextView says of its selection (`onSelectionChange`): the text, and its box in the view when known. */
type Selected = { text?: string; start?: number; bounds?: Box | null; pageBounds?: Box | null };

/**
 * Made once per file and kept while Source shows (hidden), so its place survives Source <-> Preview and a save.
 * `shown`: drawn now (while hidden the text is not parsed again). `keys`: the page keys scroll it now (pageup,
 * pagedown, space, home, end, up, down). A field of its own, unseen, takes the focus then: the hidden Editor's
 * bindings of those keys, made while it has the focus, win over any of a view's, and nsh gives the focus only to a
 * field on Windows. The File tab gives the focus back to the Editor when Source shows again.
 * `y`: where it opens (points down), once first shown; `onY` hears each scroll of a reader after that. `spots`: the
 * file's threads, each a circle in its block's margin.
 */
export function Preview(p: { spots: () => Spot[]; text: () => string; path: string; root: string; shown?: () => boolean; keys?: () => boolean; y?: number; onY?: (y: number) => void }) {
  let sv: any;
  let sink: any;
  /** The outline's keyboard route has the keys (`outline.tsx`): the page keys below stand down while it does. */
  const kbd = signal(false);
  let at = { y: 0, size: 0, content: 0 };
  // Until the place is set again, a scroll heard is the first layout's (at the top), not the reader's.
  const want = p.y ?? 0;
  let settled = !want;
  // Each image read once while the file is open: typing in Both remakes the document, not the reads.
  const images = new Map<string, Promise<string | undefined>>();
  const to = (y: number) => sv?.scrollTo({ y: Math.max(0, Math.min(Math.max(0, at.content - at.size), y)), animated: false });
  const page = () => Math.max(STEP, at.size - STEP);
  effect(() => {
    // The comment dialog, and the outline's list while its keyboard route is open, have the keys (space, the arrows).
    if (asking() || kbd()) return;
    if (!p.keys?.()) return;
    // Asked again after the next layouts: nsh drops a focus asked for before the view is laid out.
    const later = [0, 50, 200].map((ms) => setTimeout(() => sink?.focus(), ms));
    cleanup(() => later.forEach(clearTimeout));
    cleanup(
      keymap.bind(
        {
          pageup: () => to(at.y - page()),
          pagedown: () => to(at.y + page()),
          space: () => to(at.y + page()),
          home: () => to(0),
          end: () => to(at.content),
          up: () => to(at.y - STEP),
          down: () => to(at.y + STEP),
        },
        { when: "always" },
      ),
    );
  });
  // Only a preview laid out reads the text: one left unmounted by a body made again costs nothing.
  const live = signal(false);
  let last = { text: "", cut: false };
  const doc = computed(() => (live() && (p.shown?.() ?? true) ? (last = capped(p.text())) : last));
  const md = computed(() => forPreview(doc().text));
  const cut = computed(() => doc().cut);
  effect(() => {
    if (settled || !live() || !(p.shown?.() ?? true)) return;
    // Again after the next layouts, as the Editor's place: nsh cuts an offset past blocks not laid out yet short.
    const later = [0, 50, 200].map((ms, i) =>
      setTimeout(() => {
        sv?.scrollTo({ y: want, animated: false });
        if (i === 2) settled = true;
      }, ms),
    );
    cleanup(() => later.forEach(clearTimeout));
  });
  const has = computed(() => !live() || md().trim() !== "");
  const blocks = computed(() => blocksOf(md()));
  // The outline: the headings, each one's top in the content (from its block's layout), the scroll and the box.
  const headings = computed(() => headingsOf(blocks()));
  const tops = signal(new Map<string, number>());
  const topOf = (key: string, y: number) => void (tops().get(key) !== y && tops.set(new Map(tops()).set(key, y)));
  const scrollY = signal(0);
  const boxH = signal(0);
  const boxW = signal(0);
  /** The session a comment goes to: the one running in `root`, focused or not; none (no comment) for a file outside it. */
  const agent = () => sessionAt(p.root, p.path, agents(), focused());
  const load = (src: string) => images.get(src) ?? (images.set(src, mdImages(p.path)(src)), images.get(src)!);
  const onLink = (e: { url?: string }) => {
    const to = linkTo(e?.url ?? "", p.path, p.root);
    if (!to) return;
    if ("file" in to) return void openInPane(to.file, p.root);
    void openUrl(to.web).then((r) => !r.ok && notify(`${to.web} did not open. ${failText(r)}`));
  };
  /** One block: its Markdown (a table in a sideways scroll of its own), Comment at its selection, its mark once commented. */
  const block = (b: () => Block) => {
    const width = signal(0);
    const onSelect = (e: Selected) => {
      const mine = picked()?.key === b().key && picked()?.path === p.path;
      if (e?.text?.trim()) picked.set({ path: p.path, root: p.root, key: b().key, start: b().start, end: b().end, text: e.text, at: e.bounds ?? undefined, page: e.pageBounds ?? undefined });
      else if (mine) picked.set(null);
    };
    const body = (bars: boolean) => <Markdown markdown={b().text} selectable links="report" scrollbars={bars} onLinkPress={onLink} loadImage={load} onSelectionChange={(e) => onSelect(e as Selected)} />;
    /** Comment, at the end of the selection's box (its right edge, its last row), kept inside the block. */
    const action = () => {
      const s = picked();
      if (!s || s.path !== p.path || s.key !== b().key || !agent()) return null;
      const at = s.at;
      const left = at ? Math.max(0, Math.min(at.origin.x + at.size.width + 4, width() - 26)) : Math.max(0, width() - 26);
      const top = at ? Math.max(0, at.origin.y + at.size.height - 24) : 0;
      return (
        // On the press going down, as the old ADE's mousedown: the press may clear the text's selection before it ends.
        <View style={{ position: "absolute", left, top }} onPressDown={() => askPicked(p.text())}>
          <IconButton icon="feedback" size={22} title="Comment on selection" label="Comment on selection" onPress={() => askPicked(p.text())} />
        </View>
      );
    };
    /** The comments added on this block's lines this run: a mark in the margin, its notes on hover. */
    const notes = () => marks().filter((m) => m.path === p.path && m.start <= b().end && m.end >= b().start);
    /** The threads that end in this block. */
    const here = () => p.spots().filter((s) => s.at.lines[1] >= b().start && s.at.lines[1] <= b().end);
    // Each block is a document of its own to nsh, so the space between two is ours (it was nsh's).
    const above = () => {
      const all = blocks();
      const i = all.findIndex((x) => x.key === b().key);
      return desktop ? gapAbove(all[i - 1]?.kind, b().kind) : 0;
    };
    return (
      <View
        style={{ flexDirection: "column", marginTop: above() }}
        onLayout={(e: { bounds?: { origin?: { y: number }; size?: { width: number } } }) => {
          width.set(e?.bounds?.size?.width ?? 0);
          // The block's top in the content (its parent, the content View, is the Scroll's first child).
          if (b().kind === "heading" && e?.bounds?.origin) topOf(b().key, e.bounds.origin.y);
        }}
      >
        {b().kind === "table" || b().kind === "code" ? <Wide onMiddle={(by) => auto || (side = by)}>{body(false)}</Wide> : <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }}>{body(true)}</View>}
        {action()}
        {here().length ? (
          <View style={{ position: "absolute", right: desktop ? -24 : 0, top: 2, flexDirection: "column", gap: 4 }}>
            {here().map((s) => (
              <kit.ThreadMark of={s.of} size={18} on={reading()?.ids.includes(s.of.thread)} onPress={(e) => read(p, [s], e?.pagePosition)} />
            ))}
          </View>
        ) : null}
        {notes().length ? (
          // In the reading column's margin, so the text does not move (the old ADE's `.md-mark`).
          <View
            tooltip={notes().map((m) => `${whereOf(m)}: ${m.note}`).join("\n")}
            accessibilityLabel={`Commented · ${notes().map((m) => whereOf(m)).join(", ")}`}
            style={
              desktop
                ? { position: "absolute", right: -24, top: 2, width: 18, height: 18, borderRadius: radius.pill, borderWidth: 1, borderColor: ds.ind, backgroundColor: palette.sel, alignItems: "center", justifyContent: "center" }
                : { position: "absolute", right: 0, top: 0 }
            }
          >
            {desktop ? <Icon name="feedback" size={11} color={ds.ind} /> : <Text style={{ color: tone("ac") }}>●</Text>}
          </View>
        ) : null}
      </View>
    );
  };
  // ── The middle button's autoscroll, as browsers' ──
  // nsh tells a view nothing when the middle button goes down (nsh-platform-windows input.rs: a press of a button
  // other than the left goes no further), only its moves (`pressedButton`) and its release (`onMouseUp`): a hold
  // starts at its first move, a click at its release.
  /** Where it started and where the pointer is (the preview's points); `held`: the button is still down. */
  let auto: { x: number; y: number; px: number; py: number; held: boolean } | null = null;
  /** The table or code block it started on, which the pointer's sideways distance moves. */
  let side: Sideways | null = null;
  /** A press ended a click's autoscroll: its moves and its release start nothing. */
  let skip = false;
  let goal = 0;
  let tick: ReturnType<typeof setInterval> | undefined;
  const anchor = signal<{ x: number; y: number } | null>(null);
  const stop = () => {
    clearInterval(tick);
    tick = undefined;
    auto = null;
    side = null;
    anchor.set(null);
  };
  cleanup(stop);
  effect(() => {
    if (anchor()) cleanup(keymap.bind("escape", stop, { when: "always" }));
  });
  const start = (x: number, y: number, held: boolean) => {
    auto = { x, y, px: x, py: y, held };
    goal = at.y;
    anchor.set({ x, y });
    tick = setInterval(() => {
      if (!auto) return;
      const v = autoSpeed(auto.py - auto.y);
      if (v) to((goal = Math.max(0, Math.min(Math.max(0, at.content - at.size), goal + v))));
      const h = autoSpeed(auto.px - auto.x);
      if (h) side?.(h);
    }, 16);
  };
  const onMove = (e: Mouse) => {
    const q = e?.position;
    if (!q) return;
    if (skip) return void (e.pressedButton || (skip = false));
    if (!auto) return void (e.pressedButton === "middle" && start(q.x, q.y, true));
    // Held: a move without the middle button is its release (one outside the window is never heard). After a
    // click: a press of any button ends it.
    if (auto.held ? e.pressedButton !== "middle" : e.pressedButton) {
      skip = !auto.held;
      return stop();
    }
    auto.px = q.x;
    auto.py = q.y;
  };
  const onUp = (e: Mouse) => {
    if (skip) return void (skip = false);
    const q = e?.position;
    if (!auto) return void (e?.button === "middle" && q && start(q.x, q.y, false));
    // Released near where it went down: a click, which stays on until the next press; a hold ends.
    const near = Math.max(Math.abs(auto.px - auto.x), Math.abs(auto.py - auto.y)) <= AUTO_DEAD;
    if (auto.held && e?.button === "middle" && near) auto.held = false;
    else stop();
  };
  return (
    <View
      style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, minHeight: 0, flexDirection: "column" }}
      onMouseMove={onMove}
      onMouseUp={onUp}
      onMouseLeave={() => auto && stop()}
    >
    {/* The keys' field: empty, unseen, out of the pointer's way; what is typed in it is dropped. */}
    <Input
      ref={(r: any) => (sink = r)}
      value=""
      onChange={() => {}}
      accessibilityLabel="Markdown preview: page keys scroll it"
      style={{ position: "absolute", left: 0, top: 0, width: 1, height: 1, opacity: 0, pointerEvents: "none" }}
    />
    <Scroll
      // Only once it answers, as `Wide`'s: a ref nsh made and dropped never does.
      ref={(r: any) => void r?.measure?.().then(() => (sv = r), () => {})}
      onLayout={(e: { bounds?: { size?: { height: number; width?: number } } }) => {
        at.size = e?.bounds?.size?.height ?? at.size;
        boxH.set(at.size);
        boxW.set(e?.bounds?.size?.width ?? boxW());
        live.set(true);
      }}
      onScroll={(e: { offset?: { y: number }; size?: { height: number }; contentSize?: { height: number } }) => {
        at = { y: e?.offset?.y ?? at.y, size: e?.size?.height ?? at.size, content: e?.contentSize?.height ?? at.content };
        scrollY.set(at.y);
        // Hidden (Source alone), its offset is the empty box's, not the reader's.
        if (settled && (p.shown?.() ?? true)) p.onY?.(at.y);
      }}
      // minHeight 0: a flex child's least height is otherwise its content's.
      style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, minHeight: 0, ...(desktop ? { borderLeftWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg } : {}) }}
    >
      {/* `.md-body .rte-view`: a 760-point reading column, centred. */}
      <View
        onLayout={(e: { bounds?: { size?: { height: number } } }) => (at.content = e?.bounds?.size?.height ?? at.content)}
        style={desktop ? { width: "100%", maxWidth: 760, alignSelf: "center", paddingTop: 28, paddingHorizontal: 32, paddingBottom: 60 } : { paddingHorizontal: CW }}
      >
        {cut() ? <Notice kind="info" text={`A long file: the preview draws its first ${PREVIEW_CAP / 1024} KB. Source has all of it.`} /> : null}
        {has() ? (
          <Each of={blocks()} key={(b: Block) => b.key}>
            {(b: () => Block) => block(b)}
          </Each>
        ) : (
          <Empty text="Nothing to preview" icon="file" body="The file is empty: type in Source to see it here." />
        )}
      </View>
    </Scroll>
    {desktop && (p.shown?.() ?? true) ? <Outline headings={headings} tops={tops} y={scrollY} size={boxH} width={boxW} onGo={(top) => sv?.scrollTo({ y: Math.max(0, Math.min(Math.max(0, at.content - at.size), top)), animated: true })} kbd={kbd} /> : null}
    {anchor() ? (
      // Over the page while it runs: the cursor says so, and a press ends it without following a link or selecting.
      <View testID="md-autoscroll" onPressDown={stop} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, cursor: "all-scroll" }}>
        {desktop ? (
          // Where it started, as browsers mark it.
          <View style={{ position: "absolute", left: anchor()!.x - 10, top: anchor()!.y - 10, width: 20, height: 20, borderRadius: radius.pill, borderWidth: 1, borderColor: palette.d2, backgroundColor: ds.panel, alignItems: "center", justifyContent: "center", pointerEvents: "none" }}>
            <View style={{ width: 4, height: 4, borderRadius: radius.pill, backgroundColor: palette.d2 }} />
          </View>
        ) : null}
      </View>
    ) : null}
    </View>
  );
}

// ── The frame of a panel ────────────────────────────────────────────────────

function Frame(p: { title: string; note?: string; children?: unknown; onClose: () => void; hint?: string }) {
  const on = remote();
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
      <Section title={`${p.title}${on ? ` · on ${on}` : ""}${p.note ? ` · ${p.note}` : ""}`} right={<Close onPress={p.onClose} />} />
      {p.children}
      {desktop || !p.hint ? null : <Muted numberOfLines={1}>{p.hint}</Muted>}
    </View>
  );
}

/** Loading, or why it failed: not a repository, not in git, or an error with Try again. Called inside an expression. */
function failure(g: Got<unknown> | undefined, what: string, retry: () => void) {
  if (!g) return <View style={{ padding: desktop ? 12 : 0 }}><Loading text={`Reading ${what}…`} /></View>;
  if (g.ok) return null;
  if (g.kind !== "error") return <Empty text={g.why} icon="git" body={g.fix} />;
  return <Empty tone="error" text={g.why} body={g.fix} action={<Button text="Try again" size="sm" onPress={retry} />} />;
}

/** Read with `load` now and each time the file is saved; a read that comes back after a newer one is dropped. */
function reader<T>(saved: () => string, load: () => Promise<T>) {
  const got = signal<T | undefined>(undefined);
  let asked = 0;
  const read = async () => {
    const n = ++asked;
    got.set(undefined);
    const r = await load();
    if (n === asked) got.set(r);
  };
  effect(() => {
    saved();
    untracked(() => void read());
  });
  return { got, read };
}

/** alt+j and alt+k pick the next and the previous row of a list of `count()`. */
function pickKeys(count: () => number, at: () => number, pick: (i: number) => void) {
  const by = (d: number) => {
    const n = count();
    if (n) pick(Math.max(0, Math.min(n - 1, at() < 0 ? 0 : at() + d)));
  };
  cleanup(keymap.bind("alt+j", () => by(1), { when: "always" }));
  cleanup(keymap.bind("alt+k", () => by(-1), { when: "always" }));
}

const LIST = desktop ? { flexGrow: 0, flexShrink: 0, maxHeight: 240 } : { flexGrow: 0, flexShrink: 0, maxHeight: 8 * CH };

// ── Blame ───────────────────────────────────────────────────────────────────

export function BlamePanel(p: PanelProps) {
  // Not before the file is read: until then it is not known to be large.
  const { got, read } = reader(() => (p.isRead(), p.saved()), () => (p.large() || !p.isRead() ? Promise.resolve(undefined as never) : loadBlame(p.path)));
  const picked = signal(-1);
  const groups = () => {
    const g = got();
    return g?.ok ? g.value : [];
  };
  const pick = (i: number) => {
    picked.set(i);
    const g = groups()[i];
    if (g) p.onGoto(g.from);
  };
  pickKeys(() => groups().length, picked, pick);
  const said = (g: BlameGroup) => {
    const lines = g.to > g.from ? `Lines ${g.from}–${g.to}` : `Line ${g.from}`;
    return committed(g) ? `${short(g.sha)} · ${g.author}, ${age(g.time)} ago: ${g.summary}` : `${lines}: not committed yet.`;
  };
  return (
    <Frame title="Blame" onClose={p.onClose} hint="alt+j/k next/previous · press a row for its commit · alt+b close">
      {p.large() ? (
        <Empty text="No blame over 2 MB" icon="git" body="Run git blame in the session's terminal." />
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>
          {p.dirty() ? <Notice kind="info" text="Blame is of the saved file: save to see your edits here." /> : null}
          {groups()[picked()] ? <Notice kind="info" text={said(groups()[picked()])} /> : null}
          {failure(got(), "who changed each line", () => void read())}
          <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
            {groups().map((g, i) => (
              <Row
                text={`${g.from}${g.to > g.from ? `–${g.to}` : ""}  ${committed(g) ? g.author : "not committed yet"}`}
                note={committed(g) ? `${age(g.time)} · ${short(g.sha)}` : undefined}
                dim={!committed(g)}
                selected={i === picked()}
                onPress={() => pick(i)}
              />
            ))}
          </Scroll>
        </View>
      )}
    </Frame>
  );
}

// ── A version, beside the text in the tab ───────────────────────────────────

type Form = "Changes" | "File";

/** The version picked: loading, why it is not shown, or its changes / its text. Called inside an expression. */
function version(d: Doc | undefined, path: string, now: () => string, label: string, form: Form, setForm: (f: Form) => void, onRestore: (text: string) => void) {
  if (!d) return <View style={{ padding: desktop ? 12 : 0 }}><Loading text={`Reading ${label}…`} /></View>;
  if (!d.ok) return <Empty text={d.why} icon="file" body={d.fix} />;
  const language = hasLongLine(d.text) ? undefined : baseName(path);
  const heavy = computed(() => form === "Changes" && tooMany(d.text, now()));
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column", ...(desktop ? { borderTopWidth: 1, borderColor: ds.hair } : {}) }}>
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: desktop ? 8 : CW, height: desktop ? 36 : CH, paddingHorizontal: desktop ? 10 : 0 }}>
        <Toggle options={["Changes", "File"]} value={form} onChange={(v) => setForm(v as Form)} />
        <Text style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, ...(desktop ? { numberOfLines: 1, fontSize: 12, color: palette.d } : {}) }}>
          {form === "Changes" ? " then → now in the tab" : " as it was then, read only"}
        </Text>
        <Button text="Restore this version" size="sm" onPress={() => onRestore(d.text)} />
      </View>
      {form === "Changes" ? (
        <View style={{ flexGrow: 1, flexBasis: 0 }}>
          {heavy() ? (
            <Empty text="Too many lines changed to compare the whole file" icon="diff" body="Press File to read this version." />
          ) : (
            <Diff style={{ flexGrow: 1 }} oldValue={d.text} newValue={now()} language={language} layout="unified" indicators="classic" />
          )}
        </View>
      ) : (
        <Editor style={{ flexGrow: 1 }} value={d.text} readOnly language={language} softWrap />
      )}
    </View>
  );
}

/** A list of versions above the one picked: `load` reads a version's text. */
function Versions<T>(p: {
  panel: PanelProps;
  title: string;
  note?: string;
  what: string;
  got: () => Got<T[]> | undefined;
  read: () => void;
  empty: { text: string; body: string };
  row: (v: T) => { text: string; note: string; label: string };
  load: (v: T) => Promise<Doc>;
  hint: string;
}) {
  const picked = signal(-1);
  const shown = signal<Doc | undefined>(undefined);
  const form = signal<Form>("Changes");
  const list = () => {
    const g = p.got();
    return g?.ok ? g.value : [];
  };
  let asked = 0;
  const pick = async (i: number) => {
    const v = list()[i];
    if (!v) return;
    const n = ++asked;
    picked.set(i);
    shown.set(undefined);
    const d = await p.load(v);
    if (n === asked) shown.set(d);
  };
  pickKeys(() => list().length, picked, (i) => void pick(i));
  // A new read (a save) drops the pick: the list may have moved.
  effect(() => {
    p.got();
    untracked(() => picked.set(-1));
  });
  if (p.panel.big)
    return (
      <Frame title={p.title} onClose={p.panel.onClose}>
        <Empty text={`No ${p.title.toLowerCase()} over 4 MB`} icon="clock" body={`Its text is too long to compare with a version's. ${p.title === "History" ? "Run git log in the session's terminal." : "The copies are in the folder's .orrery/history."}`} />
      </Frame>
    );
  return (
    <Frame title={p.title} note={p.note} onClose={p.panel.onClose} hint={p.hint}>
      {failure(p.got(), p.what, p.read)}
      {p.got()?.ok && !list().length ? <Empty text={p.empty.text} icon="clock" body={p.empty.body} /> : null}
      <Scroll style={LIST}>
        {list().map((v, i) => {
          const r = p.row(v);
          return <Row text={r.text} note={r.note} selected={i === picked()} onPress={() => void pick(i)} />;
        })}
      </Scroll>
      {(() => {
        const v = list()[picked()];
        if (!v) return list().length ? <Muted style={desktop ? { padding: 12 } : undefined}>{desktop ? "Pick a version to compare it with the tab." : " alt+j pick a version"}</Muted> : null;
        const label = p.row(v).label;
        return version(shown(), p.panel.path, p.panel.now, label, form(), form.set, (text) => p.panel.onRestore(text, label));
      })()}
    </Frame>
  );
}

export function HistoryPanel(p: PanelProps) {
  const { got, read } = reader(p.saved, () => loadLog(p.path));
  return (
    <Versions
      panel={p}
      title="History"
      what="the file's commits"
      got={got}
      read={() => void read()}
      empty={{ text: "No commits", body: "" }}
      row={(c) => ({ text: c.subject || "(no message)", note: `${c.author} · ${age(c.time)} · ${short(c.sha)}`, label: `${short(c.sha)} ${c.subject}` })}
      load={(c) => loadAt(p.path, c)}
      hint="alt+j/k pick a commit · Restore asks first · alt+h close"
    />
  );
}

export function LocalPanel(p: PanelProps) {
  const { got, read } = reader(p.saved, () => loadSnaps(p.root, p.path));
  return (
    <Versions
      panel={p}
      title="Local history"
      note="a copy at each save"
      what="the copies kept"
      got={got}
      read={() => void read()}
      empty={{ text: "No copy yet", body: "A copy is kept each time you save (ctrl+s), the newest 30, in the folder's .orrery/history." }}
      row={(s) => ({ text: when(s.at), note: `${age(s.at / 1000)} · ${size(s.bytes)}`, label: `the copy of ${when(s.at)}` })}
      load={(s) => readSnap(p.root, p.path, s)}
      hint="alt+j/k pick a copy · Restore asks first · alt+l close"
    />
  );
}
