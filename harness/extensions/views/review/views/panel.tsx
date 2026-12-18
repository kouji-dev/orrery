// The Review tab: the agent's diff one hunk at a time, a comment per hunk, kept in a queue per agent, and sent to
// the agent as one message. n/p move through the hunks of every file, c writes the comment on this one (enter keeps
// it, escape drops the edit), x removes it, s sends this agent's, f opens Feedback (every agent's queued comments:
// j/k pick one, x removes it, d discards its agent's (asked first: y discards, n or esc cancels), o writes that agent's note, enter sends each agent its own,
// esc closes), r reads the diff again (it also reads again when a file changes, while shown). Nothing is written to a file.

import { agents, desk, followed, live, notify } from "@getorrery/app";
import { cleanup, computed, desktop, DiffView, effect, Input, keymap, Modal, signal, Text, View } from "@getorrery/app/ui";
import DesktopReview from "./desktop";
import { registerActions } from "./actions";
import {
  commentOn,
  discardQuestion,
  flatten,
  hunkPatch,
  loadDiff,
  moved,
  NEW_MAX,
  PER_MESSAGE,
  putAgent,
  queuedCount,
  readQueue,
  restoreQueue,
  saveQueue,
  sendQueue,
  serveComment,
  serveDiscard,
  setComment,
  WORKTREE_WATCH,
  type Comment,
  type Diff,
  type Problem,
  type Queued,
} from "./review";

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
// The shell's refusals are lower case without a stop: read as two sentences.
const said = (p: Problem) => `${cap(p.why).replace(/\.?$/, ".")} ${cap(p.fix).replace(/\.?$/, ".")}`;
const who = (q: Queued) => ({ id: q.agent, name: q.name, cwd: q.cwd, machine: q.machine });

// Served as the module loads: the app loads every installed view at start, shown or not, so other views can comment
// and the card can discard before Review's tab is ever opened.
serveDiscard();
serveComment();
// The queue kept from the last run, published once it arrives with the app's first answer.
effect(() => void restoreQueue());

export default function Review() {
  registerActions(); // before the desktop branch: an agent's commands are the same in both drawings
  if (desktop) return <DesktopReview />;
  const diff = signal<Diff | undefined>(undefined);
  const at = signal(0);
  // What the input writes: this hunk's comment, or the note of the agent picked in Feedback.
  const editing = signal<"comment" | "note" | false>(false);
  const draft = signal("");
  const problems = signal<Record<string, Problem>>({});
  const feedback = signal(false);
  const pick = signal(0);
  /** The agent whose queued comments `d` asks to discard. */
  const asking = signal<string | undefined>(undefined);

  // A tab view is the focused tab while it is seen: keep the agent focused last (else the first).
  const agent = followed;
  const hunks = () => {
    const d = diff();
    return d?.ok ? flatten(d.files) : [];
  };
  const current = () => hunks()[at()];
  const comments = () => readQueue()[agent()?.id ?? ""]?.comments ?? [];
  const setMine = (cs: Comment[]) => {
    const a = agent();
    if (a) saveQueue(putAgent(readQueue(), a, cs, readQueue()[a.id]?.note ?? ""));
  };
  // Feedback's rows: every queued comment, with its agent.
  const rows = () => Object.values(readQueue()).flatMap((q) => q.comments.map((c) => ({ q, c })));
  const picked = () => rows()[Math.min(pick(), rows().length - 1)];

  // A string: the diff is read again when the folder changes, not on every change of the tabs; and when a file of it
  // changes, while the tab is shown (`live`, as the desktop's).
  const cwd = computed(() => agent()?.cwd);
  const follow = live(
    cwd,
    loadDiff,
    (d) => {
      diff.set(d);
      at.set(Math.min(at(), Math.max(0, hunks().length - 1)));
    },
    WORKTREE_WATCH,
  );
  const load = follow.now;
  cleanup(follow.stop);
  effect(() => follow.sync(cwd(), desk.self.shown()));

  const save = () => {
    const h = current();
    const r = picked();
    if (editing() === "comment" && h) setMine(setComment(comments(), h.file, h.hunk, draft()));
    if (editing() === "note" && r) saveQueue(putAgent(readQueue(), who(r.q), r.q.comments, draft()));
    editing.set(false);
  };

  const send = async (only?: string[]) => {
    const d = diff();
    const a = agent();
    const r = await sendQueue(a && d?.ok ? { [a.id]: d.files } : {}, only);
    problems.update((p) => {
      const next = { ...p };
      for (const id of only ?? Object.keys(p)) delete next[id];
      return { ...next, ...r.problems };
    });
    if (r.sent) notify(`Review sent: ${r.sent} comment(s).`);
    if (!Object.keys(r.problems).length && !only && !queuedCount(readQueue())) feedback.set(false);
  };

  cleanup(
    keymap.bind(
      {
        n: () => (asking() ? asking.set(undefined) : feedback() ? undefined : at.update((i) => Math.min(hunks().length - 1, i + 1))),
        p: () => (feedback() ? undefined : at.update((i) => Math.max(0, i - 1))),
        j: () => feedback() && pick.update((i) => Math.min(rows().length - 1, i + 1)),
        k: () => feedback() && pick.update((i) => Math.max(0, i - 1)),
        c: () => {
          const h = current();
          if (feedback() || !h) return;
          draft.set(commentOn(comments(), h.file, h.hunk)?.text ?? "");
          editing.set("comment");
        },
        o: () => {
          const r = picked();
          if (!feedback() || !r) return;
          draft.set(r.q.note);
          editing.set("note");
        },
        x: () => {
          if (feedback()) {
            const r = picked();
            if (r) saveQueue(putAgent(readQueue(), who(r.q), r.q.comments.filter((c) => c !== r.c), r.q.note));
            return;
          }
          const h = current();
          if (h) setMine(setComment(comments(), h.file, h.hunk, ""));
        },
        d: () => {
          // Asks first: y discards, n or esc cancels.
          const r = picked();
          if (!feedback() || !r) return;
          asking.set(r.q.agent);
        },
        y: () => {
          const id = asking();
          if (!id) return;
          asking.set(undefined);
          const q = { ...readQueue() };
          delete q[id];
          saveQueue(q);
        },
        f: () => {
          pick.set(0);
          feedback.update((v) => !v);
        },
        enter: () => feedback() && void send(),
        s: () => {
          const a = agent();
          if (!feedback() && a && comments().length) void send([a.id]);
        },
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => (asking() ? asking.set(undefined) : editing() ? editing.set(false) : feedback.set(false)), { when: "always" }));

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{feedback() ? dialog() : body()}</View>;

  function input(placeholder: string) {
    return <Input value={draft()} onChange={({ value }: { value: string }) => draft.set(value)} onSubmit={save} placeholder={placeholder} autoFocus />;
  }

  function body() {
    if (!agent()) return <Text>Open an agent to review its changes.</Text>;
    const d = diff();
    if (!d) return <Text>Reading the diff…</Text>;
    if (!d.ok)
      return (
        <View>
          <Text>{d.why}</Text>
          <Text>{d.fix}</Text>
        </View>
      );
    const untracked = d.untracked.length ? <Text>{`New files not shown (past the first ${NEW_MAX}, or unreadable): ${d.untracked.join(", ")}`}</Text> : null;
    const h = current();
    const total = queuedCount(readQueue());
    if (!h)
      return (
        <View>
          <Text>No changes since the last commit.</Text>
          {untracked}
          {total ? <Text>{`${total} comment(s) queued · f feedback`}</Text> : null}
        </View>
      );
    const mine = commentOn(comments(), h.file, h.hunk);
    const name = h.file.from ? `${h.file.from} → ${h.file.path}` : h.file.path;
    const problem = problems()[agent()!.id];
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <Text>{`Hunk ${at() + 1}/${hunks().length} · ${name}`}</Text>
        {h.file.binary ? (
          <Text>Binary file: no lines to show.</Text>
        ) : (
          <DiffView style={{ flexGrow: 1 }} patch={hunkPatch(h.file, h.hunk)} layout="unified" indicators="classic" softWrap />
        )}
        {editing() === "comment" ? input("Your comment on this hunk") : <Text>{mine ? `✎ ${mine.text}` : "No comment on this hunk."}</Text>}
        {problem ? <Text>{`✗ ${said(problem)}`}</Text> : null}
        {untracked}
        <Text>{`${comments().length} here · ${total} queued · n/p hunk · c comment · x remove · s send · f feedback · r refresh`}</Text>
      </View>
    );
  }

  /** Feedback: every agent's queued comments, one line each, the picked one marked. */
  function dialog() {
    const qs = Object.values(readQueue());
    const n = queuedCount(readQueue());
    const sel = picked();
    const d = diff();
    const here = agent();
    return (
      <Modal title={`Feedback · ${n} comment(s) · ${qs.length} agent(s)`} onClose={() => feedback.set(false)}>
        {qs.length ? null : <Text> ○ Nothing queued. Press c on a hunk to write a comment.</Text>}
        {qs.map((q) => {
          const live = agents().find((a) => a.id === q.agent);
          const state = !live ? " · closed" : live.state === "exited" ? " · exited" : "";
          const problem = problems()[q.agent];
          const files = here?.id === q.agent && d?.ok ? d.files : undefined;
          return (
            <View style={{ flexDirection: "column" }}>
              <Text style={{ fontWeight: "700" }}>{` ● ${q.name} (${q.comments.length})${state}`}</Text>
              {problem ? <Text>{`   ✗ ${said(problem)}`}</Text> : null}
              {q.comments.length > PER_MESSAGE ? <Text>{`   ${PER_MESSAGE} go in one message: ${q.comments.length - PER_MESSAGE} stay queued.`}</Text> : null}
              {q.comments.map((c) => {
                const mark = sel?.c === c ? "›" : " ";
                return (
                  <View style={{ flexDirection: "column" }}>
                    <Text>{` ${mark} ${c.path} · ${c.where} → ${c.text}`}</Text>
                    {c.quote ? <Text>{`     “${c.quote.slice(0, 70)}”`}</Text> : null}
                    {files && moved(c, files) ? <Text>{"     ! the line moved or changed"}</Text> : null}
                  </View>
                );
              })}
              {editing() === "note" && sel?.q.agent === q.agent ? input(`Overall note to ${q.name}`) : q.note ? <Text>{`   note: ${q.note}`}</Text> : null}
            </View>
          );
        })}
        {asking() && readQueue()[asking()!] ? <Text>{` ${discardQuestion(readQueue()[asking()!]).title} y discard · n or esc cancel`}</Text> : null}
        <Text>{" j/k pick · x remove · d discard agent · o note · enter OK: each agent its comments as one message · esc cancel"}</Text>
      </Modal>
    );
  }
}
