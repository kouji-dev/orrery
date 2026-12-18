// A stopped session's pane (decision 0167 §1, board `stopped`): its screen is gone, so the pane's body says so, where
// it would start, and Start (Continue too, for an agent whose launcher can pick up its last conversation).
import { Text, View } from "nsh";
import { Button, Icon, ds, palette, fs, radius } from "@getorrery/app/ui";
import { canContinue, continueLast, start } from "./lifecycle.js";
import { launchers } from "./bits.js";
import { sessions } from "./sessions.js";

/** The placeholder over the pane's body (`.ss-stopph`): the icon, "Stopped", the directory, Start and Continue. */
export function Stopped(p: { session: () => string; where: () => string }) {
  const run = () => sessions().find((s) => s.name === p.session())?.run;
  const title = () => launchers().find((l) => l.id === run())?.title ?? run();
  const why = () => (run() && canContinue(p.session()) ? `Start runs ${title()} fresh; Continue resumes its last conversation` : run() ? `Start runs ${title()} in this directory again` : "Start opens a shell in this directory again");
  return (
    <View accessibilityLabel={`${p.session()} is stopped`} style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 24, backgroundColor: palette.term }}>
      <View style={{ width: 40, height: 40, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="terminal" size={18} tone="d2" />
      </View>
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>Stopped</Text>
      <Text style={{ numberOfLines: 1, maxWidth: 420, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{p.where()}</Text>
      <View style={{ flexDirection: "row", gap: 8, marginTop: 8 }}>
        <Button text="Start session" icon="play" kind="primary" onPress={() => void start(p.session())} />
        {canContinue(p.session()) ? <Button text="Continue" icon="history" onPress={() => void continueLast(p.session())} /> : null}
      </View>
      <Text style={{ marginTop: 4, fontSize: 12, color: palette.d, textAlign: "center" }}>{why()}</Text>
    </View>
  );
}
