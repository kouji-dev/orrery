// The `other` fixture's panel: opens a pane kind of `notes`, not its own; says the answer as text.
import { signal, Text, View } from "nsh";
import { Button } from "@getorrery/app/ui";
import { desk } from "@getorrery/app";

export default function Panel() {
  const said = signal("ready");
  const open = () =>
    desk
      .openPane("notes:board")
      .then((r: any) => said.set(r.ok ? `opened ${r.value?.pane}` : r.refused ? `refused: ${r.refused.why} / ${r.refused.fix}` : `error: ${r.error}`));
  return (
    <View>
      <Button text="Open their notes" onPress={open} />
      <Text>{said()}</Text>
    </View>
  );
}
