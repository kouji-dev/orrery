// A stopped session's pane (decision 0167 §1, board `stopped`): its screen is gone, so the pane's body says so, where
// it would start, and Start (Continue too, for an agent whose launcher can pick up its last conversation).
import { Text, View } from "nsh";
import { Button, Icon, ds, palette, fs, radius } from "@getorrery/app/ui";
import { canContinue, continueLast, start } from "./lifecycle.js";
import { deleting } from "./bits.js";

/** The placeholder over the pane's body (`.ss-stopph`): the icon, "Stopped", the directory, Start and Continue; while it is being deleted, that and what is going on. */
export function Stopped(p: { session: () => string; where: () => string }) {
  const going = () => deleting()[p.session()];
  return (
    <View accessibilityLabel={`${p.session()} is ${going() ? "being deleted" : "stopped"}`} style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 24, backgroundColor: palette.term }}>
      <View style={{ width: 40, height: 40, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="terminal" size={18} tone="d2" />
      </View>
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>{going() ? "Being deleted" : "Stopped"}</Text>
      <Text style={{ numberOfLines: 1, maxWidth: 420, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{p.where()}</Text>
      {going() ? null : (
        <View style={{ flexDirection: "row", gap: 8, marginTop: 8 }}>
          <Button text="Start session" icon="play" kind="primary" onPress={() => void start(p.session())} />
          {canContinue(p.session()) ? <Button text="Continue" icon="history" onPress={() => void continueLast(p.session())} /> : null}
        </View>
      )}
      {going() ? <Text style={{ marginTop: 4, fontSize: 12, color: palette.d, textAlign: "center" }}>{going()}</Text> : null}
    </View>
  );
}
