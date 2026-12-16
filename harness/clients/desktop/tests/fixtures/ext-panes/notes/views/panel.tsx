// The `notes` fixture's panel: a button per note that opens it in the Notes pane (`desk.openItem`), and the command
// its terminal button runs (`notes.new`). Says what happened as text a test finds.
import { signal, Text, View } from "nsh";
import { Button } from "@getorrery/app/ui";
import { command, desk } from "@getorrery/app";

export default function Panel() {
  const said = signal("ready");
  command("notes.new", () => said.set("notes.new ran"));
  command("notes.clear", () => said.set("notes.clear ran"));
  const open = (id: string) =>
    desk
      .openItem("notes:board", { id, title: id })
      .then((r: any) => said.set(r.ok ? `opened ${id} in ${r.value?.pane}` : `refused: ${r.refused ? `${r.refused.why} / ${r.refused.fix}` : r.error}`));
  return (
    <View>
      <Button text="Open alpha.md" onPress={() => open("alpha.md")} />
      <Button text="Open beta.md" onPress={() => open("beta.md")} />
      <Text>{said()}</Text>
    </View>
  );
}
