// The Git graph tab on the desktop: the checked-out branch and its upstream on top, a filter, then the last commits of
// every branch (200 at a time, "Load more" for the next), git's own graph drawn as coloured lane columns (a colour per
// lane), each commit's refs as badges, its subject, author and age. A press (or ↑/↓) selects a commit: under the list
// its details (message, author, date, hash, parents), its changed files with +/−, and the pressed file's diff.
// ctrl+press on a second commit (or "Compare with selected" in its menu) shows the range between the two; esc clears.
// A right click (or shift+F10 on the selected commit) opens the commit's menu: copy, branch, checkout, cherry-pick,
// revert, reset; the arrows walk it, enter picks. The diff's Unified / Side by side is remembered
// (`[extensions.git-graph] diff`). Same reads as the terminal's (`./graph`).

import { desk, followed, GIT_REFS, live, notify, run, sessionLabel } from "@getorrery/app";
import {
  Badge,
  Button,
  cleanup,
  computed,
  DiffView,
  cutMiddle,
  ds,
  effect,
  Empty,
  Field,
  focusRing,
  Icon,
  IconButton,
  keymap,
  Loading,
  MenuList,
  MenuRow,
  MenuRule,
  Modal,
  Muted,
  Notice,
  palette,
  Scroll,
  SearchField,
  Seg,
  signal,
  Text,
  type Tint,
  Toggle,
  TreeRow,
  type GitState,
  untracked,
  tip,
  View,
  ViewBar,
} from "@getorrery/app/ui";
import {
  branchProblem,
  commitMenu,
  commitsAfter,
  dirtyCount,
  filterRows,
  loadDetail,
  loadFiles,
  loadGraph,
  loadSides,
  nextItem,
  PAGE,
  parseRefs,
  resetSteps,
  resetText,
  runWrite,
  type CommitFile,
  type Details,
  type Files,
  type Graph,
  type RefKind,
  type ResetMode,
  type Row,
  type Sides,
  type Span,
  type Write,
} from "./graph";
import { diffLayout } from "./layout";

const LANES = [palette.ac, palette.lv, palette.ok, palette.at, palette.ch, palette.er];
const REF_TINT: Record<RefKind, Tint> = { head: "ac", local: "ok", remote: "lv", tag: "at" };
const STATE: Record<string, GitState> = { M: "modified", A: "added", D: "deleted", R: "renamed", C: "added", T: "modified" };
const short = (h: string) => h.slice(0, 7);

/** git's graph as spans: each two columns a lane in its colour, a commit's `*` a dot. */
function lanes(graph: string) {
  return (
    <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 13, flexShrink: 0 }}>
      {[...graph].map((ch, i) => (
        <Text style={{ color: LANES[Math.floor(i / 2) % LANES.length], fontWeight: ch === "*" ? "700" : "400" }}>{ch === "*" ? "●" : ch === " " ? " " : ch}</Text>
      ))}
    </Text>
  );
}

type Dialog =
  | { kind: "branch"; hash: string; name: string; problem?: string }
  | { kind: "confirm"; hash: string; w: Write; title: string; text: string; go: string }
  | { kind: "reset"; hash: string; mode: ResetMode; step: number; after: number; dirty: number; branch: string };

export default function DesktopGitGraph() {
  const graph = signal<Graph | undefined>(undefined);
  const limit = signal(PAGE);
  const query = signal("");
  /** The selected commit (its full hash when git gave one), and the second one of a comparison. */
  const selected = signal<string | undefined>(undefined);
  const compare = signal<string | undefined>(undefined);
  const detail = signal<Details | "loading" | undefined>(undefined);
  const files = signal<Files | "loading" | undefined>(undefined);
  const file = signal<CommitFile | undefined>(undefined);
  const sides = signal<Sides | "loading" | undefined>(undefined);
  const layout = diffLayout();
  const split = () => layout.form() === "split";
  /** The commit menu where it opened; `at` is the item the arrows are on (-1: none yet, a right click). */
  const menu = signal<{ hash: string; x: number; y: number; at: number } | null>(null);
  const dialog = signal<Dialog | null>(null);
  const problem = signal<{ why: string; fix: string } | null>(null);
  const busy = signal(false);
  const cwd = computed(() => followed()?.cwd);
  const idOf = (r: Row) => r.commit!.full ?? r.commit!.hash;
  const commits = () => {
    const g = graph();
    return g?.ok ? g.rows.filter((r) => r.commit) : [];
  };
  const shown = () => {
    const g = graph();
    return g?.ok ? filterRows(g.rows, query()) : [];
  };
  const rowOf = (hash?: string) => (hash ? commits().find((r) => idOf(r) === hash || r.commit!.hash === hash) : undefined);
  const local = computed(() => {
    const g = graph();
    return new Set(g?.ok ? g.branches.map((b) => b.name) : []);
  });
  const current = () => {
    const g = graph();
    return g?.ok ? g.branches.find((b) => b.current) : undefined;
  };
  /** One commit, or the range between the two: the one further down the list (older) is the base. */
  const span = (): Span | undefined => {
    const a = selected();
    const b = compare();
    if (!a) return undefined;
    if (!b) return { hash: a };
    const list = commits();
    const ia = list.findIndex((r) => idOf(r) === a);
    const ib = list.findIndex((r) => idOf(r) === b);
    return ia >= ib ? { base: a, tip: b } : { base: b, tip: a };
  };
  const key = (s?: Span) => (!s ? "" : "hash" in s ? s.hash : `${s.base}..${s.tip}`);

  // `git log` for the folder followed, again when a branch or HEAD moves; an answer for a folder left meanwhile is dropped.
  const follow = live(cwd, (dir) => loadGraph(dir, untracked(limit)), (g) => graph.set(g), GIT_REFS);
  const load = follow.now;
  cleanup(follow.stop);
  const more = () => {
    limit.set(limit() + PAGE);
    void load();
  };
  const clear = () => {
    selected.set(undefined);
    compare.set(undefined);
    detail.set(undefined);
    files.set(undefined);
    file.set(undefined);
    sides.set(undefined);
  };
  /** Reads what `span()` names: the commit's details (one commit), then the files. */
  const open = async () => {
    const c = cwd();
    const s = span();
    if (!c || !s) return;
    const k = key(s);
    file.set(undefined);
    sides.set(undefined);
    files.set("loading");
    detail.set("hash" in s ? "loading" : undefined);
    if ("hash" in s) {
      const d = await loadDetail(c, s.hash);
      if (key(span()) === k) detail.set(d);
    }
    const f = await loadFiles(c, s);
    if (key(span()) === k) files.set(f);
  };
  const pick = (hash: string) => {
    compare.set(undefined);
    selected.set(hash);
    void open();
  };
  const compareWith = (hash: string) => {
    if (!selected() || selected() === hash) return pick(hash);
    compare.set(hash);
    void open();
  };
  const showFile = async (f: CommitFile) => {
    const c = cwd();
    const s = span();
    if (!c || !s) return;
    file.set(f);
    sides.set("loading");
    const r = await loadSides(c, s, f);
    if (file() === f) sides.set(r);
  };
  const step = (d: number) => {
    const list = shown().filter((r) => r.commit);
    if (!list.length) return;
    const i = list.findIndex((r) => idOf(r) === selected());
    pick(idOf(list[Math.max(0, Math.min(list.length - 1, i < 0 ? 0 : i + d))]));
  };

  effect(() => {
    cwd();
    clear();
    limit.set(PAGE);
  });
  // Read and watched only while shown: hidden, nothing runs, and the view reads once when it is shown again.
  effect(() => follow.sync(cwd(), desk.self.shown()));
  cleanup(
    keymap.bind(
      {
        r: () => void load(),
        // The arrows walk the open menu's items, else the commits; nothing while a dialog is up.
        up: () => arrow(-1),
        down: () => arrow(1),
        enter: () => {
          const m = menu();
          const it = m && commitMenu(m.hash, selected(), busy())[m.at];
          if (m && it && it !== "rule" && !it.disabled) choose(it.id, m.hash);
        },
        // shortcut: opens under the head, not at the row (the Scroll's offset is not read); a list's menu key.
        "shift+f10": () => {
          const h = selected();
          if (h && !menu() && !dialog()) menu.set({ hash: h, x: 40, y: 44, at: nextItem(commitMenu(h, h, busy()), -1, 1) });
        },
        escape: () => {
          if (dialog()) return;
          if (menu()) return menu.set(null);
          if (compare()) {
            compare.set(undefined);
            return void open();
          }
          clear();
        },
      },
      { when: "notEditing" },
    ),
  );

  const arrow = (by: 1 | -1) => {
    const m = menu();
    if (m) return menu.set({ ...m, at: nextItem(commitMenu(m.hash, selected(), busy()), m.at, by) });
    if (!dialog()) step(by);
  };

  // ── The commit menu's commands ──
  const copy = async (text: string, what: string) => {
    const r = await run("clipboard", [text]);
    if (r.ok) notify(`Copied ${what}.`);
    else problem.set({ why: "refused" in r ? r.refused.why : r.error, fix: "refused" in r ? r.refused.fix : "Copy it from the details instead." });
  };
  const copyMessage = async (hash: string) => {
    const c = cwd();
    if (!c) return;
    const d = await loadDetail(c, hash);
    if (d.ok) void copy(d.detail.message, "the message");
    else problem.set(d);
  };
  const write = async (w: Write, hash: string, done: string) => {
    const c = cwd();
    if (!c || busy()) return;
    busy.set(true);
    problem.set(null);
    const r = await runWrite(c, w, hash);
    busy.set(false);
    if (r.ok) notify(done);
    else problem.set(r);
    await load();
    if (selected()) void open();
  };
  const askReset = async (hash: string) => {
    const c = cwd();
    if (!c) return;
    const [after, dirty] = await Promise.all([commitsAfter(c, hash), dirtyCount(c)]);
    dialog.set({ kind: "reset", hash, mode: "mixed", step: 1, after, dirty, branch: current()?.name ?? "HEAD" });
  };
  const choose = (id: string, hash: string) => {
    menu.set(null);
    const s = short(hash);
    const subject = rowOf(hash)?.commit?.subject ?? "";
    if (id === "copy-hash") return void copy(hash, `${s}`);
    if (id === "copy-message") return void copyMessage(hash);
    if (id === "compare") return compareWith(hash);
    if (id === "branch") return dialog.set({ kind: "branch", hash, name: "" });
    if (id === "checkout")
      return dialog.set({
        kind: "confirm",
        hash,
        w: { kind: "checkout" },
        title: `Check out ${s}`,
        text: `The files become ${s} (${subject}) and HEAD is detached: commits made here belong to no branch. Create a branch here to keep them.`,
        go: "Check out",
      });
    if (id === "cherry-pick")
      return dialog.set({ kind: "confirm", hash, w: { kind: "cherry-pick" }, title: `Cherry-pick ${s}`, text: `${subject}: its change is committed again on ${current()?.name ?? "HEAD"}.`, go: "Cherry-pick" });
    if (id === "revert")
      return dialog.set({ kind: "confirm", hash, w: { kind: "revert" }, title: `Revert ${s}`, text: `${subject}: a new commit on ${current()?.name ?? "HEAD"} undoes its change.`, go: "Revert" });
    if (id === "reset") return void askReset(hash);
  };

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      {head()}
      {problem() ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 4, padding: 8, flexShrink: 0 }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
            <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} />
          </View>
          <IconButton icon="close" size="sm" title="Dismiss" onPress={() => problem.set(null)} />
        </View>
      ) : null}
      <Scroll style={{ flexGrow: 2, flexBasis: 0 }}>{body()}</Scroll>
      {selected() ? detailPane() : null}
      {menu() ? commitMenuBox() : null}
      {dialog() ? dialogBox() : null}
    </View>
  );

  /** The checked-out branch, its upstream and how far apart; the filter; the branch count; refresh. */
  function head() {
    const g = graph();
    const cur = current();
    return (
      <ViewBar style={{ backgroundColor: palette.bar }}>
        <Icon name="branch" size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.d2 }}>{cur?.name ?? (g?.ok ? "detached HEAD" : "Git graph")}</Text>
        {cur ? (
          <Text style={{ numberOfLines: 1, flexShrink: 1000, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>
            {cur.upstream ? `${cur.upstream}${cur.track ? ` · ${cur.track}` : ""}` : "no upstream"}
          </Text>
        ) : null}
        <Muted numberOfLines={1} style={{ flexShrink: 1000, minWidth: 0, fontSize: 12 }}>{sessionLabel()}</Muted>
        <View style={{ flexGrow: 1 }} />
        <View style={{ width: 220, flexShrink: 1, minWidth: 80 }}>
          <SearchField placeholder="Filter: message, author, hash" accessibilityLabel="Filter commits" value={query()} onChange={({ value }: { value: string }) => query.set(value)} />
        </View>
        {g?.ok ? <Text style={{ fontSize: 12, color: palette.d }}>{`${g.branches.length} ${g.branches.length === 1 ? "branch" : "branches"}`}</Text> : null}
        <IconButton icon="refresh" size="sm" title="Read again (r)" onPress={() => void load()} />
      </ViewBar>
    );
  }

  function body() {
    if (!cwd()) return <Empty icon="graph" text="No session open" body="Open a session in a git repository to see its history." />;
    const g = graph();
    if (!g) return <View style={{ padding: 12 }}><Loading text="Reading the history…" rows={4} /></View>;
    if (!g.ok) return <Empty tone="error" text={g.why} body={g.fix} action={<Button text="Try again" icon="refresh" onPress={() => void load()} />} />;
    if (!g.rows.length) return <Empty icon="commit" text="No commits yet" body="Make a first commit, then press r." />;
    const rows = shown();
    const n = commits().length;
    return (
      <View style={{ flexDirection: "column", paddingVertical: 4 }}>
        {rows.length ? null : <Empty icon="filter" text="No commit matches the filter" body={`It looks in the subjects, authors and hashes of the ${n} commits read.`} />}
        <Each of={rows} key="index">
          {(r: () => Row) => (r().commit ? commit(r()) : between(r()))}
        </Each>
        {n >= limit() ? (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, paddingVertical: 6 }}>
            <Text style={{ fontSize: 12, color: palette.d }}>{`The last ${n} commits.`}</Text>
            <Button size="sm" kind="ghost" text="Load more" onPress={more} />
          </View>
        ) : null}
      </View>
    );
  }

  /** Only lane lines between two commits (`|\`, `|/`): half a row, so the lanes read as joined. */
  function between(r: Row) {
    return <View style={{ flexDirection: "row", height: 14, overflow: "hidden", paddingLeft: 12 }}>{lanes(r.graph)}</View>;
  }

  function commit(r: Row) {
    const c = r.commit!;
    const id = idOf(r);
    const sel = selected() === id || compare() === id;
    return (
      <View
        accessibilityLabel={`${c.hash} ${c.subject}`}
        onPress={(ev: any) => (ev?.modifiers?.control || ev?.modifiers?.platform ? compareWith(id) : pick(id))}
        focusVisibleStyle={focusRing()}
        onContextMenu={(ev: any) => menu.set({ hash: id, x: ev?.pagePosition?.x ?? 0, y: ev?.pagePosition?.y ?? 0, at: -1 })}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          alignItems: "center",
          height: 26,
          gap: 8,
          paddingLeft: 10,
          paddingRight: 12,
          borderLeftWidth: 2,
          borderLeftColor: sel ? palette.pri : "transparent",
          backgroundColor: sel ? palette.sel : "transparent",
          cursor: "pointer",
          overflow: "hidden",
        }}
      >
        {lanes(r.graph)}
        <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{c.hash}</Text>
        {parseRefs(c.refs, local()).map((ref) => (
          <Badge text={ref.kind === "tag" ? `# ${ref.name}` : ref.name} tint={REF_TINT[ref.kind]} panel />
        ))}
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 40, color: sel ? palette.ink : palette.d2 }}>{c.subject.replace(/ /g, " ")}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1000, maxWidth: 120, fontSize: 12, color: palette.d }}>{c.author}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 12, color: palette.d }}>{c.age.replace(/ ago$/, "")}</Text>
      </View>
    );
  }

  /** Under the list: the commit's (or the range's) title, then its details and files on the left, a file's diff on the right. */
  function detailPane() {
    const s = span();
    const f = files();
    const subject = rowOf(selected())?.commit?.subject ?? "";
    const title = !s ? "" : "hash" in s ? `${short(s.hash)}  ${subject}` : `Compare ${short(s.base)} → ${short(s.tip)}`;
    return (
      <View style={{ flexGrow: 3, flexBasis: 0, flexDirection: "column", minHeight: 160, borderTopWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 8, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, flexShrink: 0 }}>
          <Icon name={s && "hash" in s ? "commit" : "diff"} size={14} color={palette.ac} />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: palette.ink }}>{title}</Text>
          {f && f !== "loading" && f.ok ? <Text style={{ fontSize: 12, color: palette.d }}>{`${f.files.length} ${f.files.length === 1 ? "file" : "files"}`}</Text> : null}
          {compare() ? <Button size="sm" kind="ghost" text="Clear comparison" onPress={() => (compare.set(undefined), void open())} /> : null}
          <IconButton icon="close" size="sm" title="Close (escape)" onPress={clear} />
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row" }}>
          <Scroll style={{ width: 300, flexShrink: 0, borderRightWidth: 1, borderColor: ds.hair }}>
            {s && "hash" in s ? meta() : range(s)}
            {fileList()}
          </Scroll>
          {diff()}
        </View>
      </View>
    );
  }

  function meta() {
    const d = detail();
    if (!d || d === "loading") return <View style={{ padding: 12 }}><Loading text="Reading the commit…" rows={2} /></View>;
    if (!d.ok) return <Empty tone="error" text={d.why} body={d.fix} action={<Button text="Try again" icon="refresh" onPress={() => void open()} />} />;
    const x = d.detail;
    const [subject, ...body] = x.message.split("\n");
    const label = (t: string) => <Text style={{ width: 56, flexShrink: 0, fontSize: 12, color: palette.d }}>{t}</Text>;
    return (
      <View style={{ flexDirection: "column", gap: 4, padding: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Text style={{ fontSize: 13, fontWeight: "600", color: palette.ink }}>{subject}</Text>
        {body.join("\n").trim() ? <Text style={{ fontSize: 12, color: palette.d2 }}>{body.join("\n").trim()}</Text> : null}
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6, marginTop: 4 }}>
          {label("Author")}
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d2 }}>{x.email ? `${x.author} <${x.email}>` : x.author}</Text>
        </View>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          {label("Date")}
          <Text style={{ fontSize: 12, color: palette.d2 }}>{x.date}</Text>
        </View>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          {label("Hash")}
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{x.hash}</Text>
          <IconButton icon="copy" size="sm" title="Copy hash" onPress={() => void copy(x.hash, short(x.hash))} />
        </View>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          {label(x.parents.length > 1 ? "Parents" : "Parent")}
          {x.parents.length ? (
            x.parents.map((p) => (
              <Text accessibilityLabel={`Parent ${short(p)}`} onPress={() => pick(p)} focusVisibleStyle={focusRing()} hoverStyle={{ textDecorationLine: "underline" }} style={{ fontFamily: ds.mono, fontSize: 11, color: palette.ac, cursor: "pointer" }}>
                {short(p)}
              </Text>
            ))
          ) : (
            <Text style={{ fontSize: 12, color: palette.d }}>none (the first commit)</Text>
          )}
        </View>
      </View>
    );
  }

  function range(s?: Span) {
    if (!s || "hash" in s) return null;
    const end = (word: string, h: string) => (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
        <Text style={{ width: 40, flexShrink: 0, fontSize: 12, color: palette.d }}>{word}</Text>
        <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.ac }}>{short(h)}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d2 }}>{rowOf(h)?.commit?.subject ?? ""}</Text>
      </View>
    );
    return (
      <View style={{ flexDirection: "column", gap: 4, padding: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
        {end("From", s.base)}
        {end("To", s.tip)}
        <Text style={{ fontSize: 12, color: palette.d }}>esc clears the comparison.</Text>
      </View>
    );
  }

  function fileList() {
    const f = files();
    if (f === "loading" || !f) return <View style={{ padding: 12 }}><Loading text="Reading its files…" rows={2} /></View>;
    if (!f.ok) return <Empty tone="error" text={f.why} body={f.fix} action={<Button text="Try again" icon="refresh" onPress={() => void open()} />} />;
    if (!f.files.length) return <Empty icon="file" text="No file changed" />;
    return (
      <View style={{ flexDirection: "column", paddingVertical: 4 }}>
        {f.files.map((x) => {
          const at = x.path.lastIndexOf("/");
          return (
            <TreeRow
              label={x.path.slice(at + 1)}
              hint={x.from ? `from ${x.from}` : at < 0 ? undefined : x.path.slice(0, at)}
              depth={0}
              git={{ state: STATE[x.status] ?? "modified", add: x.add ?? undefined, del: x.del ?? undefined }}
              selected={file()?.path === x.path}
              onPress={() => void showFile(x)}
            />
          );
        })}
      </View>
    );
  }

  /** A file's path (a rename's both), and as shown: cut in the middle, the whole as its tooltip (UX C21). */
  function fullPath(f: { from?: string; path: string }) {
    return f.from ? `${f.from} → ${f.path}` : f.path;
  }
  function shownPath(f: { from?: string; path: string }) {
    return f.from ? `${cutMiddle(f.from, 40)} → ${cutMiddle(f.path, 40)}` : cutMiddle(f.path, 60);
  }

  /** The pressed file's change, drawn by nsh's DiffView (as Changes draws it): Unified or Side by side. */
  function diff() {
    const f = file();
    const s = sides();
    if (!f) return <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center", backgroundColor: ds.well }}><Empty icon="diff" text="Press a file to see its change." /></View>;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", backgroundColor: ds.well }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 32, gap: 8, paddingLeft: 12, paddingRight: 8, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Icon name="file" size={14} />
          <Text tooltip={tip(shownPath(f) === fullPath(f) ? undefined : fullPath(f))} style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{shownPath(f)}</Text>
          <Seg
            label="Diff layout"
            options={[
              { value: "unified", icon: "file", label: "Unified" },
              { value: "split", icon: "split", label: "Side by side" },
            ]}
            value={split() ? "split" : "unified"}
            onChange={(v) => layout.pick(v === "split" ? "split" : "unified")}
          />
        </View>
        {!s || s === "loading" ? (
          <View style={{ padding: 12 }}><Loading text="Reading the change…" rows={4} /></View>
        ) : !s.ok ? (
          <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}><Empty tone="error" text={s.why} body={s.fix} /></View>
        ) : (
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
            <DiffView
              style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
              oldValue={s.old}
              newValue={s.new}
              language={f.path.slice(f.path.lastIndexOf("/") + 1)}
              layout={split() ? "split" : "unified"}
              fontFamily={ds.mono}
              fontSize={13}
              lineHeight={18}
            />
          </View>
        )}
      </View>
    );
  }

  /** A commit's menu, where the right click was (under the head, by key); a press anywhere else closes it. */
  function commitMenuBox() {
    const m = menu()!;
    // shortcut: placed where the click was, not flipped at the view's edges; a click near the bottom draws it cut.
    return (
      <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }} onPress={() => menu.set(null)}>
        <MenuList width={230} style={{ position: "absolute", left: Math.max(0, m.x - 4), top: m.y }}>
          {commitMenu(m.hash, selected(), busy()).map((it, i) =>
            it === "rule" ? (
              <MenuRule />
            ) : (
              // The item the arrows are on: the hover's fill (the kit's MenuRow has no focus of its own), as in Changes.
              <View style={{ borderRadius: 4, backgroundColor: i === m.at ? ds.hover : "transparent" }}>
                <MenuRow text={it.text} icon={it.icon} disabled={it.disabled} danger={it.danger} onPress={() => choose(it.id, m.hash)} />
              </View>
            ),
          )}
        </MenuList>
      </View>
    );
  }

  function dialogBox() {
    const d = dialog()!;
    const close = () => dialog.set(null);
    const s = short(d.hash);
    if (d.kind === "branch") {
      const names = () => [...local()];
      const create = () => {
        const why = branchProblem(d.name, names());
        if (why) return dialog.set({ ...d, problem: why });
        close();
        void write({ kind: "branch", name: d.name.trim() }, d.hash, `Branch ${d.name.trim()} made at ${s}.`);
      };
      return (
        <Modal
          title={`Create branch at ${s}`}
          size="sm"
          onClose={close}
          footer={[<Button kind="ghost" text="Cancel" onPress={close} />, <Button kind="primary" icon="branch" text="Create branch" onPress={create} />]}
        >
          <Field label="Branch name" accessibilityLabel="Branch name" value={d.name} placeholder="feature/name" onChange={({ value }: { value: string }) => dialog.set({ ...d, name: value, problem: undefined })} onSubmit={create} />
          {d.problem ? <Text style={{ fontSize: 12, color: palette.er }}>{d.problem}</Text> : <Text style={{ fontSize: 12, color: palette.d }}>It is made at this commit; the checked-out branch stays.</Text>}
        </Modal>
      );
    }
    if (d.kind === "confirm") {
      const go = () => {
        close();
        void write(d.w, d.hash, d.w.kind === "checkout" ? `HEAD is detached at ${s}. Create a branch here to keep new commits.` : `${d.go} done: ${s}.`);
      };
      return (
        <Modal title={d.title} size="sm" onClose={close} footer={[<Button kind="ghost" text="Cancel" onPress={close} />, <Button kind="primary" text={d.go} onPress={go} />]}>
          <Text style={{ color: palette.d2 }}>{d.text}</Text>
        </Modal>
      );
    }
    const steps = resetSteps(d.mode, d.dirty);
    const last = d.step >= steps;
    const go = () => {
      if (!last) return dialog.set({ ...d, step: d.step + 1 });
      close();
      void write({ kind: "reset", mode: d.mode }, d.hash, `${d.branch} reset to ${s} (${d.mode}).`);
    };
    return (
      <Modal
        title={d.step > 1 ? "Delete uncommitted changes?" : `Reset ${d.branch} to ${s}`}
        size="sm"
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button kind={d.mode === "hard" ? "danger" : "primary"} text={d.step > 1 ? `Delete ${d.dirty} and reset` : d.mode === "hard" ? "Reset hard" : `Reset ${d.mode}`} onPress={go} />,
        ]}
      >
        {d.step > 1 ? (
          <Notice kind="er" text={`${d.dirty} file${d.dirty === 1 ? " has" : "s have"} uncommitted changes. A hard reset deletes them and git keeps no copy: they cannot be brought back.`} />
        ) : (
          <View style={{ flexDirection: "column", gap: 12 }}>
            <Toggle options={["Soft", "Mixed", "Hard"]} value={d.mode[0].toUpperCase() + d.mode.slice(1)} onChange={(v) => dialog.set({ ...d, mode: v.toLowerCase() as ResetMode })} />
            {d.mode === "hard" ? (
              <Notice kind="er" text={resetText(d.mode, d.branch, s, d.after, d.dirty)} />
            ) : (
              <Text style={{ color: palette.d2 }}>{resetText(d.mode, d.branch, s, d.after, d.dirty)}</Text>
            )}
          </View>
        )}
      </Modal>
    );
  }
}
