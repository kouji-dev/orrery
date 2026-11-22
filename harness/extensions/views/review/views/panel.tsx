// The Review tab: the agent's diff one hunk at a time, a comment per hunk, and the comments sent to the agent as
// one message. n/p move through the hunks of every file, c writes the comment on this one (enter keeps it, escape
// drops the edit), x removes it, s sends them all, r reads the diff again. Nothing is written to a file.

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { cleanup, computed, DiffView, effect, Input, keymap, signal, Text, View } from "@getorrery/app/ui";
import { commentOn, flatten, hunkPatch, loadDiff, sendReview, setComment, type Comment, type Diff } from "./review";

export default function Review() {
  const diff = signal<Diff | undefined>(undefined);
  const at = signal(0);
  const comments = signal<Comment[]>([]);
  const editing = signal(false);
  const draft = signal("");
  const problem = signal<{ why: string; fix: string } | undefined>(undefined);

  // A tab view is the focused tab while it is seen: keep the agent focused last (else the first).
  let last: Agent | undefined;
  const agent = () => (last = focused() ?? last ?? agents()[0]);
  const hunks = () => {
    const d = diff();
    return d?.ok ? flatten(d.files) : [];
  };
  const current = () => hunks()[at()];

  const load = async () => {
    const a = agent();
    if (!a) return;
    diff.set(await loadDiff(a.cwd));
    at.set(Math.min(at(), Math.max(0, hunks().length - 1)));
  };

  // A string: the diff is read again when the folder changes, not on every change of the tabs.
  const cwd = computed(() => agent()?.cwd);
  effect(() => {
    cwd();
    void load();
  });

  const save = () => {
    const h = current();
    if (h) comments.set(setComment(comments(), h.file, h.hunk, draft()));
    editing.set(false);
  };

  cleanup(
    keymap.bind(
      {
        n: () => at.update((i) => Math.min(hunks().length - 1, i + 1)),
        p: () => at.update((i) => Math.max(0, i - 1)),
        c: () => {
          const h = current();
          if (!h) return;
          draft.set(commentOn(comments(), h.file, h.hunk)?.text ?? "");
          editing.set(true);
        },
        x: () => {
          const h = current();
          if (h) comments.set(setComment(comments(), h.file, h.hunk, ""));
        },
        s: async () => {
          const a = agent();
          if (!a || comments().length === 0) return;
          const r = await sendReview(a.id, comments());
          if (!r.ok) return problem.set(r);
          problem.set(undefined);
          notify(`Review sent to ${a.name}: ${comments().length} comment(s).`);
          comments.set([]);
        },
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => editing.set(false), { when: "always" }));

  return <View style={{ flexGrow: 1, flexDirection: "column" }}>{body()}</View>;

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
    const untracked = d.untracked.length ? <Text>{`New, not in the diff until added: ${d.untracked.join(", ")}`}</Text> : null;
    const h = current();
    if (!h)
      return (
        <View>
          <Text>No changes since the last commit.</Text>
          {untracked}
        </View>
      );
    const mine = commentOn(comments(), h.file, h.hunk);
    const name = h.file.from ? `${h.file.from} → ${h.file.path}` : h.file.path;
    return (
      <View style={{ flexGrow: 1, flexDirection: "column" }}>
        <Text>{`Hunk ${at() + 1}/${hunks().length} · ${name}`}</Text>
        {h.file.binary ? (
          <Text>Binary file: no lines to show.</Text>
        ) : (
          <DiffView style={{ flexGrow: 1 }} patch={hunkPatch(h.file, h.hunk)} layout="unified" indicators="classic" softWrap />
        )}
        {editing() ? (
          <Input value={draft()} onChange={({ value }: { value: string }) => draft.set(value)} onSubmit={save} placeholder="Your comment on this hunk" autoFocus />
        ) : (
          <Text>{mine ? `✎ ${mine.text}` : "No comment on this hunk."}</Text>
        )}
        {problem() ? <Text>{`✗ ${problem()!.why} ${problem()!.fix}`}</Text> : null}
        {untracked}
        <Text>{`${comments().length} comment(s) · n/p hunk · c comment · x remove · s send · r refresh`}</Text>
      </View>
    );
  }
}
