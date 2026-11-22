// The Editor tab: one file of the agent's folder, edited in nsh's Editor (highlighted from the file's name) and
// saved with ctrl+s. ctrl+o opens another (typed, inside the agent's folder unless absolute). A save never
// overwrites a change made on disk since the file was read without asking (ctrl+s again); a file that changes on
// disk while nothing is edited reads again by itself. After each read and save, the language server's
// diagnostics show under the editor (this extension's own process, decision 0149).

import { agents, focused, notify, watch, type Agent, type Unwatch } from "@getorrery/app";
import { cleanup, Editor, effect, Input, keymap, signal, Text, View } from "@getorrery/app/ui";
import { baseName, diagnose, diagnosticsLine, openFile, resolvePath, saveFile, type Problem } from "./editor";

export default function EditorTab() {
  const path = signal<string | undefined>(undefined);
  const typed = signal("");
  const asking = signal(true);
  const text = signal("");
  // What the file held when read or saved: the edit is unsaved while `text` differs.
  const base = signal<string | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  /** What the language server says about the saved file; `undefined` while it is asked. */
  const said = signal<string | undefined>(undefined);
  /** A second ctrl+s overwrites (after a conflict); a second ctrl+o drops the edit. */
  const confirm = signal<"overwrite" | "drop" | undefined>(undefined);

  let last: Agent | undefined;
  const agent = () => (last = focused() ?? last ?? agents()[0]);
  const dirty = () => base() !== undefined && text() !== base();

  const check = async (p: string) => {
    said.set(undefined);
    const d = await diagnose(p);
    if (path() !== p) return;
    said.set(d.ok ? diagnosticsLine(d.items) : `No diagnostics: ${d.why} ${d.fix}`);
  };

  const load = async (p: string) => {
    const r = await openFile(p);
    if (path() !== p) return;
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    base.set(r.text);
    text.set(r.text);
    void check(p);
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
      void check(p);
      return notify(`Saved ${baseName(p)}`);
    }
    if (r.conflict) {
      confirm.set("overwrite");
      return problem.set({ why: "The file changed on disk since it was read.", fix: "ctrl+s again overwrites it; ctrl+o reopens it and drops your edit." });
    }
    problem.set(r);
  };

  cleanup(
    keymap.bind(
      {
        "ctrl-s": () => void save(),
        "ctrl-o": () => {
          if (dirty() && confirm() !== "drop") {
            confirm.set("drop");
            return problem.set({ why: "Unsaved changes.", fix: "ctrl+s saves them; ctrl+o again drops them." });
          }
          confirm.set(undefined);
          problem.set(undefined);
          typed.set("");
          asking.set(true);
        },
        escape: () => {
          if (path()) asking.set(false);
        },
      },
      { when: "always" },
    ),
  );

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{body()}</View>;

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
        <Text>{`${baseName(p)} · ${dirty() ? "● modified" : "saved"}`}</Text>
        <Editor style={{ flexGrow: 1 }} value={text()} language={baseName(p)} onChange={({ value }: { value: string }) => text.set(value)} autoFocus />
        {issue}
        <Text>{said() ?? "Asking the language server…"}</Text>
        <Text>ctrl+s save · ctrl+o open another</Text>
      </View>
    );
  }
}
