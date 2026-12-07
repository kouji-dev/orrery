// The Review tab on the desktop: the changed files, the picked file's diff with a comment under any line (a press
// on its number, or the + beside it), the focused agent's queued comments with an overall note (the board's
// Review card), and Feedback: every agent's queued comments, each agent sent its own as one message. Same diff,
// comments, queue and message as the terminal's (`./review`).

import { agents, focused, notify, type Agent } from "@getorrery/app";
import {
  Badge,
  batch,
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
  List,
  Modal,
  Notice,
  palette,
  Scroll,
  signal,
  Text,
  Toggle,
  untracked,
  View,
} from "@getorrery/app/ui";
import {
  commentCounts,
  filePatch,
  lineOfComment,
  loadList,
  loadPatches,
  moved,
  patchCache,
  PER_MESSAGE,
  putAgent,
  queuedCount,
  readQueue,
  saveQueue,
  sendQueue,
  setLineComment,
  type Comment,
  type FilePatch,
  type Listing,
  type ListFile,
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
/** Scrolls a `List` so item `i` is in the middle, only when it is out of view (`scrollToIndex` always moves). */
async function reveal(list: any, i: number, size: number) {
  const [m, at] = await Promise.all([list.measure(), list.measureScrollPosition()]);
  const rows = Math.floor((m?.bounds?.size?.height ?? 0) / size);
  if (at && i > at.index && i < at.index + rows - 1) return;
  list.scrollToIndex({ index: i, viewPosition: 0.5 });
}
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
// The shell's refusals are lower case without a stop: read as two sentences.
const said = (p: Problem) => `${cap(p.why).replace(/\.?$/, ".")} ${cap(p.fix).replace(/\.?$/, ".")}`;
const lineLabel = (c: Comment) => {
  const at = lineOfComment(c);
  return at ? `${at.side === "old" ? "−" : ""}:${at.line + 1}` : c.header.startsWith("@@") ? "hunk" : c.where || "file";
};

export default function DesktopReview() {
  // The list is git's numstat only; a file's patch is read when it is shown, and kept until the list is read again.
  const list = signal<Listing | undefined>(undefined);
  const picked = signal("");
  const draft = signal<{ side: Side; line: number; text: string } | undefined>(undefined);
  const split = signal(false);
  const problems = signal<Record<string, Problem>>({});
  const sending = signal(false);
  const feedback = signal(false);
  // Queued agents' commented files, read when Feedback opens, to say which comments' lines moved.
  const diffs = signal<Record<string, FilePatch[] | undefined>>({});
  const version = signal(0);
  const cache = patchCache(() => version.update((n) => n + 1));

  let last: Agent | undefined;
  const agent = () => (last = focused() ?? last ?? agents()[0]);
  const files = computed(() => {
    const l = list();
    return l?.ok ? l.files : [];
  });
  const file = computed(() => files().find((f) => f.path === picked()) ?? files()[0]);
  /** A string: each row reads it, and only a change of the shown file reaches them. */
  const shown = computed(() => file()?.path ?? "");
  const patchState = (path: string) => (version(), cache.get(path));
  const patchOf = () => {
    const s = patchState(shown());
    return s?.state === "ok" ? s.file : undefined;
  };
  const mine = () => readQueue()[agent()?.id ?? ""];
  const comments = () => mine()?.comments ?? [];
  const note = () => mine()?.note ?? "";
  const perFile = computed(() => commentCounts(comments()));
  const total = computed(() => files().reduce((t, f) => ({ added: t.added + f.added, deleted: t.deleted + f.deleted }), { added: 0, deleted: 0 }));
  const phase = computed(() => {
    if (!agent()) return "none";
    const l = list();
    return !l ? "reading" : !l.ok ? "failed" : l.files.length ? "files" : "empty";
  });
  const setMine = (cs: Comment[], n = note()) => {
    const a = agent();
    if (a) saveQueue(putAgent(readQueue(), a, cs, n));
  };

  let reads = 0;
  const load = async () => {
    const a = agent();
    if (!a) return;
    const n = ++reads;
    const l = await loadList(a.cwd);
    if (n !== reads) return;
    batch(() => {
      cache.drop(a.cwd);
      list.set(l);
    });
  };
  const cwd = computed(() => agent()?.cwd);
  effect(() => {
    cwd();
    void load();
  });
  // The shown file's patch, read once per listing (a refresh drops them all).
  effect(() => {
    const f = file();
    if (f) untracked(() => void cache.want(f));
  });
  // Another file shown (picked, or the picked one gone after a refresh) drops the draft: its line was in the old one.
  effect(() => {
    shown();
    untracked(() => draft.set(undefined));
  });

  const keep = () => {
    const d = draft();
    const f = patchOf();
    if (d && f) setMine(setLineComment(comments(), f, d.side, d.line, d.text));
    draft.set(undefined);
  };
  const begin = (side: Side, line: number) => {
    const f = patchOf();
    if (!f) return;
    const had = comments().find((c) => c.path === f.path && c.header === `L:${side}:${line}`);
    draft.set({ side, line, text: had?.text ?? "" });
  };
  /** The commented files of a queue, read now: what its comments are checked against. */
  const readCommented = async (cwd: string, cs: Comment[]) => {
    const r = await loadPatches(cwd, [...new Set(cs.map((c) => c.path))]);
    return r.ok ? r.files : undefined;
  };
  /** Whether the focused agent's comment's line moved, from the patches already read: unknown until its file is. */
  const staleHere = (c: Comment) => {
    if (!lineOfComment(c) || !c.quote) return false;
    if (!files().some((f) => f.path === c.path)) return true;
    const p = patchState(c.path);
    return p?.state === "ok" ? moved(c, [p.file]) : false;
  };
  const diffOf = (q: Queued) => diffs()[q.agent];
  const openFeedback = async () => {
    feedback.set(true);
    const here = agent();
    for (const q of Object.values(readQueue())) {
      // exec runs on the focused agent's machine: an agent on another one is not checked.
      if (q.machine !== here?.machine) continue;
      const fs = await readCommented(q.cwd, q.comments);
      diffs.update((m) => ({ ...m, [q.agent]: fs }));
    }
  };
  const send = async (only?: string[]) => {
    if (sending()) return;
    sending.set(true);
    const all = Object.fromEntries(Object.values(readQueue()).map((q) => [q.agent, diffOf(q)]));
    const a = agent();
    if (a && readQueue()[a.id]) all[a.id] = await readCommented(a.cwd, comments());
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

  // A file shown other than by a press on its row (the first after a read, the picked one gone) is scrolled into view.
  // `lst` is set once the List answers: nsh's other copies never do.
  let lst: any;
  let pressed = "";
  const showFile = () => {
    const i = files().findIndex((f) => f.path === shown());
    if (lst && i >= 0) reveal(lst, i, 28).catch(() => {});
  };
  effect(() => {
    const own = shown() === pressed;
    pressed = "";
    if (!own) untracked(showFile);
  });

  // Made once, here: a list made in a child expression is made anew when a signal it reads changes. The `List` makes
  // only the rows near the viewport and recycles them as it scrolls; a recycled row reads its new file through `f`.
  const fileList = (
    <List
      ref={(r: any) => void r?.measure?.().then(() => ((lst = r), untracked(showFile)), () => {})}
      style={{ flexGrow: 1, flexBasis: 0 }} contentStyle={{ paddingVertical: 4 }} each={files()} keyExtractor={(f: ListFile) => f.path} estimatedItemSize={28}>
      {(f: () => ListFile) => fileRow(f)}
    </List>
  );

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
    const n = queuedCount(readQueue());
    return (
      <View style={{ flexDirection: "row", alignItems: "center", height: 40, gap: 10, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Icon name="feedback" size={14} />
        <Text style={{ fontWeight: "600", color: palette.ink }}>Review</Text>
        {fs.length ? (
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>
            {`${plural(fs.length, "file")} · `}
            <Text style={{ color: palette.ok }}>{`+${total().added}`}</Text>
            <Text style={{ color: palette.er }}>{` −${total().deleted}`}</Text>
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

  /** Untracked files, under the list or the empty state. */
  function newFiles() {
    const l = list();
    const u = l?.ok ? l.untracked : [];
    const n = u.length;
    return n ? <Notice kind="info" text={n === 1 ? `${u[0]} is new: not in the diff until added.` : `${n} new files: not in the diff until added.`} /> : null;
  }

  function failed() {
    const l = list();
    return l && !l.ok ? l : { why: "", fix: "" };
  }

  // Reads `phase()` only: the file list is made once (`fileList`) and placed here, never per pick, comment or keystroke.
  function body() {
    const p = phase();
    if (p === "none") return quiet("Open a session to review its changes.");
    if (p === "reading") return quiet("Reading the diff…");
    if (p === "failed")
      return (
        <View style={{ flexGrow: 1, padding: 16, gap: 10, alignItems: "flex-start" }}>
          <Notice kind="er" text={failed().why} />
          <Text style={{ color: palette.d2 }}>{failed().fix}</Text>
          <Button text="Read again" onPress={() => void load()} />
        </View>
      );
    if (p === "empty")
      return (
        <View style={{ flexGrow: 1, padding: 24, gap: 12, alignItems: "flex-start" }}>
          <Text style={{ color: palette.d }}>No changes since the last commit.</Text>
          {newFiles()}
        </View>
      );
    return (
      <View style={{ flexGrow: 1, flexDirection: "row", minHeight: 0 }}>
        {/* Gives way first in a narrow pane: the diff keeps the room. */}
        <View style={{ flexBasis: 240, flexShrink: 1, minWidth: 120, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          {fileList}
          {newFiles() ? <View style={{ padding: 8 }}>{newFiles()}</View> : null}
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>{pane()}</View>
      </View>
    );
  }

  /** The shown file: its name, then its patch once read. */
  function pane() {
    const f = file();
    if (!f) return null;
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 30, gap: 6, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Icon name="file" size={14} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>
            {f.from ? `${f.from} → ${f.path}` : f.path}
          </Text>
          <View style={{ flexGrow: 1 }} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.dd }}>Click a line number to comment</Text>
        </View>
        {f.binary ? quiet("Binary file: no lines to show.") : patchPane(f)}
      </View>
    );
  }

  function patchPane(f: ListFile) {
    const s = patchState(f.path);
    if (!s || s.state === "loading") return quiet("Reading the file's diff…");
    if (s.state === "failed")
      return (
        <View style={{ flexGrow: 1, padding: 16, gap: 10, alignItems: "flex-start" }}>
          <Notice kind="er" text={s.why} />
          <Text style={{ color: palette.d2 }}>{s.fix}</Text>
          <Button text="Read again" onPress={() => void cache.want(f, true)} />
        </View>
      );
    return fileDiff(s.file);
  }

  /** One row, made once per path: every prop reads its signal through a getter, so a change updates it in place. */
  function fileRow(f: () => ListFile) {
    const on = () => f().path === shown();
    const n = () => perFile().get(f().path) ?? 0;
    return (
      <View
        onPress={() => {
          draft.set(undefined);
          pressed = f().path;
          picked.set(f().path);
        }}
        hoverStyle={{ backgroundColor: on() ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          alignItems: "center",
          height: 28,
          gap: 6,
          paddingLeft: 10,
          paddingRight: 10,
          borderLeftWidth: 2,
          borderLeftColor: on() ? palette.pri : "transparent",
          backgroundColor: on() ? palette.sel : "transparent",
          cursor: "pointer",
        }}
      >
        <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: 150, color: on() ? palette.ink : palette.d2 }}>{name(f().path)}</Text>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 11, color: palette.dd }}>{dir(f().path)}</Text>
        {n() ? <Badge text={String(n())} tint="ac" /> : null}
        <Text style={{ fontFamily: ds.mono, fontSize: 11 }}>
          <Text style={{ color: palette.ok }}>{f().added ? `+${f().added}` : ""}</Text>
          <Text style={{ color: palette.er }}>{f().deleted ? ` −${f().deleted}` : ""}</Text>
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
                      {staleHere(c) ? movedText() : null}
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

  function movedText() {
    return <Text style={{ fontSize: 12, color: palette.at }}>the line moved or changed</Text>;
  }

  function movedNote(c: Comment, fs: FilePatch[] | undefined) {
    return fs && moved(c, fs) ? movedText() : null;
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
