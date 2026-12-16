// The `notes` fixture's pane (`[pane.board]`): the note it shows and what `desk.pane()` says of its own pane, as text
// a test finds; a button that marks the shown note unsaved through `desk.self.updateItem`.
import { signal, Text, View } from "nsh";
import { Button } from "@getorrery/app/ui";
import { desk } from "@getorrery/app";

export default function Board() {
  const said = signal("");
  const me = () => desk.pane();
  const shown = () => me()?.items.find((i) => i.id === me()?.item);
  const facts = () => {
    const p = me();
    if (!p) return "not a pane";
    return `pane ${p.id} · ${p.kind} · ${p.items.map((i) => i.id).join(",")} · shows ${p.item ?? "none"} · ${p.shown ? "shown" : "hidden"}`;
  };
  const tell = (what: string) => (r: any) => said.set(r.ok ? `${what}: ok` : `${what}: ${r.refused ? `${r.refused.why} / ${r.refused.fix}` : r.error}`);
  return (
    <View>
      <Text>{`Note ${shown()?.title ?? "none"}`}</Text>
      <Text>{facts()}</Text>
      <Button text="Mark unsaved" onPress={() => desk.self.updateItem(me()?.item ?? "", { dirty: true }).then(tell("unsaved"))} />
      <Text>{said()}</Text>
    </View>
  );
}
