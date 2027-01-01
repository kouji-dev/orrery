// A stopped session's pane (decision 0167 §1, board `stopped`): its screen is gone, so the pane's body says so, where
// it would start, and Start (Continue too, for an agent whose launcher can pick up its last conversation).
import { signal, Text, View } from "nsh";
import { Button, Icon, ds, palette, fs, radius } from "@getorrery/app/ui";
import { call, explain, params } from "app/orrery.js";
import { reconnect } from "app/machines.js";
import { say, screen } from "app/state.js";
import { awayOf, canContinue, continueLast, makeAccountFolder, start, whyNotStarted, type AccountCode } from "./lifecycle.js";
import { deleting } from "./bits.js";
import { restartNow } from "./heal.js";
import { openFile as openRepoFile } from "./screens/goto.js";
import { sessionAct } from "./session-menu.js";
import { openFile } from "./trouble.js";

/** The repository's own config-ade.toml, in the app. */
const openRepos = () => void call<{ workspaceFile: string }>("about").then((a) => openRepoFile(a.workspaceFile, params.cwd), (e) => say(`✗ ${explain(e)}`));
type Offer = [text: string, act: (session: string) => unknown];
const EDIT: Offer = ["Edit session", (s) => sessionAct(s, "edit")];
/** What each refusal of an account offers (board `#account-missing`); the first is the one to press. */
const OFFERS: Record<AccountCode, Offer[]> = {
  "account-folder": [["Make it", makeAccountFolder], EDIT],
  "account-unknown": [EDIT, ["Open config-ade.toml", openFile]],
  "account-key": [EDIT, ["Open config-ade.toml", openFile]],
  "account-launcher": [["Add-ons", () => screen.set("extensions")]],
  "account-machine": [EDIT],
  "account-repository": [["Open the file", openRepos]],
  "account-service": [["Restart service", restartNow]],
};

/** The placeholder over the pane's body (`.ss-stopph`): the icon, "Stopped", the directory, Start and Continue; a start that was refused, why and what puts it right too; while it is being deleted, that and what is going on. */
export function Stopped(p: { session: () => string; where: () => string }) {
  const going = () => deleting()[p.session()];
  const no = () => (going() ? undefined : whyNotStarted(p.session()));
  /** Its machine, while it is not connected: nothing starts there. */
  const away = () => (going() ? undefined : awayOf(p.session()));
  const busy = signal(false);
  const press = (act: Offer[1]) => {
    if (busy()) return;
    busy.set(true);
    void Promise.resolve(act(p.session())).finally(() => busy.set(false));
  };
  const why = () => going() ?? (away() ? `${away()!.name} is not connected: this session starts there once it is` : undefined);
  return (
    <View accessibilityLabel={`${p.session()} is ${going() ? "being deleted" : no() ? "not started" : "stopped"}`} style={{ flexGrow: 1, alignItems: "center", justifyContent: "center", gap: 6, paddingHorizontal: 24, backgroundColor: palette.term }}>
      <View style={{ width: 40, height: 40, borderRadius: radius.md, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center" }}>
        <Icon name="terminal" size={18} tone="d2" />
      </View>
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>{going() ? "Being deleted" : no() ? "Not started" : "Stopped"}</Text>
      {no() ? null : <Text style={{ numberOfLines: 1, maxWidth: 420, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{p.where()}</Text>}
      {no() ? (
        <>
          <Text style={{ maxWidth: 420, fontSize: fs.meta, color: palette.ink, textAlign: "center" }}>{no()!.code === "account-service" ? `${no()!.why}. ${no()!.fix}` : `${no()!.why}.`}</Text>
          <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "center", gap: 8, marginTop: 8 }}>
            {OFFERS[no()!.code].map(([text, act], i) => (
              <Button text={busy() && text === "Make it" ? "Making it…" : text} kind={i ? undefined : "primary"} disabled={busy()} onPress={() => press(act)} />
            ))}
          </View>
        </>
      ) : null}
      {going() ? null : (
        <View style={{ flexDirection: "row", gap: 8, marginTop: no() ? 0 : 8 }}>
          {away() ? <Button text={`Reconnect ${away()!.name}`} icon="refresh" kind="primary" disabled={away()!.state === "connecting"} onPress={() => reconnect(away()!.name)} /> : null}
          <Button text="Start session" icon="play" kind={no() || away() ? undefined : "primary"} disabled={!!away()} onPress={() => void start(p.session())} />
          {canContinue(p.session()) ? <Button text="Continue" icon="history" disabled={!!away()} onPress={() => void continueLast(p.session())} /> : null}
        </View>
      )}
      {!no() && why() ? <Text style={{ marginTop: 4, fontSize: 12, color: palette.d, textAlign: "center" }}>{why()}</Text> : null}
    </View>
  );
}
