// Send feedback (decision 0170, board `design/desktop/desktop.dc.html#feedback-footer`): the footer's entry, Commands and
// Settings › About open this one dialog. The host sends (`orrery.feedback`); with sending off (`[feedback] url = ""`, or no `key` for the default service: decision 0171) the mail app
// opens instead. The text typed waits in `draft` until it is sent or Orrery closes. (Not `feedback.tsx`: the shell's
// modules are named by stem, and `feedback.ts` holds the state.)
import { escCloses } from "./bits.js";
import * as nsh from "nsh";
import { cleanup, signal, Text, View } from "nsh";
import { Button, Field, Icon, Modal, Muted, Notice, Toggle, ds, keymap, palette, tip, fs } from "@getorrery/app/ui";import { call, explain } from "app/orrery.js";
import { say, screen } from "app/state.js";
import { overlay } from "./shell.js";
import { KINDS, SENT_MS, after, counter, emptyDraft, mailto, missing, onSend, plain, request, type Answer, type Draft, type Failure, type Phase } from "./feedback.js";

/** What `orrery.feedback { op: "about" }` says: sending on, the "Sent with it" line, where a mail goes instead. */
interface About {
  on: boolean;
  version: string;
  system: string;
  mail: string;
}

export const feedbackOpen = signal(false);
/** The text typed: kept when the dialog closes, cleared once sent; gone with Orrery. */
const draft = signal<Draft>(emptyDraft());
const about = signal<About | null>(null);

const version = () => about()?.version ?? "";
const system = () => about()?.system ?? "";

/** "Open your mail app instead": the draft as a mail, in the person's mail app. */
function openMail() {
  const open = (nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined;
  const to = about()?.mail;
  if (!open || !to) return say("✗ No mail app can open from this Orrery: copy the message instead.");
  open(mailto(to, draft(), version(), system())).then(
    () => say("✓ Your mail app has the feedback message"),
    (e: unknown) => say(`✗ No mail app opened (${explain(e)}): copy the message instead.`),
  );
}

/** Opens the dialog; with sending off (`[feedback] url = ""`, or no `key` for the default service) the mail app. */
export function openFeedback() {
  screen.set(null);
  call<About>("feedback", { op: "about" }).then(
    (a) => {
      about.set(a ?? null);
      if (a && a.on === false) openMail();
      else feedbackOpen.set(true);
    },
    // An older host: the dialog still opens, and Send says it cannot.
    () => feedbackOpen.set(true),
  );
}

/** The kit's field label (`.o-label`), for the Kind's segments: `Field` draws it only over a text field. */
const Label = (p: { text: string }) => <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{p.text.toUpperCase()}</Text>;

export function Feedback() {
  cleanup(overlay());
  cleanup(escCloses(() => close()));
  const phase = signal<Phase>("editing");
  const failure = signal<Failure | null>(null);
  // A send's answer after Cancel (or a newer send) is not this dialog's any more.
  let turn = 0;
  const close = () => {
    turn++;
    feedbackOpen.set(false);
  };
  const set = (part: Partial<Draft>) => draft.set({ ...draft(), ...part });
  const locked = () => phase() === "sending";

  const send = () => {
    if (onSend(draft(), phase()) !== "send") return;
    const mine = ++turn;
    phase.set("sending");
    failure.set(null);
    call<Answer>("feedback", request(draft())).then(
      (a) => {
        if (mine !== turn) return;
        const next = after(a);
        phase.set(next.phase);
        failure.set(next.failure);
        if (next.phase !== "sent") return;
        draft.set(emptyDraft());
        say("✓ Feedback sent. Thank you.");
        setTimeout(() => mine === turn && close(), SENT_MS);
      },
      (e: unknown) => {
        if (mine !== turn) return;
        phase.set("failed");
        failure.set({ why: explain(e), fix: "Try again, or open your mail app instead." });
      },
    );
  };
  cleanup(keymap.bind({ "ctrl+enter": send }, { when: "always" }));

  const copy = () => {
    try {
      (nsh as any).Clipboard.writeText(plain(draft(), version(), system()));
      say("✓ Copied the message");
    } catch (e) {
      say(`✗ Not copied (${explain(e)})`);
    }
  };

  const out = () => phase() === "failed" || phase() === "offline";
  const why = () => missing(draft());
  // Made once: a field inside a conditional part would be built again (and lose its focus) as that part changes.
  // While sending, the fields keep what was sent: edits are not taken.
  const message = (
    <Field
      label="Message"
      multiline
      autoFocus
      value={draft().message}
      onChange={({ value }: any) => locked() || set({ message: value })}
      placeholder="What happened, or what would you like? Links are welcome; images are not."
      style={{ height: 120, paddingVertical: 8 }}
    />
  );
  const email = <Field label="Your email · optional" value={draft().email} onChange={({ value }: any) => locked() || set({ email: value })} placeholder="Only if you want an answer" />;
  const form = (
    <View style={{ gap: 12 }}>
      {out() && failure() ? (
        <View style={{ gap: 8 }}>
          <Notice kind={phase() === "offline" ? "at" : "er"} text={`Not sent: ${failure()!.why} ${failure()!.fix}`} />
          <View style={{ flexDirection: "row", gap: 8 }}>
            <Button text="Copy the message" icon="copy" size="sm" onPress={copy} />
            <Button text="Open your mail app instead" icon="external" size="sm" onPress={openMail} />
          </View>
        </View>
      ) : null}
      <View style={{ gap: 4 }}>
        <Label text="Kind" />
        <Toggle options={[...KINDS]} value={draft().kind} onChange={(kind) => locked() || set({ kind })} />
      </View>
      <View style={{ gap: 4 }}>
        {message}
        <View style={{ flexDirection: "row" }}>
          <Muted style={{ fontSize: 12, flexGrow: 1 }}>Enter: a new line · Ctrl+Enter: send</Muted>
          {counter(draft().message) ? <Muted style={{ fontSize: 12, fontFamily: ds.mono }}>{counter(draft().message)!}</Muted> : null}
        </View>
      </View>
      {email}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
        <Icon name="info" size={13} tone="d" />
        <Muted style={{ fontSize: 12, flexShrink: 1 }}>{`Sent with it: Orrery ${version() || "?"} · ${system() || "?"}. Nothing else: no file, no path, no session’s name.`}</Muted>
      </View>
    </View>
  );
  const sent = (
    <View style={{ alignItems: "center", gap: 6, paddingVertical: 18 }}>
      <Icon name="check-circle" size={28} tone="ok" />
      <Text style={{ fontSize: fs.body, fontWeight: "600", color: palette.ink }}>Sent. Thank you.</Text>
      <Muted style={{ fontSize: 13 }}>It reached the Orrery team. If you left your email, the answer comes there.</Muted>
    </View>
  );
  return (
    <Modal
      title="Send feedback"
      size="sm"
      onClose={close}
      footer={
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Button text={phase() === "sent" ? "Close" : "Cancel"} onPress={close} />
          {phase() === "sent" ? null : locked() ? (
            <Button text="Sending…" kind="primary" disabled />
          ) : (
            <View tooltip={tip(why() ?? undefined)}>
              <Button text={out() ? "Try again" : "Send"} icon={out() ? "refresh" : "send"} kind="primary" disabled={!!why()} onPress={send} />
            </View>
          )}
        </View>
      }
    >
      {phase() === "sent" ? sent : form}
    </Modal>
  );
}
