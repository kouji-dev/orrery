// The comments of every session as this window knows them (decision 0217, proposed): read from the host once at the
// start and each time the window comes to the front (another window may have written), then kept by what it says
// changed. The rules are `threads.ts`'s. Nothing asks again on a clock.
import { batch, computed, effect, signal, untracked } from "nsh";
import { alive, say, type Tab } from "app/state.js";
import { call, explain, on } from "app/orrery.js";
import { windowActive } from "app/caret.js";
import { sendText } from "app/panels.js";
import { tabOf } from "./bits.js";
import { loaded, sessionOfId } from "./sessions.js";
import { changed, entryOf, inOrder, sameIds, sendTitle, plural, type Entry, type Left, type Problem, type Thread } from "./threads.js";

const all = signal<Entry[]>([]);
export const problems = signal<Problem[]>([]);
export const left = signal<Left[]>([]);

/** What a session is called now, and whether this window's list holds it: by its id, so a rename is followed. */
const known = (e: Entry): Entry => {
  const s = sessionOfId(e.session);
  return { ...e, name: s?.name ?? e.name, listed: loaded() ? !!s : e.listed };
};
/** Every session with a comment, the newest one's first. */
export const entries = computed<Entry[]>(() => inOrder(all().map(known)));
export const entryFor = (session: string | undefined): Entry | undefined => {
  const e = session ? all().find((x) => x.session === session) : undefined;
  return e && known(e);
};
export const threadIn = (session: string, id: string): Thread | undefined => all().find((e) => e.session === session)?.threads.find((t) => t.id === id);

type Listed = { sessions?: Entry[]; problems?: Problem[]; left?: Left[] };
/** An older host has no comments: it refuses, and nothing shows. */
const read = () =>
  call<Listed | null>("threads", { op: "list" }).then(
    (r) =>
      batch(() => {
        all.set((r?.sessions ?? []).map((e) => entryOf(e.session, e.name, e.listed, e.threads ?? [])));
        problems.set(r?.problems ?? []);
        left.set(r?.left ?? []);
      }),
    () => undefined,
  );

type Changed = { session: string | null; threads?: Thread[]; gone?: string[]; problems?: Problem[]; left?: Left[] };
/** Called once, by the shell. */
export function watchThreads() {
  effect(() => {
    if (windowActive()) untracked(() => void read());
  });
  on("threads.changed", (c: Changed) =>
    batch(() => {
      if (c?.problems) problems.set(c.problems);
      if (c?.left) left.set(c.left);
      if (!c?.session) return;
      const was = all().find((e) => e.session === c.session);
      const s = sessionOfId(c.session);
      all.set(changed(all(), c.session, c.threads ?? [], c.gone ?? [], { name: s?.name ?? was?.name ?? c.session, listed: !!s }));
    }),
  );
}

/** Its terminal, or Orrery's own agent, while it runs. */
export const runningTab = (name: string): Tab | undefined => {
  const t = tabOf(name);
  return t && alive(t.status()) ? t : undefined;
};

type Composed = { text: string; comments: string[]; threads: number; left: number };
const compose = (session: string) => call<Composed>("threads", { op: "compose", session });

/** The sessions a send is on its way for, its question included. */
const sending = new Set<string>();
/** Why the last send did not go: the list says it over its rows, since the strip's line is short and under it. */
export const notSent = signal<{ session: string; text: string } | null>(null);
const failed = (session: string, text: string) => (notSent.set({ session, text }), say(`✗ ${text}`));

/**
 * Sends a session what waits for it, after the one question every sent text goes through: the whole message, no
 * "Always". Asked again right before typing: when another window or an extension wrote meanwhile, the question comes
 * back with the new message and nothing is typed. `again`: that second question.
 */
export async function sendComments(session: string, again = false): Promise<void> {
  const s = sessionOfId(session);
  if (!again && sending.has(session)) return say(`✗ A send to ${s?.name ?? "this session"} is on its way: wait for it, then send`);
  const over = () => void sending.delete(session);
  sending.add(session);
  notSent.set(null);
  const t = s && runningTab(s.name);
  if (!s || !t) return over(), say(`✗ ${s?.name ?? "This session"} is stopped: start it, then send`);
  try {
    const c = await compose(session);
    if (!c.comments.length) return over(), say(`Nothing waits to be sent to ${s.name}`);
    sendText(
      "Comments",
      t,
      c.text,
      (r) => {
        if (r.ok)
          return void call("threads", { op: "sent", session, comments: c.comments, to: session })
            .then(
              () => say(`✓ Sent ${plural(c.comments.length, "comment")} to ${s.name}`),
              (e) => say(`✗ ${s.name} got the comments, but they still read “to send”: ${explain(e)}`),
            )
            .then(over);
        if (r.changed) return void sendComments(session, true);
        over();
        if (!r.declined) failed(session, `Not sent: ${r.refused.why}. ${r.refused.fix.replace(/^./, (c) => c.toUpperCase())}.`);
      },
      false,
      {
        own: {
          title: sendTitle(s.name, c.comments.length, c.left),
          says: again ? "A comment was added or changed since you read this. This is the message now:" : `Orrery types this into ${s.name}, then presses Enter:`,
          after: c.left ? `The other ${c.left} ${c.left === 1 ? "stays" : "stay"} to send: send again after this.` : undefined,
          same: () => compose(session).then((now) => sameIds(now.comments, c.comments) && now.text === c.text),
        },
      },
    );
  } catch (e) {
    over();
    failed(session, `Not sent: ${explain(e)}`);
  }
}
