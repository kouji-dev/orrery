// Opens a web page (the Browser extension, decision 0184 §9). Loaded with the app, so `browser.open` answers the globe in
// a session's header (`[action.open]`, args: the session's pane) and the desktop's `web [address]` dev line
// (args: the focused pane, the address). Opened from Go to ("Open a web page"), it asks for an address and opens the
// page beside the focused pane.
//
// The app's Open on a comment of a page runs `browser.show-comment` (args: the session's name, the place in JSON).
//
// Limits: this view is a VM of its own while the extension is installed, for its commands; the dialog closes once a page
// opens, and stays open (the reason in the key bar) when none did.
import { signal, Text, View } from "nsh";
import { command } from "@getorrery/app";
import { Input, ds, palette } from "@getorrery/app/ui";
import { openBeside, registerActions, showComment, submitAddress } from "./actions";

command("browser.open", ([of, address]) => void openBeside(of, address));
command("browser.show-comment", ([session, place]) => void showComment(session, place));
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
        onSubmit={() => void submitAddress(typed()).then((ok) => ok && typed.set(""))}
        style={{ height: 28, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg, fontFamily: ds.mono, fontSize: 12, color: palette.ink, placeholderColor: palette.d }}
      />
    </View>
  );
}
