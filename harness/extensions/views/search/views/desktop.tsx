// The Search tab on the desktop (the board's Find in files): the field and its three options, the replace field
// behind the ▸, the globs of the files to include and leave out, then the matches grouped by file, each line with
// its number and the found text marked. A press on a line opens it in Files at that line; ↑/↓ move, enter opens,
// r runs the search again, esc stops one that runs. With replace open each line and each file has its Replace;
// Replace all asks first, with the count. Same search as the terminal's (`./search`).

import { followed, notify, sessionLabel } from "@getorrery/app";
import { Button, Chip, cleanup, computed, cutMiddle, ds, effect, Empty, Field, focusRing, Icon, IconButton, keymap, Loading, Modal, Muted, Notice, palette, Scroll, signal, Text, tip, untracked, View, ViewBar } from "@getorrery/app/ui";
import { byFile, cannotReplace, countHits, FILE_ROW, leftText, LINE_ROW, MAX, openMatch, replaceAll, replaceInFile, replaceQuestion, rowTop, search, segments, type Found, type Match, type Options } from "./search";

const name = (p: string) => p.slice(Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")) + 1);
const dir = (p: string) => p.slice(0, Math.max(0, p.length - name(p).length - 1));

export default function DesktopSearch() {
  const query = signal("");
  const opts = signal<Options>({});
  const found = signal<Found | "searching" | "stopped" | undefined>(undefined);
  const selected = signal(0);
  const why = signal("");
  const replacing = signal(false);
  const by = signal("");
  /** Replace all is asked about. */
  const confirming = signal(false);
  const busy = signal(false);
  const cwd = computed(() => followed()?.cwd);
  const place = computed(() => `${followed()?.machine}\n${cwd()}`);
  /** What was found, with where. */
  const shown = () => {
    const f = found();
    return f && typeof f === "object" && f.ok ? f : undefined;
  };
  const matches = () => shown()?.matches ?? [];
  /** Bumped by every search and by stop: an answer for an older one is dropped. */
  let gen = 0;

  const go = async () => {
    const c = cwd();
    const q = query();
    if (!c || !q.trim()) return;
    const g = ++gen;
    found.set("searching");
    selected.set(0);
    why.set("");
    const f = await search(c, q, opts());
    if (g === gen) found.set(f);
  };
  const stop = () => {
    if (untracked(found) !== "searching") return;
    gen++;
    found.set("stopped");
  };
  const set = (o: Partial<Options>, again = true) => {
    opts.update((x) => ({ ...x, ...o }));
    if (again && query().trim()) void go();
  };
  const flip = (k: "caseSensitive" | "wholeWord" | "regex") => set({ [k]: !opts()[k] });
  const open = async (m: Match) => {
    const f = shown();
    if (f) why.set((await openMatch(f.cwd, m)) ?? "");
  };

  /** Replace on the matches given (one line, or a file's), then search again. */
  const replaceSome = async (ms: Match[]) => {
    const f = shown();
    if (!f || busy()) return;
    busy.set(true);
    const path = ms[0].path;
    const r = await replaceInFile(f, ms, query(), opts(), by());
    busy.set(false);
    if (r.ok) notify(r.count ? `Replaced ${r.count} in ${name(path)}` : `${name(path)}: nothing left to replace`);
    again(f, r.ok ? "" : `${path}: ${r.why} ${r.fix}`);
  };
  /** After a replace in `f`: search again and show what was left; with another session in front, only say it. */
  const again = (f: Found, left: string) => {
    if (untracked(shown) !== f) return left ? notify(left) : undefined;
    void go(); // it clears what was said
    why.set(left);
  };
  const askEvery = async () => {
    const f = shown();
    if (!f?.matches.length || busy()) return;
    busy.set(true);
    const no = await cannotReplace(f, f.matches[0].path);
    busy.set(false);
    if (untracked(shown) !== f) return;
    why.set(no ?? "");
    if (!no) confirming.set(true);
  };
  const replaceEvery = async () => {
    const f = shown();
    confirming.set(false);
    if (!f || busy()) return;
    busy.set(true);
    const r = await replaceAll(f, f.matches, query(), opts(), by());
    busy.set(false);
    notify(`Replaced ${r.count} in ${r.files} ${r.files === 1 ? "file" : "files"}`);
    again(f, leftText(r.left));
  };

  effect(() => {
    // Another folder or machine: what was found, and a search still running, are not its.
    place();
    untracked(() => {
      gen++;
      found.set(undefined);
      confirming.set(false);
      why.set("");
    });
  });
  cleanup(
    keymap.bind(
      {
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(matches().length - 1, i + 1)),
        enter: () => {
          const m = matches()[selected()];
          if (m) void open(m);
        },
        r: () => void go(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", stop, { when: "always" }));

  // The selected line kept in view as the keys move it: the rows' heights are fixed, so its place is known.
  let sv: any;
  const view = { y: 0, size: 0 };
  effect(() => {
    const top = rowTop(matches(), selected());
    if (!sv || !view.size || top < 0) return;
    if (top < view.y) sv.scrollTo({ y: Math.max(0, top - FILE_ROW), animated: false });
    else if (top + LINE_ROW > view.y + view.size) sv.scrollTo({ y: top + LINE_ROW - view.size, animated: false });
  });

  const field = (value: () => string, onChange: (v: string) => void, placeholder: string, onSubmit = go) => (
    <Field
      value={value()}
      onChange={({ value: v }: { value: string }) => onChange(v)}
      onSubmit={onSubmit}
      submitBehavior="submit"
      placeholder={placeholder}
      accessibilityLabel={placeholder}
    />
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "column", gap: 6, padding: 10, borderBottomWidth: 1, borderColor: ds.hair }}>
        {cwd() ? <Muted numberOfLines={1} style={{ fontSize: 12, paddingLeft: 30 }}>{`In ${sessionLabel()}`}</Muted> : null}
        <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 }}>
          <IconButton icon={replacing() ? "chevron-down" : "chevron-right"} size="sm" title="Replace" active={replacing()} onPress={() => replacing.update((v) => !v)} />
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 140 }}>
            <Field
              value={query()}
              onChange={({ value }: { value: string }) => query.set(value)}
              onSubmit={go}
              submitBehavior="submit"
              placeholder="Search in files…"
              accessibilityLabel="Search in files"
              autoFocus
            />
          </View>
          <View style={{ flexDirection: "row", gap: 4 }}>
            <Chip text="Aa" on={!!opts().caseSensitive} onPress={() => flip("caseSensitive")} />
            <Chip text="W" on={!!opts().wholeWord} onPress={() => flip("wholeWord")} />
            <Chip text=".*" on={!!opts().regex} onPress={() => flip("regex")} />
          </View>
        </View>
        {replacing() ? (
          <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6, paddingLeft: 30 }}>
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 140 }}>{field(by, (v) => by.set(v), opts().regex ? "Replace with ($1 for a group)…" : "Replace with…", async () => {})}</View>
            <Button text="Replace all" size="sm" disabled={!matches().length || busy()} onPress={() => void askEvery()} />
          </View>
        ) : null}
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6, paddingLeft: 30 }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 120 }}>{field(() => opts().include ?? "", (v) => set({ include: v }, false), "Files to include (*.ts, src/**)")}</View>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 120 }}>{field(() => opts().exclude ?? "", (v) => set({ exclude: v }, false), "Files to leave out")}</View>
        </View>
      </View>
      {status()}
      {why() ? <View style={{ padding: 8 }}><Notice kind="er" text={why()} /></View> : null}
      <Scroll
        style={{ flexGrow: 1, flexBasis: 0 }}
        ref={(r: any) => void r?.measure?.().then(() => (sv = r), () => {})}
        onLayout={(e: { bounds?: { size?: { height: number } } }) => (view.size = e?.bounds?.size?.height ?? view.size)}
        onScroll={(e: { offset?: { y: number } }) => (view.y = e?.offset?.y ?? view.y)}
      >
        {body()}
      </Scroll>
      {confirming() ? (
        <Modal
          title="Replace all"
          size="sm"
          onClose={() => confirming.set(false)}
          footer={[<Button text="Cancel" onPress={() => confirming.set(false)} />, <Button text="Replace all" kind="danger" onPress={() => void replaceEvery()} />]}
        >
          <Text style={{ color: palette.ink }}>{replaceQuestion(matches(), query(), opts(), by())}</Text>
          <Text style={{ color: palette.d2 }}>Each file is kept in its Local history first. One that changed since the search is left alone.</Text>
        </Modal>
      ) : null}
    </View>
  );

  /** The line under the field: what was found, or that it is looking. */
  function status() {
    const f = found();
    if (f === "searching")
      return (
        <ViewBar>
          <Text style={{ flexGrow: 1, fontSize: 12, color: palette.d }}>Searching…</Text>
          <Button text="Stop" icon="stop" size="sm" onPress={stop} />
        </ViewBar>
      );
    if (!f || typeof f !== "object" || !f.ok || f.matches.length === 0) return null;
    const files = byFile(f.matches).length;
    const hits = countHits(f.matches, query(), opts());
    return (
      <ViewBar>
        <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontSize: 12, color: palette.d }}>
          {`${hits || f.matches.length}${f.capped ? `+ (the first ${MAX} lines)` : ""} ${hits === 1 ? "match" : "matches"} in ${files} ${files === 1 ? "file" : "files"}`}
        </Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{f.tool}</Text>
      </ViewBar>
    );
  }

  function body() {
    if (!cwd()) return <Empty icon="search" text="No session open" />;
    const f = found();
    if (!f) return <Empty icon="search" text="Search in files" />;
    if (f === "searching") return <View style={{ padding: 12 }}><Loading rows={4} /></View>;
    if (f === "stopped") return <Empty icon="stop" text="Stopped" />;
    if (!f.ok) return <Empty tone="error" text={f.why} body={f.fix} action={<Button text="Try again" icon="refresh" onPress={() => void go()} />} />;
    if (f.matches.length === 0) return <Empty icon="search" text={`No match for “${query()}”`} />;
    const index = new Map(f.matches.map((m, i) => [m, i]));
    const o = opts();
    const q = query();
    return (
      <View style={{ flexDirection: "column", paddingBottom: 8 }}>
        {byFile(f.matches).map((g) => (
          <View style={{ flexDirection: "column" }}>
            <View style={{ flexDirection: "row", alignItems: "center", height: FILE_ROW, gap: 6, paddingHorizontal: 12, backgroundColor: ds.panel }}>
              <Icon name="file" size={14} />
              <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: "70%", color: palette.ink }}>{name(g.path)}</Text>
              <Text tooltip={tip(cutMiddle(dir(g.path), 48) === dir(g.path) ? undefined : g.path)} style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontSize: 12, color: palette.d }}>{cutMiddle(dir(g.path), 48)}</Text>
              {replacing() ? <IconButton icon="check" size="sm" title="Replace in this file" onPress={() => void replaceSome(g.matches)} /> : null}
              <Text style={{ fontSize: 12, color: palette.d }}>{String(g.matches.length)}</Text>
            </View>
            {g.matches.map((m) => {
              const i = index.get(m) ?? 0;
              return (
                <View
                  onPress={() => {
                    selected.set(i);
                    void open(m);
                  }}
                  focusVisibleStyle={focusRing()}
                  hoverStyle={{ backgroundColor: palette.chip }}
                  style={{
                    flexDirection: "row",
                    alignItems: "center",
                    height: LINE_ROW,
                    gap: 10,
                    paddingLeft: 12,
                    paddingRight: 12,
                    borderLeftWidth: 2,
                    borderLeftColor: selected() === i ? palette.pri : "transparent",
                    backgroundColor: selected() === i ? palette.sel : "transparent",
                    cursor: "pointer",
                  }}
                >
                  <Text style={{ width: 36, flexShrink: 0, textAlign: "right", fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(m.line)}</Text>
                  <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>
                    {segments(m.text, q, o).map((s) =>
                      s.hit ? (
                        replacing() ? (
                          <Text>
                            <Text style={{ backgroundColor: palette.bgEr, color: palette.d, textDecorationLine: "line-through" }}>{s.t}</Text>
                            <Text style={{ backgroundColor: palette.bgOk, color: palette.ink }}>{by()}</Text>
                          </Text>
                        ) : (
                          <Text style={{ backgroundColor: palette.bgAc, color: palette.ink }}>{s.t}</Text>
                        )
                      ) : (
                        <Text>{s.t}</Text>
                      ),
                    )}
                  </Text>
                  {replacing() ? <IconButton icon="check" size="sm" title="Replace on this line" onPress={() => void replaceSome([m])} /> : null}
                </View>
              );
            })}
          </View>
        ))}
      </View>
    );
  }
}
