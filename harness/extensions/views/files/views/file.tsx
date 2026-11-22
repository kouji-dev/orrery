// The File tab: the file picked in the Files tree, read-only, highlighted by nsh's Editor from its name. It reads
// again when the file changes on disk, and on r.

import { shared, watch, type Unwatch } from "@getorrery/app";
import { cleanup, computed, effect, Editor, keymap, signal, Text, View } from "@getorrery/app/ui";
import { baseName, loadFile, relative, type Doc, type Open } from "./files";

export default function File() {
  const target = computed(() => shared<Open>("open"));
  const doc = signal<Doc | undefined>(undefined);

  const load = async (t: Open) => {
    const d = await loadFile(t.path);
    if (target() === t) doc.set(d); // a file picked meanwhile wins
  };

  effect(() => {
    const t = target();
    if (!t) return;
    doc.set(undefined);
    void load(t);
    let unwatch: Unwatch | undefined;
    let gone = false;
    void watch(t.path, () => void load(t)).then((r) => {
      if (!r.ok) return;
      if (gone) r.value();
      else unwatch = r.value;
    });
    cleanup(() => {
      gone = true;
      unwatch?.();
    });
  });

  cleanup(
    keymap.bind("r", () => {
      const t = target();
      if (t) void load(t);
    }, { when: "notEditing" }),
  );

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{body()}</View>;

  function body() {
    const t = target();
    if (!t) return <Text>Pick a file in Files, beside an agent, to read it here.</Text>;
    const name = relative(t.root, t.path);
    const d = doc();
    if (!d) return <Text>{`Reading ${name}…`}</Text>;
    if (!d.ok)
      return (
        <View>
          <Text>{`${name}: ${d.why}`}</Text>
          <Text>{d.fix}</Text>
        </View>
      );
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <Text>{`${name} · read-only · r refresh`}</Text>
        <Editor style={{ flexGrow: 1 }} value={d.text} language={baseName(t.path)} readOnly softWrap />
      </View>
    );
  }
}
