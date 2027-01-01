// "Describe it with your agent" (decision 0223): who is offered it, and the one question before their first. Nothing is
// sent before the yes; what is written, and what is said of it, is `session-menu.tsx`'s `writeAgain`.
import { cleanup, signal } from "nsh";
import { call, explain } from "app/orrery.js";
import { say } from "app/state.js";
import { pickable, type Status } from "./agent-ask.js";
import { escCloses, launchers } from "./bits.js";
import { AgentAskFirst } from "./screens/agent-ask-first.js";
import { takeWrites, writes } from "./session-menu.js";
import { overlay } from "./shell.js";
import { saveRefusal } from "./trouble.js";

/** Whether a menu offers it: undefined, no agent here can; `first`: the person never said yes, so the press asks. No program runs for it. */
export const agentOffer = (): { first: boolean } | undefined =>
  writes() ? { first: false } : launchers().some((l) => l.asks && l.found && !l.workspace) ? { first: true } : undefined;

/** The question that is open, and what its yes was pressed for. */
export const describeFirst = signal<{ status: () => Status; go: () => Promise<void> } | null>(null);

/** The yes is given, with `lines` saved: what may write is read, then `go`. Not read, `lines` stands, or `write` would drop an answer already paid for. */
async function given(lines: string | undefined, go: () => Promise<void>) {
  let failed = "";
  const a = await call<{ writes?: unknown }>("about").catch((e) => ((failed = explain(e)), null));
  takeWrites(a?.writes ?? lines ?? "finish");
  await go();
  if (failed) say(`✗ Orrery's settings could not be read: ${failed}. Reopen the window to read them again.`);
}

/** The press: `go` now, or after the person's first yes. */
export async function describeWith(go: () => Promise<void>): Promise<void> {
  if (writes()) return void go();
  const no = saveRefusal();
  if (no) return say(`✗ ${no}`);
  try {
    const status = signal(await call<Status>("ask.status", { check: false }));
    const wrong = status().trouble;
    if (wrong) return say(`✗ ${wrong}`);
    // Said yes already: `about` did not answer yet, or another window asked.
    if (status().on) return void given(status().lines, go);
    if (!pickable(status()).length) return say("✗ No agent here can describe it: install Claude Code, or type a description.");
    describeFirst.set({ status, go });
    // Open: who is here, and whose account pays, as Settings asks it.
    status.set(await call<Status>("ask.status", { check: true }).catch(() => status()));
  } catch (e) {
    say(`✗ ${explain(e)}`);
  }
}

/** Over the window (`main.tsx`). Its yes writes what it was pressed for, with no second press. */
export function DescribeFirst() {
  const { status, go } = describeFirst()!;
  cleanup(overlay());
  const close = () => describeFirst.set(null);
  cleanup(escCloses(close, true));
  return <AgentAskFirst status={status} when="never" onClose={close} onYes={(when) => (close(), void given(when, go))} />;
}
