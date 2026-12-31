// The Editor tab: one file of the agent's folder, edited in nsh's Editor (highlighted from the file's name) and
// saved with ctrl+s. ctrl+o opens another (typed, inside the agent's folder unless absolute). A save never
// overwrites a change made on disk since the file was read without asking (ctrl+s again), and keeps the line ends it was
// read with; a file that changes on disk while nothing is edited reads again by itself. After each read and save, the
// language server's diagnostics show under the editor and are marked in it (this extension's own process, decision 0149).
//
// The language server (`./intel`): ctrl+k then i shows the hover at the caret, f12 (or a Mod-click) goes to the
// definition, shift+f12 lists the references, ctrl+shift+o the file's outline (by kind, with a filter), ctrl+t
// searches the project's symbols. A place in this file moves the caret; one in another file opens in Files at its
// line. The header names the server and says when it is starting or indexing. On the desktop: `./desktop`.
//
// A reload of the view (dark/light, a new version) keeps the unsaved text and the caret: the one that goes hands them to
// the next (`draft`). The app is told the file's name while it is unsaved (`unsaved`), and asks before it quits.
//
// Limits:
// - The check before a save and its write are two calls: a change that lands between them is overwritten. A second
//   ctrl+s after a conflict overwrites it too, and no copy is kept: there is no local history here.
// - A file with mixed line ends is saved with CRLF throughout.
// - A reload starts the undo history again. A view that hung or an app that crashed hands nothing over.
// - The server reads the file as saved: hover, definition and references after unsaved edits above the caret
//   point at the saved lines.
// - A file over 2 MB: nothing is asked, and the lines say so.
// - On a remote machine the server runs on that machine's node: it must be installed there.

import { agents, focused, notify, setShared, shared, watch, type Agent, type Unwatch } from "@getorrery/app";
import { Application } from "nsh/desktop";
import { batch, cleanup, clamp, computed, CW, desktop, Editor, effect, Input, keymap, Muted, Row, Section, signal, Text, untracked, View } from "@getorrery/app/ui";
import EditorDesktop from "./desktop";
import { baseName, hoverLines, isModified, LARGE, marks, openFile, resolvePath, saveFile, toDisk, type Caret, type Problem } from "./editor";
import { intel } from "./intel";

/** The unsaved text on its way through a reload of this view, under `draft` of the extension's shared values. */
interface Draft {
  path: string;
  base: string;
  text: string;
  caret?: Caret;
}

export default function EditorTab() {
  const path = signal<string | undefined>(undefined);
  const typed = signal("");
  const asking = signal(true);
  const text = signal("");
  // What the file held when read or saved: the edit is unsaved while `text` differs.
  const base = signal<string | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  /** A second ctrl+s overwrites (after a conflict); a second ctrl+o drops the edit. */
  const confirm = signal<"overwrite" | "drop" | undefined>(undefined);
  const caret = signal<Caret | undefined>(undefined);
  let ed: any;

  let last: Agent | undefined;
  const agent = () => (last = focused() ?? last ?? agents()[0]);
  const dirty = computed(() => base() !== undefined && isModified(text(), base()!));
  /** The last save, done or not. One at a time, and a read waits for it: it would bring the old text back. */
  let saving: Promise<void> = Promise.resolve();
  /** What a save under way writes. */
  let writing: string | undefined;
  /** The file's name while it is unsaved. */
  const unsaved = computed(() => (dirty() ? baseName(path()!) : ""));
  effect(() => {
    const name = unsaved();
    untracked(() => setShared("unsaved", name ? [name] : []));
  });

  const ls = intel({
    path,
    root: () => agent()?.cwd ?? "",
    large: () => (base() ?? "").length > LARGE,
    caret,
    goto: (c) => {
      ed?.setSelections([{ anchor: c, head: c }]);
      ed?.focus?.();
    },
    listKeys: !desktop,
  });

  const load = async (p: string) => {
    await saving;
    const r = await openFile(p);
    if (path() !== p) return;
    // The disk holds what is typed (a save's own change): the Editor keeps its caret.
    if (r.ok && base() !== undefined && r.text === toDisk(text(), base()!)) {
      confirm.set(undefined);
      problem.set(undefined);
      return base.set(r.text);
    }
    if (dirty()) return; // an unsaved edit is never replaced; the save asks instead
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    // Together: between the two the text would count as unsaved.
    batch(() => {
      base.set(r.text);
      text.set(r.text);
    });
    void ls.check(p);
  };

  // On its way out: a `cleanup` is not called then.
  Application.on("quit", () =>
    untracked(() => {
      // Typed on since a save under way: that save is this view's own, not a change the next one asks about.
      const b = writing !== undefined && isModified(text(), writing) ? writing : base()!;
      if (dirty()) setShared("draft", { path: path()!, base: b, text: text(), caret: caret() } satisfies Draft);
    }),
  );
  /** The file whose text came back: shown as it was, not read. */
  let back: string | undefined;
  effect(() => {
    const d = shared<Draft | null>("draft");
    if (!d) return;
    untracked(() => {
      back = d.path;
      batch(() => {
        base.set(d.base);
        text.set(d.text);
        path.set(d.path);
        asking.set(false);
      });
      setShared("draft", null);
    });
    const c = d.caret;
    // Once the Editor is laid out, as a focus is.
    if (c) for (const ms of [50, 200]) setTimeout(() => ed?.setSelections([{ anchor: c, head: c }]), ms);
  });

  effect(() => {
    const p = path();
    if (!p) return;
    if (back === p) untracked(() => void ls.check(p));
    else {
      base.set(undefined);
      void load(p);
    }
    back = undefined;
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(p, () => void load(p)).then((r) => {
      if (!r.ok) return;
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  const openTyped = () => {
    const a = agent();
    if (!typed().trim()) return;
    path.set(resolvePath(a?.cwd ?? "", typed()));
    asking.set(false);
    confirm.set(undefined);
  };

  const save = () => {
    const p = path();
    // As the notice stood at the press: one pressed before a conflict showed does not answer it.
    const overwrite = confirm() === "overwrite";
    saving = saving.then(() => saveNow(p, overwrite));
  };

  const saveNow = async (p: string | undefined, overwrite: boolean) => {
    const b = base();
    if (!p || p !== path() || b === undefined) return;
    const disk = toDisk(text(), b);
    writing = disk;
    const r = await saveFile(p, disk, b, overwrite);
    writing = undefined;
    // Another file was opened meanwhile (or this one again): the text and the notices up are not this save's.
    if (path() !== p || base() !== b) return notify(r.ok ? `Saved ${baseName(p)}` : `${baseName(p)} was not saved: ${r.conflict ? "it changed on disk since it was read." : `${r.why} ${r.fix}`}`);
    confirm.set(undefined);
    if (r.ok) {
      base.set(disk);
      problem.set(undefined);
      void ls.check(p);
      return notify(`Saved ${baseName(p)}`);
    }
    if (r.conflict) {
      confirm.set("overwrite");
      return problem.set({ why: "The file changed on disk since it was read.", fix: "ctrl+s again overwrites it; ctrl+o reopens it and drops your edit." });
    }
    problem.set(r);
  };

  const reopen = () => {
    if (dirty() && confirm() !== "drop") {
      confirm.set("drop");
      return problem.set({ why: "Unsaved changes.", fix: "ctrl+s saves them; ctrl+o again drops them." });
    }
    confirm.set(undefined);
    problem.set(undefined);
    typed.set("");
    asking.set(true);
  };

  cleanup(
    keymap.bind(
      {
        "ctrl+s": save,
        "ctrl+o": reopen,
        escape: () => {
          if (ls.close()) return void ed?.focus?.();
          if (path()) asking.set(false);
        },
        ...ls.bindings,
      },
      { when: "always" },
    ),
  );

  /** The Editor, the same in both drawings. */
  const editor = (p: string, style?: Record<string, unknown>) => (
    <Editor
      ref={(r: any) => (ed = r)}
      style={{ flexGrow: 1, ...style }}
      accessibilityLabel={`Text of ${baseName(p)}`}
      value={text()}
      language={baseName(p)}
      onChange={({ value }: { value: string }) => text.set(value)}
      onSelectionChange={({ selections }: { selections?: { head: Caret }[] }) => caret.set(selections?.at(-1)?.head)}
      // f12 and a Mod-click; a Mod-hover (`hover`) would ask the server at every word the pointer crosses.
      onDefinitionRequest={({ event }: { event: { trigger: string; position: Caret } }) => event.trigger !== "hover" && void ls.definition(event.position)}
      diagnostics={marks(ls.diagnostics())}
      autoFocus
    />
  );

  if (desktop)
    return (
      <EditorDesktop
        agent={agent}
        path={path}
        typed={typed}
        asking={asking}
        base={base}
        problem={problem}
        dirty={dirty}
        caret={caret}
        openTyped={openTyped}
        save={save}
        reopen={reopen}
        editor={editor}
        ls={ls}
      />
    );

  // Made once per change: nsh runs a child expression twice and mounts one result, and the Editor's ref must be the
  // mounted one's.
  const view = computed(body);
  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{view()}</View>;

  function body() {
    if (asking() || !path()) {
      const a = agent();
      return (
        <View>
          <Text>{a ? `Open a file in ${a.cwd}` : "Open a file (an absolute path; no agent is open)"}</Text>
          <Input value={typed()} onChange={({ value }: { value: string }) => typed.set(value)} onSubmit={openTyped} placeholder="src/main.ts" autoFocus />
          <Text>enter open · escape back</Text>
        </View>
      );
    }
    const p = path()!;
    const issue = problem() ? <Text>{`✗ ${problem()!.why} ${problem()!.fix}`}</Text> : null;
    if (base() === undefined) return problem() ? issue : <Text>{`Reading ${baseName(p)}…`}</Text>;
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <Text>{`${baseName(p)} · ${dirty() ? "● modified" : "saved"}${ls.statusLine() ? ` · ${ls.statusLine()}` : ""}`}</Text>
        <View style={{ flexGrow: 1, flexDirection: "row" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>{editor(p)}</View>
          {ls.side() ? sideList() : null}
        </View>
        {ls.hover() !== undefined ? hoverCard() : null}
        {ls.note() ? <Text>{ls.note()}</Text> : null}
        {issue}
        <Text>{ls.said() ?? "Asking the language server…"}</Text>
        <Text numberOfLines={1} style={clamp(1)}>
          ctrl+s save · ctrl+o open another · ctrl+k i hover · f12 definition · shift+f12 references · ctrl+shift+o outline · ctrl+t symbols
        </Text>
      </View>
    );
  }

  function hoverCard() {
    return (
      <Section title="Hover" right={<Muted>esc close </Muted>}>
        <Text>{hoverLines(ls.hover()!, 8)}</Text>
      </Section>
    );
  }

  /** The open list beside the text: its field (the outline's filter, the project search), then its rows. */
  function sideList() {
    const s = ls.side()!;
    const title = s === "outline" ? "Outline" : s === "references" ? "References" : "Symbols";
    return (
      <View style={{ width: 36 * CW, flexDirection: "column" }}>
        <Section title={title} right={<Muted>esc </Muted>}>
          {s === "references" ? null : (
            <Input value={ls.query()} onChange={({ value }: { value: string }) => ls.type(value)} placeholder={s === "outline" ? "filter" : "a name"} autoFocus />
          )}
        </Section>
        {ls.listState() ? (
          <Text>{ls.listState()}</Text>
        ) : (
          ls.entries().map((e, i) => (
            <View style={{ flexDirection: "column" }}>
              {e.group ? <Muted>{` ${e.group}`}</Muted> : null}
              <Row text={e.text} note={e.note} selected={i === ls.selected()} onPress={() => ls.pick(i)} />
            </View>
          ))
        )}
        <Muted numberOfLines={1} style={clamp(1)}>↑↓ move · enter go</Muted>
      </View>
    );
  }
}
