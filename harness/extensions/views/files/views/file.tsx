// The File tab: the file picked in the Files tree (or sent with `run("open-file", [path, root])`), edited in nsh's
// Editor, highlighted from its name. ctrl+s saves it, with the line endings and final newline it was read with;
// ctrl+r reads it again and drops unsaved edits. A change on disk reads again by itself while nothing is edited; with
// edits it is never read over them: a notice says so, and ctrl+s overwrites or ctrl+r reloads. A binary file, or one
// the node will not read, shows why instead and is not editable.
//
// Limits:
// - No undo across a reload: what was read again replaces the edit history.
// - Last writer wins on ctrl+s: a save after the "changed on disk" notice overwrites that change.
// - One file at a time: picking another file drops unsaved edits (a notification says so), as does closing the tab.
// - A file with mixed line endings is saved with CRLF throughout.
// - On a remote machine the save goes through that machine's node, which checks `[requires] write`.

import { notify, shared, watch, type Unwatch } from "@getorrery/app";
import {
  batch,
  cleanup,
  computed,
  effect,
  Editor,
  keymap,
  Muted,
  Notice,
  signal,
  Text,
  tone,
  untracked,
  View,
} from "@getorrery/app/ui";
import {
  baseName,
  isModified,
  loadFile,
  readChange,
  relative,
  saveText,
  serialByKey,
  toDisk,
  type Doc,
  type Open,
  type Problem,
} from "./files";

export default function File() {
  const target = computed(() => shared<Open>("open"));
  // A string, so the same file picked again keeps its edits.
  const path = computed(() => target()?.path);
  const name = () => {
    const t = target();
    return t ? relative(t.root, t.path) : "";
  };
  /** What was read, or why not; the Editor is made again only when this changes. */
  const doc = signal<Doc | undefined>(undefined);
  /** What the file holds as far as this tab knows: read or saved last. */
  const base = signal("");
  /** The Editor's text. */
  const text = signal("");
  /** The file changed on disk while edited. */
  const stale = signal(false);
  /** Why the last save failed. */
  const failed = signal<Problem | undefined>(undefined);
  /** What a save in flight writes, so its own watch event is not taken for someone else's change. */
  let writing: string | undefined;

  const modified = () => doc()?.ok === true && isModified(text(), base());

  const show = (d: Doc) =>
    batch(() => {
      doc.set(d);
      base.set(d.ok ? d.text : "");
      text.set(d.ok ? d.text : "");
      stale.set(false);
      failed.set(undefined);
    });

  const load = async (p: string) => {
    const d = await loadFile(p);
    if (path() === p) show(d); // a file picked meanwhile wins
  };

  const changed = serialByKey(async (p) => {
    if (doc()?.ok !== true) return load(p);
    const r = await readChange(p, () => ({ base: base(), text: text(), writing }));
    if (path() !== p || r === "same") return;
    if (r === "stale") stale.set(true);
    else show(r);
  });

  const save = async () => {
    const p = path();
    if (!p || doc()?.ok !== true) return;
    const disk = toDisk(text(), base());
    writing = disk;
    const r = await saveText(p, disk);
    writing = undefined;
    if (path() !== p) return;
    if (!r.ok) return failed.set({ why: r.why, fix: r.fix });
    batch(() => {
      base.set(disk);
      stale.set(false);
      failed.set(undefined);
    });
    notify(`Saved ${name()}`);
  };

  effect(() => {
    const p = path();
    if (!p) return;
    const shown = untracked(name);
    doc.set(undefined);
    void load(p);
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(p, () => void changed(p)).then((r) => {
      if (!r.ok) return;
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
      if (untracked(modified)) notify(`${shown}: unsaved edits dropped`);
    });
  });

  cleanup(keymap.bind("ctrl+s", () => void save(), { when: "always" }));
  // With ctrl, as the save: a bare r is typed into the Editor, which has the keys here.
  cleanup(
    keymap.bind("ctrl+r", () => {
      const p = path();
      if (p) void load(p);
    }, { when: "always" }),
  );

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{body()}</View>;

  // Reads only `target` and `doc`: typing, saving and the notices redraw their own expressions, never the Editor.
  function body() {
    const t = target();
    if (!t) return <Text>Pick a file in Files, beside an agent, to edit it here.</Text>;
    const n = relative(t.root, t.path);
    const d = doc();
    if (!d) return <Text>{`Reading ${n}…`}</Text>;
    if (!d.ok)
      return (
        <View>
          <Text>{`${n}: ${d.why}`}</Text>
          <Text>{d.fix}</Text>
        </View>
      );
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <View style={{ flexDirection: "row" }}>
          <Text numberOfLines={1}>{n}</Text>
          {modified() ? <Text style={{ color: tone("at") }}>{" · modified"}</Text> : null}
          <Muted numberOfLines={1}>{" · ctrl+s save · ctrl+r reload"}</Muted>
        </View>
        {stale() ? (
          <Notice kind="at" text={`${n} changed on disk: ctrl+s overwrites it, ctrl+r reloads it and drops your edits`} />
        ) : null}
        {failed() ? <Notice kind="er" text={`${failed()!.why} ${failed()!.fix}`} /> : null}
        <Editor
          // Typed into at once: the tab has the keys when a file opens. nsh drops a focus asked for before the
          // editor is laid out, so it is asked again after the next layouts.
          autoFocus
          ref={(r: any) => {
            for (const ms of [0, 50, 200]) setTimeout(() => r?.focus?.(), ms);
          }}
          style={{ flexGrow: 1 }}
          value={text()}
          language={baseName(t.path)}
          onChange={({ value }: { value: string }) => text.set(value)}
          softWrap
        />
      </View>
    );
  }
}
