// Stop an agent, Quit, and Send (an extension's prompt, asked first): the terminal's panels' meaning and copy,
// as dialogs. The acts are the app's (`app/panels.js`).
import { cleanup, Text, untracked, View } from "nsh";
import { Button, Modal, Muted, ds, keymap, palette, radius } from "@getorrery/app/ui";
import { answerSend, dropSend, notStopped, pendingSend, runningAgents, stopAllAndQuit, stopTab } from "app/panels.js";
import { post } from "app/orrery.js";
import { screen, tabs } from "app/state.js";

const shut = () => screen.set(null);
/** The dialog's keys, while it is open. */
const keys = (k: Record<string, () => void>) => cleanup(keymap.bind(k, { when: "notEditing" }));

export function Stop(p: { index: () => number }) {
  const t = () => tabs()[p.index()];
  const stop = () => stopTab(p.index());
  // Enter cancels: the red button is never the default (Tab to it, or press it).
  keys({ enter: shut, escape: shut });
  return (
    <Modal
      title={`Stop ${t()?.name ?? "this agent"}?`}
      size="sm"
      onClose={shut}
      footer={[<Button text="Cancel" onPress={shut} />, <Button text="Stop and close" kind="danger" onPress={stop} />]}
    >
      <Text style={{ color: palette.d2 }}>{`It is still ${t()?.status() === "running" ? "running" : "working"}. Stopping ends its session.`}</Text>
    </Modal>
  );
}

/** Closing the window stops nothing (decision 0164 §8): it says what keeps running, and offers to stop it all. */
export function Quit() {
  const running = runningAgents;
  const n = () => running().length;
  const close = () => post("quit");
  keys({ enter: close, s: stopAllAndQuit, escape: shut });
  return (
    <Modal
      title={`Close the window · ${n() === 1 ? "1 session keeps" : `${n()} sessions keep`} running`}
      size="sm"
      onClose={shut}
      footer={[<Button text="Stop all and quit" onPress={stopAllAndQuit} />, <Button text="Close window" kind="primary" onPress={close} />]}
    >
      <Text style={{ color: palette.d2 }}>Your sessions run in Orrery's background service, not in this window. Open Orrery again and they are back as you left them: folders, sessions and what runs in them.</Text>
      {notStopped().map((why) => <Text style={{ numberOfLines: 4, color: palette.er }}>{`✗ ${why}`}</Text>)}
      <View style={{ borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, flexDirection: "column", overflow: "hidden" }}>
        {running().slice(0, 8).map((t, i) => (
          <View style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, borderTopWidth: i ? 1 : 0, borderColor: ds.hair }}>
            <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 13, fontWeight: "500", color: palette.ink }}>{t.name}</Text>
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`${t.command} · ${t.status() === "needs-you" ? "needs you" : "running"}`}</Text>
          </View>
        ))}
        {n() > 8 ? <Muted style={{ fontSize: 12, padding: 8 }}>{`… and ${n() - 8} more`}</Muted> : null}
      </View>
    </Modal>
  );
}

export function Send() {
  const s = () => pendingSend();
  const notes = () => s()?.notes ?? [];
  const plain = () => !notes().length;
  // The app's own (Comments): the person pressed Send, so it has its own words and nothing to allow for good.
  const own = () => s()?.own;
  // With something to look at first, no key sends: the person may be typing as the question opens.
  keys({ enter: () => plain() && answerSend(true), escape: () => answerSend(false), a: () => plain() && !own() && answerSend(true, true) });
  // Answered, nothing is pending any more: this is another screen taking its place.
  cleanup(() => untracked(dropSend));
  return (
    <Modal
      title={own()?.title ?? `Send to ${s()?.agent ?? "the agent"}?`}
      size="md"
      onClose={() => answerSend(false)}
      footer={[
        <Button text="Cancel" onPress={() => answerSend(false)} />,
        plain() && !own() ? <Button text={`Always for ${s()?.ext ?? "it"}`} onPress={() => answerSend(true, true)} /> : null,
        <Button text="Send" kind="primary" onPress={() => answerSend(true)} />,
      ]}
    >
      <Text style={{ color: palette.d2 }}>{own()?.says ?? `${s()?.ext ?? "An extension"} wants to type this into ${s()?.agent ?? "the agent"}, then press Enter:`}</Text>
      {notes().map((note) => <Text style={{ color: palette.at }}>{note}</Text>)}
      <View style={{ padding: 10, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{s()?.text ?? ""}</Text>
      </View>
      {own()?.after ? <Text style={{ color: palette.d }}>{own()!.after}</Text> : null}
    </Modal>
  );
}
