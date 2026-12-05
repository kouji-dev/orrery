// The update chip (plan 58, Wave 5): what the host's updater says (`orrery.update`, the `update` event), in the
// top bar, where no view's window can cover it. Nothing is drawn while there is nothing to say: a build that was
// not installed never updates itself, and `[updates] mode = "off"` never looks.
import { signal, Text, View } from "nsh";
import { Icon, ds, palette } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";
import { say } from "app/state.js";

interface Update {
  state: "none" | "available" | "downloading" | "ready" | "failed";
  version?: string;
  notes?: string;
  error?: string;
  /** Only in `state`'s reply, once, right after this app updated itself: the version it updated to and its notes. */
  installed?: { version: string; notes?: string };
}
const update = signal<Update>({ state: "none" });
/** The notes of the update just installed (What's new), or null. */
export const installed = signal<{ version: string; notes?: string } | null>(null);
let watching = false;
/** Asks the host once and then listens. Called by the shell. */
export function watchUpdates() {
  if (watching) return;
  watching = true;
  on("update", (u) => update.set((u as Update) ?? { state: "none" }));
  // A host with no updater (the terminal ADE's window) refuses the call: then there is nothing to show.
  call<Update>("update", { op: "state" }).then(
    (u) => {
      if (!u) return;
      update.set(u);
      if (u.installed?.version) installed.set(u.installed);
    },
    () => undefined,
  );
}

const ask = (op: "check" | "install") =>
  call<Update>("update", { op }).then(
    (u) => u && update.set(u),
    (e) => update.set({ state: "failed", error: explain(e) }),
  );

export function UpdateChip() {
  const u = () => update();
  const text = () =>
    u().state === "available" ? `Update to ${u().version ?? "the new version"}` : u().state === "downloading" ? "Downloading the update…" : u().state === "ready" ? "Restarting to update…" : "Update failed";
  const tip = () =>
    u().state === "available"
      ? `${(u().notes ?? "").split("\n")[0] || "A new version of Orrery is out."} Press to install it: Orrery closes, updates and opens again; agents keep running in the node.`
      : u().state === "failed"
      ? `${u().error ?? "The update could not be installed."} Press to look again.`
      : "Agents keep running in the node while Orrery updates.";
  const press = () => {
    if (u().state === "available") ask("install");
    else if (u().state === "failed") (say(u().error ?? "The update failed."), ask("check"));
  };
  return (
    <>
      {u().state === "none" ? null : (
        <View
          tooltip={tip()}
          onPress={press}
          hoverStyle={{ borderColor: ds.hair2 }}
          style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 9, borderRadius: 5, borderWidth: 1, borderColor: u().state === "failed" ? palette.er : palette.pri + "73", backgroundColor: palette.bar, cursor: u().state === "available" || u().state === "failed" ? "pointer" : "default", flexShrink: 0 }}
        >
          <Icon name={u().state === "failed" ? "alert" : "download"} size={13} tone={u().state === "failed" ? "er" : "ac"} />
          <Text style={{ numberOfLines: 1, fontSize: 12, color: u().state === "failed" ? palette.er : palette.ink }}>{text()}</Text>
        </View>
      )}
    </>
  );
}
