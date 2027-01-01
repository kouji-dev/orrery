// The comments of every session as this window knows them (decision 0217, proposed): read from the host once at the
// start and each time the window comes to the front (another window may have written), then kept by what it says
// changed. The rules are `threads.ts`'s. Nothing asks again on a clock. What each session's agent did since a send is
// worked out here from its mark, and kept nowhere.
import { batch, computed, effect, signal, untracked } from "nsh";
import { alive, say, type Tab } from "app/state.js";
import { call, explain, on } from "app/orrery.js";
import { windowActive } from "app/caret.js";
import { sendText } from "app/panels.js";
import { machineAway, markOf, tabOf } from "./bits.js";
import { boot } from "./boot.js";
import { loaded, sessionOfId, sessions } from "./sessions.js";
import { changed, entryOf, followRuns, inOrder, restsSince, sameIds, sendTitle, plural, type Entry, type Left, type Problem, type Rests, type Runs, type Thread } from "./threads.js";

const all = signal<Entry[]>([]);
/** What each session did since this window saw it, by its id. */
const runs = signal<Runs>(new Map());
const rests: Rests = (session, at) => restsSince(runs().get(session), at);
export const problems = signal<Problem[]>([]);
export const left = signal<Left[]>([]);

/** What a session is called now, whether this window's list holds it (by its id, so a rename is followed), and where its agent stopped. */
const known = (e: Entry): Entry => {
  const s = sessionOfId(e.session);
  return entryOf(e.session, s?.name ?? e.name, loaded() ? !!s : e.listed, e.threads, rests);
};
/** Every session with a comment, the newest one's first. */
export const entries = computed<Entry[]>(() => inOrder(all().map(known)));
export const entryFor = (session: string | undefined): Entry | undefined => entries().find((e) => e.session === session);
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
  effect(() => {
    // Before the terminals are listed every session reads as stopped.
    if (boot().phase !== "ready") return;
    const now = sessions().flatMap((s) => {
      const state = markOf(s.name);
      return s.id ? [{ id: s.id, state: state === "stopped" && machineAway(s.machine) ? "away" : state }] : [];
    });
    untracked(() => {
      const next = followRuns(runs(), now, Date.now());
      if (next !== runs()) runs.set(next);
    });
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

/** How long an agent has after a send to show that it works. */
const SILENT_MS = 10_000;
const silent = signal<ReadonlySet<string>>(new Set());
/** The agent of `session` was sent something and shows nothing but that it runs: this window cannot tell when it stops. */
export const isSilent = (session: string): boolean => silent().has(session) && !!runs().get(session)?.silent;
const listen = (session: string) =>
  setTimeout(() => {
    const run = untracked(runs).get(session);
    if (run?.state === "running" && run.silent) silent.update((s) => new Set(s).add(session));
  }, SILENT_MS);

/** One thread, and the session it goes to. */
type One = { thread: string; to: string };
/** `carried`: how many of `comments` another agent wrote or was sent, beside what waited. None from an older host. */
type Composed = { text: string; comments: string[]; carried?: number; threads: number; left: number };
const compose = (session: string, one?: One) => call<Composed>("threads", { op: "compose", session, ...one });

/** The sessions a send is on its way to, its question included. */
const sending = new Set<string>();
/** Why the last send did not go: the list and the card say it, since the strip's line is short and under them. */
export const notSent = signal<{ session: string; text: string } | null>(null);
const failed = (session: string, text: string) => (notSent.set({ session, text }), say(`✗ ${text}`));

/**
 * Sends a session what waits for it, after the one question every sent text goes through: the whole message, no
 * "Always". Asked again right before typing: when another window or an extension wrote meanwhile, the question comes
 * back with the new message and nothing is typed. `one`: that thread alone, to the session it names. `again`: that
 * second question.
 */
export async function sendComments(session: string, one?: One, again = false): Promise<void> {
  const to = one?.to ?? session;
  const s = sessionOfId(to);
  if (!again && sending.has(to)) return say(`✗ A send to ${s?.name ?? "this session"} is on its way: wait for it, then send`);
  const over = () => void sending.delete(to);
  sending.add(to);
  notSent.set(null);
  const t = s && runningTab(s.name);
  if (!s || !t) return over(), say(`✗ ${s?.name ?? "This session"} is stopped: start it, then send`);
  try {
    const c = await compose(session, one);
    if (!c.comments.length) return over(), say(`Nothing waits to be sent to ${s.name}`);
    const n = c.comments.length - (c.carried ?? 0);
    sendText(
      "Comments",
      t,
      c.text,
      (r) => {
        if (r.ok) {
          listen(to);
          return void call("threads", { op: "sent", session, comments: c.comments, to })
            .then(
              () => say(`✓ Sent ${one ? "this thread" : plural(n, "comment")} to ${s.name}`),
              (e) => say(one ? `✗ ${s.name} got the thread, but it is not marked as sent, so its answer is refused. Send it again: ${explain(e)}` : `✗ ${s.name} got the comments, but they still read “to send”: ${explain(e)}`),
            )
            .then(over);
        }
        if (r.changed) return void sendComments(session, one, true);
        over();
        if (!r.declined) failed(session, `Not sent: ${r.refused.why}. ${r.refused.fix.replace(/^./, (c) => c.toUpperCase())}.`);
      },
      false,
      {
        own: {
          title: one ? `Send this thread to ${s.name}?` : sendTitle(s.name, n, c.left),
          says: again ? "A comment was added or changed since you read this. This is the message now:" : `Orrery types this into ${s.name}, then presses Enter:`,
          after: !c.left ? undefined : one ? `${plural(c.left, "older comment")} of it ${c.left === 1 ? "is" : "are"} not sent: one message holds 20,000 characters.` : `The other ${c.left} ${c.left === 1 ? "stays" : "stay"} to send: send again after this.`,
          same: () => compose(session, one).then((now) => sameIds(now.comments, c.comments) && now.text === c.text),
        },
      },
    );
  } catch (e) {
    over();
    failed(session, `Not sent: ${explain(e)}`);
  }
}
