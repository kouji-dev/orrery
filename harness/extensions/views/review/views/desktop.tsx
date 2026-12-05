// The Review tab on the desktop: the changed files, the picked file's diff with a comment under any line (a press
// on its number, or the + beside it), the focused agent's queued comments with an overall note (the board's
// Review card), and Feedback: every agent's queued comments, each agent sent its own as one message. Same diff,
// comments, queue and message as the terminal's (`./review`).

import { agents, focused, notify, type Agent } from "@getorrery/app";
import {
  Badge,
  Button,
  cleanup,
  Close,
  computed,
  DiffView,
  ds,
  effect,
  Empty,
  Field,
  Icon,
  IconButton,
  keymap,
  Modal,
  Notice,
  palette,
  Scroll,
  signal,
  Text,
  Toggle,
  View,
} from "@getorrery/app/ui";
import {
  counts,
  filePatch,
  lineOfComment,
  loadDiff,
  moved,
  PER_MESSAGE,
  putAgent,
  queuedCount,
  readQueue,
  saveQueue,
  sendQueue,
  setLineComment,
  type Comment,
  type Diff,
  type FilePatch,
  type Problem,
  type Queued,
  type Side,
} from "./review";

const name = (p: string) => p.slice(p.lastIndexOf("/") + 1);
const dir = (p: string) => p.slice(0, Math.max(0, p.lastIndexOf("/") + 1));
const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const byFile = (cs: Comment[]) => {
  const m = new Map<string, Comment[]>();
  for (const c of cs) m.set(c.path, [...(m.get(c.path) ?? []), c]);
  return m;
};
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
// The shell's refusals are lower case without a stop: read as two sentences.
const said = (p: Problem) => `${cap(p.why).replace(/\.?$/, ".")} ${cap(p.fix).replace(/\.?$/, ".")}`;
const lineLabel = (c: Comment) => {
  const at = lineOfComment(c);
  return at ? `${at.side === "old" ? "−" : ""}:${at.line + 1}` : "hunk";
};

export default function DesktopReview() {
  const diff = signal<Diff | undefined>(undefined);
  const picked = signal("");
  const draft = signal<{ side: Side; line: number; text: string } | undefined>(undefined);
  const split = signal(false);
  const problems = signal<Record<string, Problem>>({});
  const sending = signal(false);
  const feedback = signal(false);
  // Other agents' diffs, read when Feedback opens, to say which comments' lines moved.
  const diffs = signal<Record<string, FilePatch[] | undefined>>({});

  let last: Agent | undefined;
  const agent = () => (last = focused() ?? last ?? agents()[0]);
  const files = () => {
    const d = diff();
    return d?.ok ? d.files : [];
  };
  const file = () => files().find((f) => f.path === picked()) ?? files()[0];
  const mine = () => readQueue()[agent()?.id ?? ""];
  const comments = () => mine()?.comments ?? [];
  const note = () => mine()?.note ?? "";
  const setMine = (cs: Comment[], n = note()) => {
    const a = agent();
    if (a) saveQueue(putAgent(readQueue(), a, cs, n));
  };

  const load = async () => {
    const a = agent();
    if (!a) return;
    diff.set(await loadDiff(a.cwd));
  };
  const cwd = computed(() => agent()?.cwd);
  effect(() => {
    cwd();
    void load();
  });

  const keep = () => {
    const d = draft();
    const f = file();
    if (d && f) setMine(setLineComment(comments(), f, d.side, d.line, d.text));
    draft.set(undefined);
  };
  const begin = (side: Side, line: number) => {
    const f = file();
    if (!f) return;
    const had = comments().find((c) => c.path === f.path && c.header === `L:${side}:${line}`);
    draft.set({ side, line, text: had?.text ?? "" });
  };
  /** The diff each queued agent's comments are checked against: the focused agent's as shown, others' read now. */
  const diffOf = (q: Queued) => (q.agent === agent()?.id ? files() : diffs()[q.agent]);
  const openFeedback = async () => {
    feedback.set(true);
    const here = agent();
    for (const q of Object.values(readQueue())) {
      // exec runs on the focused agent's machine: an agent on another one is not checked.
      if (q.agent === here?.id || q.machine !== here?.machine) continue;
      const d = await loadDiff(q.cwd);
      diffs.update((m) => ({ ...m, [q.agent]: d.ok ? d.files : undefined }));
    }
  };
  const send = async (only?: string[]) => {
    if (sending()) return;
    sending.set(true);
    const all = Object.fromEntries(Object.values(readQueue()).map((q) => [q.agent, diffOf(q)]));
    const r = await sendQueue(all, only);
    sending.set(false);
    problems.update((p) => {
      const next = { ...p };
      for (const id of only ?? Object.keys(p)) delete next[id];
      return { ...next, ...r.problems };
    });
    if (r.sent) notify(`Review sent: ${plural(r.sent, "comment")}.`);
    if (!Object.keys(r.problems).length && !only && !queuedCount(readQueue())) feedback.set(false);
  };
  const discard = (id: string) => {
    const q = { ...readQueue() };
    delete q[id];
    saveQueue(q);
    problems.update((p) => {
      const { [id]: _, ...rest } = p;
      return rest;
    });
  };

  cleanup(keymap.bind({ r: () => void load(), enter: () => (feedback() ? void send() : undefined) }, { when: "notEditing" }));
  cleanup(keymap.bind("escape", () => (draft() ? draft.set(undefined) : feedback.set(false)), { when: "always" }));

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.bg }}>
      {header()}
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "row", minHeight: 0 }}>{body()}</View>
      {queue()}
      {feedback() ? dialog() : null}
    </View>
  );

  function header() {
    const fs = files();
    const total = fs.reduce((t, f) => {
      const c = counts(f);
      return { added: t.added + c.added, deleted: t.deleted + c.deleted };
    }, { added: 0, deleted: 0 });
    const n = queuedCount(readQueue());
    return (
      <View style={{ flexDirection: "row", alignItems: "center", height: 40, gap: 10, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Icon name="feedback" size={14} />
        <Text style={{ fontWeight: "600", color: palette.ink }}>Review</Text>
        {fs.length ? (
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
            {`${plural(fs.length, "file")} · `}
            <Text style={{ color: palette.ok }}>{`+${total.added}`}</Text>
            <Text style={{ color: palette.er }}>{` −${total.deleted}`}</Text>
          </Text>
        ) : null}
        <View style={{ flexGrow: 1 }} />
        {fs.length ? <Toggle options={["Unified", "Split"]} value={split() ? "Split" : "Unified"} onChange={(v) => split.set(v === "Split")} /> : null}
        <View style={{ flexDirection: "row", alignItems: "center", gap: 4 }}>
          <IconButton icon="feedback" title="Feedback · queued review comments" active={feedback()} onPress={() => void openFeedback()} />
          {n ? <Badge text={String(n)} tint="ac" /> : null}
        </View>
        <IconButton icon="↻" title="Read the diff again" onPress={() => void load()} />
      </View>
    );
  }

  function quiet(text: string, action?: any) {
    return (
      <View style={{ flexGrow: 1, padding: 24, gap: 12, alignItems: "flex-start" }}>
        <Text style={{ color: palette.d }}>{text}</Text>
        {action ?? null}
      </View>
    );
  }

  function body() {
    if (!agent()) return quiet("Open an agent to review its changes.");
    const d = diff();
    if (!d) return quiet("Reading the diff…");
    if (!d.ok)
      return (
        <View style={{ flexGrow: 1, padding: 16, gap: 10, alignItems: "flex-start" }}>
          <Notice kind="er" text={d.why} />
          <Text style={{ color: palette.d2 }}>{d.fix}</Text>
          <Button text="Read again" onPress={() => void load()} />
        </View>
      );
    const n = d.untracked.length;
    const untracked = n ? <Notice kind="info" text={n === 1 ? `${d.untracked[0]} is new: not in the diff until added.` : `${n} new files: not in the diff until added.`} /> : null;
    if (!d.files.length)
      return (
        <View style={{ flexGrow: 1, padding: 24, gap: 12, alignItems: "flex-start" }}>
          <Text style={{ color: palette.d }}>No changes since the last commit.</Text>
          {untracked}
        </View>
      );
    const f = file()!;
    return (
      <View style={{ flexGrow: 1, flexDirection: "row", minHeight: 0 }}>
        {/* Gives way first in a narrow pane: the diff keeps the room. */}
        <View style={{ flexBasis: 240, flexShrink: 1, minWidth: 120, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
            <View style={{ flexDirection: "column", paddingVertical: 4 }}>{d.files.map((x) => fileRow(x, x.path === f.path))}</View>
          </Scroll>
          {untracked ? <View style={{ padding: 8 }}>{untracked}</View> : null}
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
          <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 6, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
            <Icon name="file" size={14} />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>
              {f.from ? `${f.from} → ${f.path}` : f.path}
            </Text>
            <View style={{ flexGrow: 1 }} />
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.dd }}>Click a line number to comment</Text>
          </View>
          {f.binary ? quiet("Binary file: no lines to show.") : fileDiff(f)}
        </View>
      </View>
    );
  }

  function fileRow(f: FilePatch, on: boolean) {
    const c = counts(f);
    const n = comments().filter((x) => x.path === f.path).length;
    return (
      <View
        onPress={() => {
          draft.set(undefined);
          picked.set(f.path);
        }}
        hoverStyle={{ backgroundColor: on ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          alignItems: "center",
          height: 28,
          gap: 6,
          paddingLeft: 10,
          paddingRight: 10,
          borderLeftWidth: 2,
          borderLeftColor: on ? palette.pri : "transparent",
          backgroundColor: on ? palette.sel : "transparent",
          cursor: "pointer",
        }}
      >
        <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: 150, color: on ? palette.ink : palette.d2 }}>{name(f.path)}</Text>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 11, color: palette.dd }}>{dir(f.path)}</Text>
        {n ? <Badge text={String(n)} tint="ac" /> : null}
        <Text style={{ fontFamily: ds.mono, fontSize: 11 }}>
          <Text style={{ color: palette.ok }}>{c.added ? `+${c.added}` : ""}</Text>
          <Text style={{ color: palette.er }}>{c.deleted ? ` −${c.deleted}` : ""}</Text>
        </Text>
      </View>
    );
  }

  function fileDiff(f: FilePatch) {
    const notes = comments()
      .filter((c) => c.path === f.path)
      .flatMap((c) => {
        const at = lineOfComment(c);
        return at && !(draft()?.side === at.side && draft()?.line === at.line) ? [{ id: c.header, ...at }] : [];
      });
    const d = draft();
    const annotations = d ? [...notes, { id: "draft", side: d.side, line: d.line }] : notes;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
        <DiffView
          style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
          patch={filePatch(f)}
          layout={split() ? "split" : "unified"}
          fontFamily={ds.mono}
          annotations={annotations}
          onLineNumberPress={({ line }: { line: { side: Side; line: number } }) => begin(line.side, line.line)}
          renderAddAnnotation={(r: { side: Side; end: number }) => (
            <View onPress={() => begin(r.side, r.end)} style={{ width: 16, height: 16, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: palette.pri, cursor: "pointer" }}>
              <Text style={{ fontSize: 12, fontWeight: "700", color: palette.onPri }}>+</Text>
            </View>
          )}
          renderAnnotation={(a: { id: string; side: Side; line: number }) => (a.id === "draft" ? editor() : saved(f, a.id))}
        />
      </View>
    );
  }

  /** A comment under its line, on the board's well: its text, a press edits it, ✕ removes it. */
  function saved(f: FilePatch, header: string) {
    const c = comments().find((x) => x.path === f.path && x.header === header);
    if (!c) return <View />;
    const at = lineOfComment(c)!;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, margin: 6, padding: 8, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Icon name="feedback" size={14} tone="ac" />
        <Text onPress={() => begin(at.side, at.line)} style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, color: palette.ink, cursor: "pointer" }}>{c.text}</Text>
        <Close onPress={() => setMine(setLineComment(comments(), f, at.side, at.line, ""))} />
      </View>
    );
  }

  /** The comment box: enter or Comment keeps it, esc or Cancel drops the edit. */
  function editor() {
    const d = draft();
    if (!d) return <View />;
    return (
      <View style={{ flexDirection: "column", gap: 8, margin: 6, padding: 10, borderRadius: 8, borderWidth: 1, borderColor: palette.pri, backgroundColor: ds.panel }}>
        <Field
          value={d.text}
          onChange={({ value }: { value: string }) => draft.set({ ...d, text: value })}
          onSubmit={keep}
          placeholder={`Comment on ${d.side === "old" ? "deleted " : ""}line ${d.line + 1}`}
          autoFocus
        />
        <View style={{ flexDirection: "row", gap: 8, justifyContent: "flex-end" }}>
          <Button text="Cancel" kind="ghost" onPress={() => draft.set(undefined)} />
          <Button text="Comment" kind="primary" disabled={!d.text.trim()} onPress={keep} />
        </View>
      </View>
    );
  }

  /** The focused agent's queue (the board's Review card): its comments by file, an overall note, Send and Discard. */
  function queue() {
    const cs = comments();
    const a = agent();
    const problem = a ? problems()[a.id] : undefined;
    if (!cs.length && !problem) return null;
    const groups = byFile(cs);
    const who = a?.name ?? "the agent";
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, maxHeight: "45%", gap: 8, padding: 12, borderTopWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Icon name="feedback" size={14} />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, color: palette.ink }}>
            {`Review · ${plural(cs.length, "comment")} in ${plural(groups.size, "file")}`}
          </Text>
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.dd }}>sent as one turn</Text>
        </View>
        <Scroll style={{ flexShrink: 1 }}>
          <View style={{ flexDirection: "column", gap: 4 }}>
            {[...groups].map(([path, list]) => (
              <View style={{ flexDirection: "column", gap: 4 }}>
                <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{path}</Text>
                {list.map((c) => (
                  <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 8 }}>
                    <Text style={{ width: 44, flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{lineLabel(c).replace(":", "L")}</Text>
                    <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", paddingVertical: 5, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
                      {c.quote ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{`“${c.quote}”`}</Text> : null}
                      <Text style={{ color: palette.ink }}>{c.text}</Text>
                      {movedNote(c, files())}
                    </View>
                    <Close dim onPress={() => setMine(comments().filter((x) => x !== c))} />
                  </View>
                ))}
              </View>
            ))}
          </View>
        </Scroll>
        {problem ? <Notice kind="er" text={said(problem)} /> : null}
        <Field value={note()} onChange={({ value }: { value: string }) => setMine(comments(), value)} placeholder="overall note (optional)" accessibilityLabel="Overall note" />
        <View style={{ flexDirection: "row", gap: 8, flexWrap: "wrap" }}>
          <Button
            text={sending() ? "Sending…" : `Send review to ${who}`}
            icon="enter"
            kind="primary"
            disabled={!cs.length || sending()}
            onPress={() => a && void send([a.id])}
          />
          <Button text="Discard" onPress={() => a && discard(a.id)} />
        </View>
      </View>
    );
  }

  function movedNote(c: Comment, fs: FilePatch[] | undefined) {
    return fs && moved(c, fs) ? <Text style={{ fontSize: 12, color: palette.at }}>the line moved or changed</Text> : null;
  }

  /** Feedback (the board's dialog): per agent its comments by file, each removable, a note; OK sends each its own. */
  function dialog() {
    const q = Object.values(readQueue());
    const n = queuedCount(readQueue());
    const close = () => feedback.set(false);
    return (
      <Modal
        title="Feedback"
        width={560}
        onClose={close}
        footer={
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexGrow: 1, flexShrink: 1, minWidth: 0, flexWrap: "wrap", justifyContent: "flex-end" }}>
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.dd }}>OK sends each agent its comments as one message</Text>
            <Button text="Cancel" icon="close" onPress={close} />
            <Button text={sending() ? "Sending…" : "OK"} icon="enter" kind="primary" disabled={!n || sending()} onPress={() => void send()} />
          </View>
        }
      >
        {q.length ? (
          <View style={{ flexDirection: "column", gap: 14 }}>
            <Text style={{ fontSize: 13, color: palette.dd }}>{`${plural(n, "comment")} · ${plural(q.length, "agent")}`}</Text>
            {q.map(group)}
          </View>
        ) : (
          <Empty icon="feedback" text="Nothing queued" body="Comment on a line of the diff: the comments wait here until OK sends them to their agent." />
        )}
      </Modal>
    );
  }

  function group(q: Queued) {
    const live = agents().find((a) => a.id === q.agent);
    const state = !live ? "closed" : live.state === "exited" ? "exited" : "";
    const problem = problems()[q.agent];
    const over = q.comments.length - PER_MESSAGE;
    const fs = diffOf(q);
    const remove = (c: Comment) => saveQueue(putAgent(readQueue(), { id: q.agent, name: q.name, cwd: q.cwd, machine: q.machine }, q.comments.filter((x) => x !== c), q.note));
    return (
      <View style={{ flexDirection: "column", gap: 8 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <View style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: state ? palette.dd : palette.ok }} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 13, color: palette.d2 }}>{q.name}</Text>
          <Badge text={String(q.comments.length)} />
          {state ? <Badge text={state} tint="er" /> : null}
          <View style={{ flexGrow: 1 }} />
          <Button text="Discard" icon="trash" kind="ghost" size="sm" onPress={() => discard(q.agent)} />
        </View>
        {state ? <Text style={{ fontSize: 12, color: palette.d }}>{`${q.name} ${state === "closed" ? "is closed" : "has exited"}: these can no longer be sent to it. Copy what you need, then discard them.`}</Text> : null}
        {problem ? <Notice kind="er" text={said(problem)} /> : null}
        {over > 0 ? <Notice kind="info" text={`${PER_MESSAGE} comments go in one message: ${over} stay queued for the next.`} /> : null}
        {[...byFile(q.comments)].map(([path, list]) => (
          <View style={{ flexDirection: "column", gap: 6 }}>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
              <Icon name="file" size={13} />
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12 }}>
                <Text style={{ color: palette.d }}>{dir(path)}</Text>
                <Text style={{ color: palette.d2 }}>{name(path)}</Text>
              </Text>
            </View>
            {list.map((c) => (
              <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 10 }}>
                <Text style={{ width: 52, flexShrink: 0, paddingTop: 5, textAlign: "right", fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{lineLabel(c)}</Text>
                <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, flexDirection: "column", gap: 4 }}>
                  {c.quote ? (
                    <View style={{ paddingVertical: 4, paddingHorizontal: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
                      <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`“${c.quote}”`}</Text>
                    </View>
                  ) : null}
                  <View style={{ flexDirection: "row", gap: 6 }}>
                    <Text style={{ color: palette.ac }}>→</Text>
                    <Text style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, color: palette.d2 }}>{c.text}</Text>
                  </View>
                  {movedNote(c, fs)}
                </View>
                <Close dim onPress={() => remove(c)} />
              </View>
            ))}
          </View>
        ))}
        <Field
          value={q.note}
          onChange={({ value }: { value: string }) => saveQueue(putAgent(readQueue(), { id: q.agent, name: q.name, cwd: q.cwd, machine: q.machine }, q.comments, value))}
          placeholder="overall note (optional)"
          accessibilityLabel={`Overall note to ${q.name}`}
        />
      </View>
    );
  }
}
