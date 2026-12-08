// What's new: after this app updated itself, the changelog opens by itself with the versions crossed marked new
// (`changelog.tsx`). Here: whether that is due, marking it seen, and the updater's own notes, drawn when the
// changelog cannot be read.
import { computed, signal, Text, View } from "nsh";
import { ds, palette } from "@getorrery/app/ui";
import { call } from "app/orrery.js";
import { installed } from "../update.js";
import { blocks } from "./notes.js";

export const RELEASES = "https://github.com/kouji-dev/orrery-releases/releases";

/** `[welcome] version`: the last version whose notes were seen (null: unknown yet; "": never written). */
export const seen = signal<string | null>(null);
export function checkNews() {
  call<any>("about").then((a) => seen.set(a?.welcome?.version ?? ""), () => seen.set(""));
}
/** The version just installed, while it was not seen yet; else null. */
export const news = computed(() => {
  const n = installed();
  return n?.version && seen() !== null && seen() !== n.version ? n : null;
});

/** Seen: `[welcome] version`; a host that does not take the key yet keeps the answer for this run only. */
export function markSeen() {
  const v = installed()?.version;
  if (v && seen() !== v) {
    seen.set(v);
    call("setting", { key: ["welcome", "version"], value: v }).catch(() => undefined);
  }
}

/** The notes the updater had for `notes`' version, as paragraphs, headings and bullets. */
export function Notes(p: { notes: string }) {
  return (
    <View style={{ gap: 12 }}>
      {blocks(p.notes).map((b) =>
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
        <Text style={{ color: palette.d, fontSize: 12 }}>Every release and its changes:</Text>
        <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.ac }}>{RELEASES}</Text>
      </View>
    </View>
  );
}
