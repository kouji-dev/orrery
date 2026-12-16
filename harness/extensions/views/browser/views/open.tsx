// Opens a web page (the Browser extension, decision 0184 §9). Loaded with the app, so `browser.open` answers the globe in
// a session's header (`[action.open]`, args: the session's pane) and the desktop's `web [address]` dev line
// (args: the focused pane, the address). Opened from Go to ("Open a web page"), it asks for an address and opens the
// page beside the focused pane.
//
// Limits: this view is a VM of its own while the extension is installed, for one command; the dialog stays open after
// a page opens (Esc closes it).
import { signal, Text, View } from "nsh";
import { command, desk, notify } from "@getorrery/app";
import { Input, ds, palette } from "@getorrery/app/ui";
import { registerActions } from "./actions";

const KIND = "browser:page";

/** A web page beside `of` (the focused pane when none is given), at `address` when one is given. */
async function open(of = "", address = "") {
  const r = await desk.openPane(KIND, { where: "beside", ...(of ? { of } : {}), ...(address.trim() ? { state: address.trim() } : {}) });
  if (!r.ok) notify(`✗ No web page opened: ${"refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
}

command("browser.open", ([of, address]) => open(of, address));
// The described actions an agent runs (`orrery command run browser.<id>`, views/actions.ts): here because this entry is always loaded.
registerActions();

export default function Open() {
  const typed = signal("");
  return (
    <View style={{ flexGrow: 1, flexDirection: "column", gap: 8, padding: 16, backgroundColor: ds.bg }}>
      <Text style={{ fontSize: 13, fontWeight: "600", color: palette.ink }}>Open a web page beside the focused pane</Text>
      <Input
        value={typed()}
        placeholder="localhost:3000, example.com or ~/site/index.html"
        accessibilityLabel="Address"
        autoFocus
        submitBehavior="submit"
        onChange={({ value }: any) => typed.set(value)}
        onSubmit={() => void open("", typed()).then(() => typed.set(""))}
        style={{ height: 28, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg, fontFamily: ds.mono, fontSize: 12, color: palette.ink, placeholderColor: palette.dd }}
      />
      <Text style={{ fontSize: 12, color: palette.d }}>Enter opens it. A running session's globe does the same beside that session.</Text>
    </View>
  );
}
