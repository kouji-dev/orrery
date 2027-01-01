// The Search tab: a text in every file of the agent's folder, with ripgrep or else git grep. Type and press enter;
// / types a new search, ↑/↓ moves through the matches (grouped by file), enter opens one, r runs the search again,
// esc stops one that runs. alt+c, alt+w, alt+r: case, whole word, regular expression. i and x type the globs of the
// files to include and leave out; shift+r types the replacement, then s replaces on the selected line, f in its
// file, shift+a in every file (asks first, with the count).

import { followed, notify } from "@getorrery/app";
import { cleanup, computed, desktop, effect, Input, keymap, Modal, Muted, signal, Scroll, Text, untracked, View } from "@getorrery/app/ui";
import DesktopSearch from "./desktop";
import { registerActions } from "./actions";
import { byFile, cannotReplace, countHits, leftText, MAX, openMatch, replaceAll, replaceInFile, replaceQuestion, search, type Found, type Options } from "./search";

type Typing = "query" | "by" | "include" | "exclude" | null;

export default function Search() {
  registerActions(); // before the desktop branch: an agent's commands are the same in both drawings
  if (desktop) return <DesktopSearch />;
  const query = signal("");
  const by = signal("");
  const opts = signal<Options>({});
  const typing = signal<Typing>("query");
  const found = signal<Found | "searching" | "stopped" | undefined>(undefined);
  const selected = signal(0);
  const said = signal("");
  const confirming = signal(false);
  const cwd = computed(() => followed()?.cwd);
  const place = computed(() => `${followed()?.machine}\n${cwd()}`);
  /** What was found, with where. */
  const shown = () => {
    const f = found();
    return f && typeof f === "object" && f.ok ? f : undefined;
  };
  /** In the order drawn: grouped by file. */
  const matches = () => byFile(shown()?.matches ?? []).flatMap((g) => g.matches);
  let gen = 0;

  const go = async () => {
    const c = cwd();
    const q = query();
    if (!c || !q.trim()) return;
    const g = ++gen;
    typing.set(null);
    found.set("searching");
    selected.set(0);
    said.set("");
    const f = await search(c, q, opts());
    if (g === gen) found.set(f);
  };
  const stop = () => {
    if (untracked(confirming)) return confirming.set(false);
    if (untracked(found) === "searching") {
      gen++;
      return found.set("stopped");
    }
    typing.set(null);
  };
  const flip = (k: "caseSensitive" | "wholeWord" | "regex") => {
    opts.update((o) => ({ ...o, [k]: !o[k] }));
    if (query().trim()) void go();
  };
  const replaceHere = async (whole: boolean) => {
    const f = shown();
    const m = matches()[selected()];
    if (!f || !m) return;
    const r = await replaceInFile(f, whole ? matches().filter((x) => x.path === m.path) : [m], query(), opts(), by());
    if (r.ok) notify(`Replaced ${r.count} in ${m.path}`);
    again(f, r.ok ? "" : `${m.path}: ${r.why} ${r.fix}`);
  };
  /** After a replace in `f`: search again and show what was left; with another session in front, only say it. */
  const again = (f: Found, left: string) => {
    if (untracked(shown) !== f) return left ? notify(left) : undefined;
    void go(); // it clears what was said
    said.set(left);
  };
  const askEvery = async () => {
    const f = shown();
    if (!f?.matches.length) return;
    const no = await cannotReplace(f, f.matches[0].path);
    if (untracked(shown) !== f) return;
    said.set(no ?? "");
    if (!no) confirming.set(true);
  };
  const replaceEvery = async () => {
    const f = shown();
    confirming.set(false);
    if (!f) return;
    const r = await replaceAll(f, f.matches, query(), opts(), by());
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
      said.set("");
    });
  });
  cleanup(
    keymap.bind(
      {
        "/": () => typing.set("query"),
        "shift+r": () => typing.set("by"),
        i: () => typing.set("include"),
        x: () => typing.set("exclude"),
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(matches().length - 1, i + 1)),
        enter: () => {
          const f = shown();
          const m = matches()[selected()];
          if (f && m) void openMatch(f.cwd, m).then((why) => said.set(why ?? ""));
        },
        r: () => void go(),
        s: () => void replaceHere(false),
        f: () => void replaceHere(true),
        "shift+a": () => void askEvery(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind({ escape: stop, "alt+c": () => flip("caseSensitive"), "alt+w": () => flip("wholeWord"), "alt+r": () => flip("regex") }, { when: "always" }));
  effect(() => {
    if (confirming()) cleanup(keymap.bind("y", () => void replaceEvery(), { when: "always" }));
  });

  const line = (label: string, kind: Exclude<Typing, null>, value: () => string, set: (v: string) => void, placeholder: string) =>
    typing() === kind ? (
      <View style={{ flexDirection: "row" }}>
        <Muted>{`${label} `}</Muted>
        <Input value={value()} onChange={({ value: v }: { value: string }) => set(v)} onSubmit={go} placeholder={placeholder} autoFocus style={{ flexGrow: 1 }} />
      </View>
    ) : value() || kind === "query" ? (
      <Text numberOfLines={1}>{`${label} ${value()}`}</Text>
    ) : null;
  const flags = () => {
    const o = opts();
    return [o.caseSensitive ? "Aa" : "", o.wholeWord ? "word" : "", o.regex ? ".*" : ""].filter(Boolean).join(" ");
  };

  return (
    <View style={{ flexGrow: 1, flexDirection: "column" }}>
      {line("Find:   ", "query", query, (v) => query.set(v), "Text to find")}
      {line("Replace:", "by", by, (v) => by.set(v), opts().regex ? "Replacement ($1 for a group)" : "Replacement")}
      {line("Include:", "include", () => opts().include ?? "", (v) => opts.update((o) => ({ ...o, include: v })), "*.ts, src/**")}
      {line("Exclude:", "exclude", () => opts().exclude ?? "", (v) => opts.update((o) => ({ ...o, exclude: v })), "*.test.ts, dist")}
      {flags() ? <Muted>{`options: ${flags()}`}</Muted> : null}
      {said() ? <Text>{`✗ ${said()}`}</Text> : null}
      {confirming() ? (
        <Modal title="Replace all" width={60} onClose={() => confirming.set(false)}>
          <Text>{replaceQuestion(matches(), query(), opts(), by())}</Text>
          <Muted>y replace · esc cancel</Muted>
        </Modal>
      ) : null}
      <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>
      <Muted numberOfLines={1}>/ find · i include · x exclude · ⇧r replace with · s line · f file · ⇧a all · enter open · r again · esc stop</Muted>
    </View>
  );

  function body() {
    if (!cwd()) return <Text>Open an agent to search its folder.</Text>;
    const f = found();
    if (!f) return <Text>Type a text and press enter.</Text>;
    if (f === "searching") return <Text>Searching… esc stops.</Text>;
    if (f === "stopped") return <Text>Stopped. Press r to search again.</Text>;
    if (!f.ok)
      return (
        <View>
          <Text>{f.why}</Text>
          <Text>{f.fix}</Text>
        </View>
      );
    if (f.matches.length === 0) return <Text>{`No match (${f.tool}).`}</Text>;
    const groups = byFile(f.matches);
    const hits = countHits(f.matches, query(), opts());
    let i = 0;
    return (
      <View style={{ flexDirection: "column" }}>
        <Text>{`${hits || f.matches.length}${f.capped ? `+ (the first ${MAX} lines)` : ""} matches in ${groups.length} files · ${f.tool}`}</Text>
        {groups.map((g) => (
          <View style={{ flexDirection: "column" }}>
            <Text style={{ fontWeight: "700" }}>{`${g.path} (${g.matches.length})`}</Text>
            {g.matches.map((m) => {
              const at = i++;
              return <Text numberOfLines={1}>{`${at === selected() ? "›" : " "} ${String(m.line).padStart(5)}  ${m.text}`}</Text>;
            })}
          </View>
        ))}
      </View>
    );
  }
}
