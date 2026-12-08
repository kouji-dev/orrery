// The update chip (plan 58, Wave 5): what the host's updater says (`orrery.update`, the `update` event), in the
// top bar, where no view's window can cover it. Nothing is drawn while there is nothing to say: a build that was
// not installed never updates itself, and `[updates] mode = "off"` never looks.
import { signal, Text, View } from "nsh";
import { Icon, ds, palette } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";

export interface Update {
  state: "none" | "available" | "downloading" | "ready" | "failed";
  version?: string;
  notes?: string;
  error?: string;
  /** The version running. */
  current?: string;
  /** When the feed was last read (RFC 3339), and why that read failed. */
  checked?: string;
  checkError?: string;
  /** Only in `state`'s reply, once, right after this app updated itself: the version it updated to and its notes. */
  installed?: { version: string; notes?: string };
}
const update = signal<Update>({ state: "none" });
/** What the updater says now (Settings, the changelog). */
export const updateState = () => update();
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

/** Reads the feed now; a failed read is kept as `checkError`, the update in hand stays. */
export const checkNow = (): Promise<void> =>
  call<Update>("update", { op: "check" }).then(
    (u) => void (u && update.set(u)),
    (e) => update.set({ ...update(), checkError: explain(e) }),
  );

/** Downloads the update and restarts into it. */
export const installUpdate = (): Promise<void> =>
  call<Update>("update", { op: "install" }).then(
    (u) => void (u && update.set(u)),
    (e) => update.set({ ...update(), state: "failed", error: explain(e) }),
  );

/** `open`: the changelog in its update form (`openChangelog`, passed in so the two files do not import each other). */
export function UpdateChip(p: { open: (mode: "update") => void }) {
  const u = () => update();
  const text = () =>
    u().state === "available" ? `Update to ${u().version ?? "the new version"}` : u().state === "downloading" ? "Downloading the update…" : u().state === "ready" ? "Restarting to update…" : "Update failed";
  const tip = () =>
    u().state === "available"
      ? `${(u().notes ?? "").split("\n")[0] || "A new version of Orrery is out."} Press to see what changed and install it.`
      : u().state === "failed"
      ? `${u().error ?? "The update could not be installed."} Press to see why and try again.`
      : "Agents keep running in the node while Orrery updates.";
  const press = () => p.open("update");
  return (
    <>
      {u().state === "none" ? null : (
        <View
          tooltip={tip()}
          onPress={press}
          hoverStyle={{ borderColor: ds.hair2 }}
          style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 9, borderRadius: 5, borderWidth: 1, borderColor: u().state === "failed" ? palette.er : palette.pri + "73", backgroundColor: palette.bar, cursor: "pointer", flexShrink: 0 }}
        >
          <Icon name={u().state === "failed" ? "alert" : "download"} size={13} tone={u().state === "failed" ? "er" : "ac"} />
          <Text style={{ numberOfLines: 1, fontSize: 12, color: u().state === "failed" ? palette.er : palette.ink }}>{text()}</Text>
        </View>
      )}
    </>
  );
}
