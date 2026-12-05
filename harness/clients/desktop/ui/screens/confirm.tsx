// Stop an agent, Quit, and Send (an extension's prompt, asked first): the terminal's panels' meaning and copy,
// as dialogs. The acts are the app's (`app/panels.js`).
import { cleanup, Text, View } from "nsh";
import { Button, Modal, Muted, ds, keymap, palette } from "@getorrery/app/ui";
import { answerSend, pendingSend, runningAgents, stopAllAndQuit, stopTab } from "app/panels.js";
import { post } from "app/orrery.js";
import { screen, tabs } from "app/state.js";

const shut = () => screen.set(null);
/** The dialog's keys, while it is open. */
const keys = (k: Record<string, () => void>) => cleanup(keymap.bind(k, { when: "notEditing" }));

export function Stop(p: { index: () => number }) {
  const t = () => tabs()[p.index()];
  const stop = () => stopTab(p.index());
  keys({ enter: stop, escape: shut });
  return (
    <Modal
      title={`Stop ${t()?.name ?? "this agent"}?`}
      width={440}
      onClose={shut}
      footer={[<Button text="Cancel" onPress={shut} />, <Button text="Stop and close" kind="danger" onPress={stop} />]}
    >
      <Text style={{ color: palette.d2 }}>{`It is still ${t()?.status() === "running" ? "running" : "working"}. Stopping ends its session.`}</Text>
    </Modal>
  );
}

export function Quit() {
  const n = () => runningAgents().length;
  keys({ enter: () => post("quit"), s: stopAllAndQuit, escape: shut });
  return (
    <Modal
      title="Quit Orrery?"
      width={500}
      onClose={shut}
      footer={[<Button text="Cancel" onPress={shut} />, <Button text="Stop every agent and quit" kind="danger" onPress={stopAllAndQuit} />, <Button text="Quit" kind="primary" onPress={() => post("quit")} />]}
    >
      <Text style={{ color: palette.d2 }}>{`${n()} agent${n() === 1 ? "" : "s"} keep running. They will be here when you open Orrery again.`}</Text>
    </Modal>
  );
}

export function Send() {
  const s = () => pendingSend();
  keys({ enter: () => answerSend(true), escape: () => answerSend(false), a: () => answerSend(true, true) });
  const lines = () => (s()?.text ?? "").split(/\r?\n/);
  return (
    <Modal
      title={`Send to ${s()?.agent ?? "the agent"}?`}
      width={600}
      onClose={() => answerSend(false)}
      footer={[
        <Button text="Cancel" onPress={() => answerSend(false)} />,
        <Button text={`Always for ${s()?.ext ?? "it"}`} onPress={() => answerSend(true, true)} />,
        <Button text="Send" kind="primary" onPress={() => answerSend(true)} />,
      ]}
    >
      <Text style={{ color: palette.d2 }}>{`${s()?.ext ?? "An extension"} wants to type this into ${s()?.agent ?? "the agent"}, then press Enter:`}</Text>
      <View style={{ padding: 10, borderRadius: 6, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{lines().slice(0, 12).join("\n")}</Text>
        {lines().length > 12 ? <Muted style={{ fontSize: 12 }}>{`… ${lines().length - 12} more lines`}</Muted> : null}
      </View>
    </Modal>
  );
}
