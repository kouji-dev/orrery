// What the host's updater says (`orrery.update`, the `update` event): the chip in the top bar, where no view's
// window can cover it, and the popup at the bottom centre (the old ADE's; board `#updates-popup`). Settings and
// What's new read the same state and run the same install (`installUpdate`, `installLabel`). Nothing is drawn while there is nothing to say: a build that was
// not installed never updates itself, and `[updates] mode = "off"` never looks.
import { cleanup, signal, Text, View, windowSize } from "nsh";
import { Button, Icon, ds, palette, radius } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";
import { flyoutAt } from "./bits.js";
import { H, STATUS, W } from "./shell.js";
import { askDiscard } from "./tabs.js";
import { theFiles, unsavedLine } from "./unsaved.js";

export interface Update {
  state: "none" | "available" | "downloading" | "ready" | "failed";
  version?: string;
  notes?: string;
  error?: string;
  /** With `ready`: the files not saved, which hold the install back; without it the app restarts. `rev` names that list to the host. */
  waiting?: string[];
  rev?: number;
  /** While `downloading`: how much is here, 0 to 100; absent until the server says the size. */
  percent?: number | null;
  /** The version running. */
  current?: string;
  /** When the feed was last read (RFC 3339), and why that read failed. */
  checked?: string;
  checkError?: string;
  /** Only in `state`'s reply, once, right after this app updated itself: the version it updated to and its notes. */
  installed?: { version: string; notes?: string };
  /** Terminals still running in the node when the offer was shown: they continue after the update. */
  sessions?: number;
  /** `[updates] service`: `restart` (default) or `ask`. */
  service?: "restart" | "ask";
}
/** The popup's line about sessions: they go on after the update (decision 0180 §7). */
const sessionsLine = (n: number) =>
  n === 1 ? "1 session keeps running and continues after the update." : `${n} sessions keep running and continue after the update.`;
const update = signal<Update>({ state: "none" });
/** What the updater says now (Settings, the changelog). */
export const updateState = () => update();
/** The notes of the update just installed (What's new), or null. */
export const installed = signal<{ version: string; notes?: string } | null>(null);
/** The popup is asked away (Later) until a newer version is out or the app starts again; the chip stays. */
const later = signal(false);
/** The version the popup is about: a failed install names none, so it is kept from the offer. */
const offered = signal("");
const take = (u: Update) => {
  if (u.state === "none") offered.set("");
  else if (u.version && u.version !== offered()) (offered.set(u.version), later.set(false));
  update.set(u);
};
/** Downloaded, and held back by files not saved: its buttons can be pressed again. */
const waits = () => update().state === "ready" && !!update().waiting;
/** An install runs: its buttons wait. */
export const installing = () => update().state === "downloading" || (update().state === "ready" && !waits());
/** The install button's text, wherever it is: the popup, What's new, Settings. */
export const installLabel = () =>
  !installing() ? "Install and restart" : update().state === "ready" ? "Restarting…" : update().percent != null ? `Downloading ${update().percent}%` : "Downloading…";
/** What holds it back. Empty: the window had not said yet what is unsaved. */
const heldBy = () => (update().waiting?.length ? `${unsavedLine(update().waiting!)} Save ${update().waiting!.length === 1 ? "it" : "them"}, then press Update now.` : "Press Update now to install it.");
let watching = false;
/** Asks the host once and then listens. Called by the shell. */
export function watchUpdates() {
  if (watching) return;
  watching = true;
  on("update", (u) => take((u as Update) ?? { state: "none" }));
  // A host with no updater (a test) refuses the call: then there is nothing to show.
  call<Update>("update", { op: "state" }).then(
    (u) => {
      if (!u) return;
      take(u);
      if (u.installed?.version) installed.set(u.installed);
    },
    () => undefined,
  );
}

/** Reads the feed now; a failed read is kept as `checkError`, the update in hand stays. */
export const checkNow = (): Promise<void> =>
  call<Update>("update", { op: "check" }).then(
    (u) => void (u && take(u)),
    (e) => update.set({ ...update(), checkError: explain(e) }),
  );

/** Its own yes: the download ended while the person may press something else (`caller`). */
const restartWords = (names: string[]) => ({
  title: "Restart to update?",
  text: `Orrery restarts to finish the update, and the unsaved changes in ${theFiles(names)} are dropped.`,
  yes: "Discard and restart",
  caller: true,
});
/**
 * Downloads the update and restarts into it; files not saved ask first, once the download is here. `discard`: the `rev`
 * of those the person said to drop. Others unsaved since are asked about once more, and that yes is for `all`: an
 * extension that keeps changing its names would have it asked for ever.
 */
export const installUpdate = (discard?: number | "all"): Promise<void> =>
  call<Update>("update", { op: "install", discard }).then(
    (u) => {
      if (!u) return;
      take(u);
      if (u.state === "ready" && u.waiting?.length) void askDiscard(u.waiting, () => void installUpdate(discard === undefined ? u.rev : "all"), restartWords);
    },
    (e) => update.set({ ...update(), state: "failed", error: explain(e) }),
  );

/** `open`: the changelog in its update form (`openChangelog`, passed in so the two files do not import each other). */
export function UpdateChip(p: { open: (mode: "update") => void }) {
  const u = () => update();
  const text = () =>
    u().state === "available" || waits() ? `Update to ${u().version ?? "the new version"}` : installing() ? installLabel() : "Update failed";
  const tip = () =>
    u().state === "available"
      ? `${(u().notes ?? "").split("\n")[0] || "A new version of Orrery is out."} Press to see what changed and install it.`
      : u().state === "failed"
      ? `${u().error ?? "The update could not be installed."} Press to see why and try again.`
      : waits()
      ? `Orrery ${u().version} is ready. ${heldBy()}`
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

/** The popup shows: an update of a version is out, being installed, held back or failed to install, and was not asked away. */
export const updateOffered = () => !!offered() && !later() && update().state !== "none";

/**
 * The popup at the bottom centre (the old ADE's): What's new, Later, Update now; then the download's progress, then
 * Restarting, or what holds it back with the same buttons. It never takes the keys. `open`: What's new (`openChangelog`).
 */
export function UpdatePopup(p: { open: (mode: "update") => void }) {
  const u = () => update();
  const width = () => Math.min(440, W() - 24);
  const left = () => Math.round((W() - width()) / 2);
  cleanup(() => flyoutAt("update", null));
  const failed = () => u().state === "failed";
  // The mockup's row: text left, buttons right. Under 480 px of window the buttons go under the text instead.
  const inline = () => windowSize().width >= 480 && !installing();
  const actions = () => (
    <View style={{ flexDirection: "row", justifyContent: "flex-end", alignItems: "center", flexShrink: 0, gap: 6 }}>
      {failed() ? null : <Button text="What's new" kind="ghost" size="sm" onPress={() => p.open("update")} />}
      <Button text="Later" kind="ghost" size="sm" onPress={() => later.set(true)} />
      <Button text={failed() ? "Try again" : "Update now"} kind="primary" size="sm" onPress={() => void installUpdate()} />
    </View>
  );
  const title = () =>
    u().state === "downloading" ? `Downloading Orrery ${offered()}…` : waits() ? `Orrery ${offered()} is ready` : u().state === "ready" ? "Restarting to finish the update…" : failed() ? "The update did not install" : `Orrery ${offered()} is out`;
  const sub = () =>
    failed() ? (u().error ?? "Try again.") : waits() ? heldBy() : u().state === "ready" ? "Sessions keep running." : u().state === "downloading" ? "" : `You have ${u().current ?? "an older version"}. Sessions keep running while it updates.`;
  return (
    <View
      accessibilityLabel="Update"
      // Over the views' windows, as a menu is (`watchMenus`).
      onLayout={(e: any) => flyoutAt("update", { x: left(), y: H() - STATUS - 12 - Math.round(e?.bounds?.size?.height ?? 0), w: width(), h: Math.round(e?.bounds?.size?.height ?? 0), r: radius.lg })}
      style={{ position: "absolute", left: left(), bottom: STATUS + 12, width: width(), gap: 10, paddingVertical: 12, paddingHorizontal: 14, borderRadius: 12, borderWidth: 1, borderColor: failed() ? palette.er : ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}
    >
      <View style={{ flexDirection: "row", alignItems: inline() ? "center" : "stretch", gap: 10 }}>
        <Icon name={failed() ? "alert" : "download"} size={16} tone={failed() ? "er" : "ac"} />
        <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, gap: 2 }}>
          <Text style={{ color: palette.ink, fontWeight: "500" }}>{title()}</Text>
          {sub() ? <Text style={{ fontSize: 12, color: palette.d2 }}>{sub()}</Text> : null}
          {!failed() && (u().sessions ?? 0) > 0 ? <Text style={{ fontSize: 12, color: palette.d2 }}>{sessionsLine(u().sessions!)}</Text> : null}
        </View>
        {u().state === "downloading" && u().percent != null ? <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{`${u().percent}%`}</Text> : null}
        {inline() ? actions() : null}
      </View>
      {installing() ? (
        // The bar: what is here of the download; whole and faint while the size is not known and while restarting.
        <View style={{ height: 4, borderRadius: radius.pill, backgroundColor: ds.hair, overflow: "hidden" }}>
          <View style={{ height: 4, borderRadius: radius.pill, backgroundColor: palette.pri, width: `${u().state === "downloading" && u().percent != null ? u().percent : 100}%`, opacity: u().state === "downloading" && u().percent != null ? 1 : 0.4 }} />
        </View>
      ) : inline() ? null : (
        actions()
      )}
    </View>
  );
}
