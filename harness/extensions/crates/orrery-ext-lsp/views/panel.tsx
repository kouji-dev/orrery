// The Editor tab: one file of the agent's folder, edited in nsh's Editor (highlighted from the file's name) and
// saved with ctrl+s. ctrl+o opens another (typed, inside the agent's folder unless absolute). A save never
// overwrites a change made on disk since the file was read without asking (ctrl+s again); a file that changes on
// disk while nothing is edited reads again by itself. After each read and save, the language server's
// diagnostics show under the editor and are marked in it (this extension's own process, decision 0149).
//
// The language server (`./intel`): ctrl+k then i shows the hover at the caret, f12 (or a Mod-click) goes to the
// definition, shift+f12 lists the references, ctrl+shift+o the file's outline (by kind, with a filter), ctrl+t
// searches the project's symbols. A place in this file moves the caret; one in another file opens in Files at its
// line. The header names the server and says when it is starting or indexing. On the desktop: `./desktop`.
//
// Limits:
// - The server reads the file as saved: hover, definition and references after unsaved edits above the caret
//   point at the saved lines.
// - A file over 2 MB: nothing is asked, and the lines say so.
// - On a remote machine the server runs on that machine's node: it must be installed there.

import { agents, focused, notify, watch, type Agent, type Unwatch } from "@getorrery/app";
import { cleanup, clamp, computed, CW, desktop, Editor, effect, Input, keymap, Muted, Row, Section, signal, Text, View } from "@getorrery/app/ui";
import EditorDesktop from "./desktop";
import { baseName, hoverLines, LARGE, marks, openFile, resolvePath, saveFile, type Caret, type Problem } from "./editor";
import { intel } from "./intel";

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
  const dirty = () => base() !== undefined && text() !== base();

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
    const r = await openFile(p);
    if (path() !== p) return;
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    base.set(r.text);
    text.set(r.text);
    void ls.check(p);
  };

  effect(() => {
    const p = path();
    if (!p) return;
    base.set(undefined);
    void load(p);
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(p, () => {
      if (!dirty()) void load(p); // an unsaved edit is never replaced; the save asks instead
    }).then((r) => {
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

  const save = async () => {
    const p = path();
    const b = base();
    if (!p || b === undefined) return;
    const t = text();
    const r = await saveFile(p, t, b, confirm() === "overwrite");
    confirm.set(undefined);
    if (r.ok) {
      base.set(t);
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
        "ctrl-s": () => void save(),
        "ctrl-o": reopen,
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
        save={() => void save()}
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
