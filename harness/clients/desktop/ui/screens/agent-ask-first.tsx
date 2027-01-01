// The first yes to asking the person's own agent (decision 0213, board `#agent-ask-first`): what is sent, to whom, when
// and who pays. Only their press of Use my agent, or of Describe it with your agent (`describe.tsx`), opens it. Cancel,
// Esc and ✕ write nothing.
import { signal, Text, View } from "nsh";
import { Button, Icon, Modal, Notice, Pick, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { say } from "app/state.js";
import { WHEN, answering, consent, pickable, turnOn, type Status, type Write } from "../agent-ask.js";
import { launchers } from "../bits.js";

/** Writes the keys one after the other and stops at the first the host refuses. */
export async function writeAll(writes: Write[]): Promise<void> {
  let file = "config-ade.toml";
  for (const [key, value] of writes) file = (await call<{ file?: string }>("setting", { key, value }))?.file ?? file;
  const [key, value] = writes[writes.length - 1];
  say(`✓ ${key.join(".")} ${value ? `= ${value}` : "cleared"} in ${file}`);
}

/** It starts on the agent picked before, when there was one, and on `when`. Opened, each agent is looked for: `status` follows. */
export function AgentAskFirst(p: { status: () => Status; when: string; onClose: () => void; onYes: (when: string) => void }) {
  const all = () => pickable(p.status());
  const id = signal((all().find((a) => a.id === answering(p.status())) ?? all()[0]).id);
  // One that turns out missing leaves the list; the words stay on it until another is picked.
  const agent = () => p.status().candidates.find((a) => a.id === id())!;
  const missing = () => !all().some((a) => a.id === id());
  const other = () => launchers().find((l) => l.found && l.id !== id())?.title;
  const says = () => consent(agent(), other());
  const when = signal(p.when);
  const busy = signal(false);
  const failed = signal<string | null>(null);
  const yes = () => {
    if (busy() || missing()) return;
    busy.set(true);
    failed.set(null);
    writeAll(turnOn(p.status(), id(), when())).then(() => p.onYes(when()), (e) => (busy.set(false), failed.set(explain(e))));
  };
  return (
    <Modal
      size="sm"
      title={says().title}
      onClose={p.onClose}
      footer={
        <View style={{ flexDirection: "row", gap: 8 }}>
          <Button text="Cancel" onPress={p.onClose} />
          <Button text={says().yes} kind="primary" disabled={busy() || missing()} onPress={yes} />
        </View>
      }
    >
      <View style={{ gap: 10 }}>
        {says().lines.map((l) => (
          <View style={{ flexDirection: "row", gap: 10 }}>
            <View style={{ paddingTop: 3 }}>
              <Icon name={l.icon} size={14} color={palette.d} />
            </View>
            <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, lineHeight: 20, color: palette.ink }}>{l.text}</Text>
          </View>
        ))}
      </View>
      <View style={{ gap: 4 }}>
        <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>AGENT</Text>
        <Pick label="Agent" options={all().map((a) => ({ value: a.id, label: a.title }))} value={id()} onChange={(v) => id.set(v)} />
      </View>
      <View style={{ gap: 4 }}>
        <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>WHEN</Text>
        <Pick label="When" options={WHEN} value={when()} onChange={(v) => when.set(v)} />
      </View>
      {failed() || missing() ? <Notice kind="er" text={failed() ?? `${agent().title} is not on this computer: ${all().length ? "pick another agent" : "install it, then open this again"}.`} /> : null}
    </Modal>
  );
}
