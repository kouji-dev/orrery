// The Git graph tab on the desktop: the checked-out branch and its upstream on top, then the last 200 commits of
// every branch, git's own graph drawn as coloured lane columns (a colour per lane), each commit's refs as badges,
// its subject, author and age. A press (or ↑/↓) selects a commit; its files show under the list. Same reads as
// the terminal's (`./graph`).

import { agents, focused, type Agent } from "@getorrery/app";
import { Badge, Button, cleanup, computed, ds, effect, Empty, Icon, IconButton, keymap, Loading, type Mark, palette, Scroll, signal, StatusMark, Text, type Tint, View } from "@getorrery/app/ui";
import { loadFiles, loadGraph, parseRefs, type Files, type Graph, type RefKind, type Row } from "./graph";


const LANES = [palette.ac, palette.lv, palette.ok, palette.at, palette.ch, palette.er];
const REF_TINT: Record<RefKind, Tint> = { head: "ac", local: "ok", remote: "lv", tag: "at" };
const MARKS = new Set(["M", "A", "D", "R"]);

/** git's graph as spans: each two columns a lane in its colour, a commit's `*` a dot. */
function lanes(graph: string) {
  return (
    <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 13, flexShrink: 0 }}>
      {[...graph].map((ch, i) => (
        <Text style={{ color: LANES[Math.floor(i / 2) % LANES.length], fontWeight: ch === "*" ? "700" : "400" }}>{ch === "*" ? "●" : ch === " " ? " " : ch}</Text>
      ))}
    </Text>
  );
}

export default function DesktopGitGraph() {
  const graph = signal<Graph | undefined>(undefined);
  const selected = signal<string | undefined>(undefined);
  const files = signal<Files | "loading" | undefined>(undefined);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const commits = () => {
    const g = graph();
    return g?.ok ? g.rows.filter((r) => r.commit) : [];
  };
  const local = computed(() => {
    const g = graph();
    return new Set(g?.ok ? g.branches.map((b) => b.name) : []);
  });

  const load = async () => {
    const c = cwd();
    if (c) graph.set(await loadGraph(c));
  };
  const pick = async (hash: string) => {
    const c = cwd();
    if (!c) return;
    selected.set(hash);
    files.set("loading");
    const f = await loadFiles(c, hash);
    if (selected() === hash) files.set(f);
  };
  const step = (d: number) => {
    const list = commits();
    if (!list.length) return;
    const i = list.findIndex((r) => r.commit!.hash === selected());
    const next = list[Math.max(0, Math.min(list.length - 1, i < 0 ? 0 : i + d))];
    void pick(next.commit!.hash);
  };

  effect(() => {
    cwd();
    selected.set(undefined);
    files.set(undefined);
    void load();
  });
  cleanup(
    keymap.bind(
      {
        r: () => void load(),
        up: () => step(-1),
        down: () => step(1),
        escape: () => {
          selected.set(undefined);
          files.set(undefined);
        },
      },
      { when: "notEditing" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      {head()}
      <Scroll style={{ flexGrow: 2, flexBasis: 0 }}>{body()}</Scroll>
      {selected() ? detail() : null}
    </View>
  );

  /** The checked-out branch, its upstream and how far apart; the branch count; refresh. */
  function head() {
    const g = graph();
    const cur = g?.ok ? g.branches.find((b) => b.current) : undefined;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
        <Icon name="branch" size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.d2 }}>{cur?.name ?? (g?.ok ? "detached HEAD" : "Git graph")}</Text>
        {cur ? (
          <Text style={{ numberOfLines: 1, flexShrink: 1000, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>
            {cur.upstream ? `${cur.upstream}${cur.track ? ` · ${cur.track}` : ""}` : "no upstream"}
          </Text>
        ) : null}
        <View style={{ flexGrow: 1 }} />
        {g?.ok ? <Text style={{ fontSize: 12, color: palette.dd }}>{`${g.branches.length} ${g.branches.length === 1 ? "branch" : "branches"}`}</Text> : null}
        <IconButton icon="refresh" size={24} title="Read again (r)" onPress={() => void load()} />
      </View>
    );
  }

  function body() {
    if (!cwd()) return <Empty icon="graph" text="No agent open" body="Open an agent in a git repository to see its history." />;
    const g = graph();
    if (!g) return <View style={{ padding: 12 }}><Loading text="Reading the history…" rows={4} /></View>;
    if (!g.ok) return <Empty icon="warning" text={g.why} body={g.fix} action={<Button text="Read again" icon="refresh" onPress={() => void load()} />} />;
    if (!g.rows.length) return <Empty icon="commit" text="No commits yet" body="Make a first commit, then press r." />;
    return (
      <View style={{ flexDirection: "column", paddingVertical: 4 }}>
        <Each of={g.rows} key="index">
          {(r: () => Row) => (r().commit ? commit(r()) : between(r()))}
        </Each>
      </View>
    );
  }

  /** Only lane lines between two commits (`|\`, `|/`): half a row, so the lanes read as joined. */
  function between(r: Row) {
    return <View style={{ flexDirection: "row", height: 14, overflow: "hidden", paddingLeft: 12 }}>{lanes(r.graph)}</View>;
  }

  function commit(r: Row) {
    const c = r.commit!;
    const sel = selected() === c.hash;
    return (
      <View
        onPress={() => void pick(c.hash)}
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
        <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{c.hash}</Text>
        {parseRefs(c.refs, local()).map((ref) => (
          <Badge text={ref.kind === "tag" ? `# ${ref.name}` : ref.name} tint={REF_TINT[ref.kind]} panel />
        ))}
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 40, color: sel ? palette.ink : palette.d2 }}>{c.subject.replace(/ /g, " ")}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1000, maxWidth: 120, fontSize: 12, color: palette.d }}>{c.author}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 12, color: palette.dd }}>{c.age.replace(/ ago$/, "")}</Text>
      </View>
    );
  }

  /** The selected commit's files, under the list. */
  function detail() {
    const f = files();
    const c = commits().find((r) => r.commit!.hash === selected())?.commit;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column", minHeight: 120, borderTopWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 8, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
          <Icon name="commit" size={14} color={palette.ac} />
          <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{selected()!}</Text>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: palette.ink }}>{c?.subject ?? ""}</Text>
          {f && f !== "loading" && f.ok ? <Text style={{ fontSize: 12, color: palette.dd }}>{`${f.files.length} ${f.files.length === 1 ? "file" : "files"}`}</Text> : null}
          <IconButton icon="close" size={22} title="Close (escape)" onPress={() => selected.set(undefined)} />
        </View>
        <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
          {f === "loading" || !f ? (
            <View style={{ padding: 12 }}><Loading text="Reading its files…" rows={2} /></View>
          ) : !f.ok ? (
            <View style={{ padding: 12, gap: 4 }}>
              <Text style={{ color: palette.er }}>{f.why}</Text>
              <Text style={{ color: palette.d }}>{f.fix}</Text>
            </View>
          ) : f.files.length === 0 ? (
            <Text style={{ padding: 12, color: palette.d }}>No file changed (a merge shows none).</Text>
          ) : (
            <View style={{ flexDirection: "column", paddingVertical: 4 }}>
              {f.files.map((x) => (
                <View style={{ flexDirection: "row", alignItems: "center", height: 24, gap: 8, paddingHorizontal: 12 }}>
                  <StatusMark mark={(MARKS.has(x.status) ? x.status : "M") as Mark} />
                  <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{x.path}</Text>
                </View>
              ))}
            </View>
          )}
        </Scroll>
      </View>
    );
  }
}
