// What's new: after this app updated itself, the notes the updater had for the version now running. No notes: nothing.
import { computed, signal, Text, View } from "nsh";
import { Button, Modal, Muted, ds, palette } from "@getorrery/app/ui";
import { call } from "app/orrery.js";
import { screen } from "app/state.js";
import { installed } from "../update.js";
import { blocks } from "./notes.js";

const RELEASES = "https://github.com/kouji-dev/orrery-releases/releases";

/** `[welcome] version`: the last version whose notes were seen (null: unknown yet). */
const seen = signal<string | null>(null);
export function checkNews() {
  call<any>("about").then((a) => seen.set(a?.welcome?.version ?? ""), () => seen.set(""));
}
/** The notes to show now, or null. */
export const news = computed(() => {
  const n = installed();
  return n?.notes?.trim() && seen() !== null && seen() !== n.version ? n : null;
});
/** Notes for this version, seen or not (the `whats-new` command opens them again). */
export const hasNotes = () => !!installed()?.notes?.trim();

/** Seen: `[welcome] version`; a host that does not take the key yet keeps the answer for this run only. */
function gotIt() {
  const v = installed()?.version;
  if (v) {
    seen.set(v);
    call("setting", { key: ["welcome", "version"], value: v }).catch(() => undefined);
  }
  screen.set(null);
}

export function WhatsNew() {
  const n = () => installed();
  return (
    <>
      {n()?.notes?.trim() ? (
        <Modal title={`What's new in Orrery ${n()!.version}`} width={560} onClose={gotIt} footer={[<Button text="Got it" kind="primary" onPress={gotIt} />]}>
          {blocks(n()!.notes!).map((b) =>
            b.kind === "bullet" ? (
              <View style={{ flexDirection: "row", gap: 8 }}>
                <Text style={{ color: palette.d }}>•</Text>
                <Text style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, color: palette.ink }}>{b.text}</Text>
              </View>
            ) : (
              <Text style={{ fontWeight: b.kind === "head" ? "600" : "400", color: b.kind === "head" ? palette.ink : palette.d2 }}>{b.text}</Text>
            ),
          )}
          <View style={{ gap: 2, paddingTop: 8, borderTopWidth: 1, borderColor: ds.hair }}>
            <Muted style={{ fontSize: 12 }}>Every release and its changes:</Muted>
            <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.ac }}>{RELEASES}</Text>
          </View>
        </Modal>
      ) : null}
    </>
  );
}
