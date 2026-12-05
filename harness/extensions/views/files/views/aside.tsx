// The File tab's panels beside the text, each read only: a Markdown file's preview, who last changed each line
// (Blame), the commits that changed the file (History) and the copies kept at each save (Local history). A version
// picked shows as its changes against the text in the tab, or as the file then; Restore asks first (the File tab's
// question) and keeps the tab's text in local history before it writes. None of them changes the text in the tab.
//
// Limits:
// - Blame is of the file as saved: unsaved edits are not in it (the panel says so while there are some).
// - History lists the newest 200 commits; a version over 2 MB or binary is named, not shown.
// - The preview shows no images (their alt text instead) and fetches nothing; a link opens outside the app only
//   when the app lets views open links; a link inside the folder is not followed.
// - Local history keeps the newest 30 copies of a file, 5 MB together, in the agent's folder: on a remote machine,
//   on that machine.

import { focused, notify } from "@getorrery/app";
import {
  Button,
  CH,
  Close,
  CW,
  cleanup,
  computed,
  desktop,
  DiffView,
  ds,
  Editor,
  effect,
  Empty,
  keymap,
  Loading,
  Muted,
  Notice,
  palette,
  Row,
  Scroll,
  Section,
  signal,
  Text,
  TextView,
  Toggle,
  untracked,
  View,
} from "@getorrery/app/ui";
import { baseName, hasLongLine, type Doc } from "./files";
import {
  age,
  committed,
  loadAt,
  loadBlame,
  loadLog,
  loadSnaps,
  readSnap,
  short,
  size,
  when,
  type BlameGroup,
  type Commit,
  type Got,
  type Snap,
} from "./history";
import { forPreview, isOutsideLink } from "./markdown";

export type Aside = "blame" | "history" | "local";
export const ASIDE_TITLE: Record<Aside, string> = { blame: "Blame", history: "History", local: "Local history" };

export interface PanelProps {
  path: string;
  root: string;
  /** What the file holds as saved: the panel reads again when it changes. */
  saved: () => string;
  /** The text in the tab, with `\n` line ends. */
  now: () => string;
  dirty: () => boolean;
  large: () => boolean;
  onClose: () => void;
  /** Put the caret on `line` (from 1). */
  onGoto: (line: number) => void;
  /** Ask, then write `text` to the file; `label` names the version in the question. */
  onRestore: (text: string, label: string) => void;
}

/** The machine the file is on, when it is not this one. */
const remote = () => {
  const m = focused()?.machine;
  return m && m !== "local" ? m : undefined;
};

// ── The preview ─────────────────────────────────────────────────────────────

export function Preview(p: { text: () => string }) {
  const md = computed(() => forPreview(p.text()));
  return (
    <Scroll style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, ...(desktop ? { borderLeftWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg } : {}) }}>
      <View style={desktop ? { paddingHorizontal: 24, paddingVertical: 16, maxWidth: 820 } : { paddingHorizontal: CW }}>
        {md().trim() ? (
          <TextView
            markdown={md()}
            links="open"
            selectable
            onLinkPress={(e: { url?: string }) => {
              const url = e?.url ?? "";
              if (url && !url.startsWith("#") && !isOutsideLink(url)) notify(`${url}: open it from Files; the preview opens web links only`);
            }}
          />
        ) : (
          <Empty text="Nothing to preview" icon="file" body="The file is empty: type in Source to see it here." />
        )}
      </View>
    </Scroll>
  );
}

// ── The frame of a panel ────────────────────────────────────────────────────

function Frame(p: { title: string; note?: string; children?: unknown; onClose: () => void; hint?: string }) {
  const on = remote();
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
      <Section title={`${p.title}${on ? ` · on ${on}` : ""}${p.note ? ` · ${p.note}` : ""}`} right={<Close onPress={p.onClose} />} />
      {p.children}
      {desktop || !p.hint ? null : <Muted numberOfLines={1}>{p.hint}</Muted>}
    </View>
  );
}

/** Loading, or why it failed: not a repository, not in git, or an error with Try again. Called inside an expression. */
function failure(g: Got<unknown> | undefined, what: string, retry: () => void) {
  if (!g) return <View style={{ padding: desktop ? 12 : 0 }}><Loading text={`Reading ${what}…`} /></View>;
  if (g.ok) return null;
  if (g.kind !== "error") return <Empty text={g.why} icon="git" body={g.fix} />;
  return (
    <View style={{ padding: desktop ? 12 : 0, gap: desktop ? 8 : 0, alignItems: "flex-start" }}>
      <Notice kind="er" text={g.why} />
      <Text style={desktop ? { color: palette.d2 } : undefined}>{g.fix}</Text>
      <Button text="Try again" size="sm" onPress={retry} />
    </View>
  );
}

/** Read with `load` now and each time the file is saved; a read that comes back after a newer one is dropped. */
function reader<T>(saved: () => string, load: () => Promise<T>) {
  const got = signal<T | undefined>(undefined);
  let asked = 0;
  const read = async () => {
    const n = ++asked;
    got.set(undefined);
    const r = await load();
    if (n === asked) got.set(r);
  };
  effect(() => {
    saved();
    untracked(() => void read());
  });
  return { got, read };
}

/** alt+j and alt+k pick the next and the previous row of a list of `count()`. */
function pickKeys(count: () => number, at: () => number, pick: (i: number) => void) {
  const by = (d: number) => {
    const n = count();
    if (n) pick(Math.max(0, Math.min(n - 1, at() < 0 ? 0 : at() + d)));
  };
  cleanup(keymap.bind("alt+j", () => by(1), { when: "always" }));
  cleanup(keymap.bind("alt+k", () => by(-1), { when: "always" }));
}

const LIST = desktop ? { flexGrow: 0, flexShrink: 0, maxHeight: 240 } : { flexGrow: 0, flexShrink: 0, maxHeight: 8 * CH };

// ── Blame ───────────────────────────────────────────────────────────────────

export function BlamePanel(p: PanelProps) {
  const { got, read } = reader(p.saved, () => (p.large() ? Promise.resolve(undefined as never) : loadBlame(p.path)));
  const picked = signal(-1);
  const groups = () => {
    const g = got();
    return g?.ok ? g.value : [];
  };
  const pick = (i: number) => {
    picked.set(i);
    const g = groups()[i];
    if (g) p.onGoto(g.from);
  };
  pickKeys(() => groups().length, picked, pick);
  const said = (g: BlameGroup) => {
    const lines = g.to > g.from ? `Lines ${g.from}–${g.to}` : `Line ${g.from}`;
    return committed(g) ? `${short(g.sha)} · ${g.author}, ${age(g.time)} ago: ${g.summary}` : `${lines}: not committed yet.`;
  };
  return (
    <Frame title="Blame" onClose={p.onClose} hint="alt+j/k next/previous · press a row for its commit · alt+b close">
      {p.large() ? (
        <Empty text="No blame over 2 MB" icon="git" body="Run git blame in the agent's terminal." />
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>
          {p.dirty() ? <Notice kind="info" text="Blame is of the saved file: save to see your edits here." /> : null}
          {groups()[picked()] ? <Notice kind="info" text={said(groups()[picked()])} /> : null}
          {failure(got(), "who changed each line", () => void read())}
          <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
            {groups().map((g, i) => (
              <Row
                text={`${g.from}${g.to > g.from ? `–${g.to}` : ""}  ${committed(g) ? g.author : "not committed yet"}`}
                note={committed(g) ? `${age(g.time)} · ${short(g.sha)}` : undefined}
                dim={!committed(g)}
                selected={i === picked()}
                onPress={() => pick(i)}
              />
            ))}
          </Scroll>
        </View>
      )}
    </Frame>
  );
}

// ── A version, beside the text in the tab ───────────────────────────────────

type Form = "Changes" | "File";

/** The version picked: loading, why it is not shown, or its changes / its text. Called inside an expression. */
function version(d: Doc | undefined, path: string, now: () => string, label: string, form: Form, setForm: (f: Form) => void, onRestore: (text: string) => void) {
  if (!d) return <View style={{ padding: desktop ? 12 : 0 }}><Loading text={`Reading ${label}…`} /></View>;
  if (!d.ok) return <Empty text={d.why} icon="file" body={d.fix} />;
  const language = hasLongLine(d.text) ? undefined : baseName(path);
  return (
    <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column", ...(desktop ? { borderTopWidth: 1, borderColor: ds.hair } : {}) }}>
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: desktop ? 8 : CW, height: desktop ? 36 : CH, paddingHorizontal: desktop ? 10 : 0 }}>
        <Toggle options={["Changes", "File"]} value={form} onChange={(v) => setForm(v as Form)} />
        <Text style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, ...(desktop ? { numberOfLines: 1, fontSize: 12, color: palette.d } : {}) }}>
          {form === "Changes" ? " then → now in the tab" : " as it was then, read only"}
        </Text>
        <Button text="Restore this version" size="sm" onPress={() => onRestore(d.text)} />
      </View>
      {form === "Changes" ? (
        <View style={{ flexGrow: 1, flexBasis: 0 }}>
          <DiffView style={{ flexGrow: 1 }} oldValue={d.text} newValue={now()} language={language} layout="unified" indicators="classic" />
        </View>
      ) : (
        <Editor style={{ flexGrow: 1 }} value={d.text} readOnly language={language} softWrap />
      )}
    </View>
  );
}

/** A list of versions above the one picked: `load` reads a version's text. */
function Versions<T>(p: {
  panel: PanelProps;
  title: string;
  note?: string;
  what: string;
  got: () => Got<T[]> | undefined;
  read: () => void;
  empty: { text: string; body: string };
  row: (v: T) => { text: string; note: string; label: string };
  load: (v: T) => Promise<Doc>;
  hint: string;
}) {
  const picked = signal(-1);
  const shown = signal<Doc | undefined>(undefined);
  const form = signal<Form>("Changes");
  const list = () => {
    const g = p.got();
    return g?.ok ? g.value : [];
  };
  let asked = 0;
  const pick = async (i: number) => {
    const v = list()[i];
    if (!v) return;
    const n = ++asked;
    picked.set(i);
    shown.set(undefined);
    const d = await p.load(v);
    if (n === asked) shown.set(d);
  };
  pickKeys(() => list().length, picked, (i) => void pick(i));
  // A new read (a save) drops the pick: the list may have moved.
  effect(() => {
    p.got();
    untracked(() => picked.set(-1));
  });
  return (
    <Frame title={p.title} note={p.note} onClose={p.panel.onClose} hint={p.hint}>
      {failure(p.got(), p.what, p.read)}
      {p.got()?.ok && !list().length ? <Empty text={p.empty.text} icon="clock" body={p.empty.body} /> : null}
      <Scroll style={LIST}>
        {list().map((v, i) => {
          const r = p.row(v);
          return <Row text={r.text} note={r.note} selected={i === picked()} onPress={() => void pick(i)} />;
        })}
      </Scroll>
      {(() => {
        const v = list()[picked()];
        if (!v) return list().length ? <Muted style={desktop ? { padding: 12 } : undefined}>{desktop ? "Pick a version to compare it with the tab." : " alt+j pick a version"}</Muted> : null;
        const label = p.row(v).label;
        return version(shown(), p.panel.path, p.panel.now, label, form(), form.set, (text) => p.panel.onRestore(text, label));
      })()}
    </Frame>
  );
}

export function HistoryPanel(p: PanelProps) {
  const { got, read } = reader(p.saved, () => loadLog(p.path));
  return (
    <Versions
      panel={p}
      title="History"
      what="the file's commits"
      got={got}
      read={() => void read()}
      empty={{ text: "No commits", body: "" }}
      row={(c) => ({ text: c.subject || "(no message)", note: `${c.author} · ${age(c.time)} · ${short(c.sha)}`, label: `${short(c.sha)} ${c.subject}` })}
      load={(c) => loadAt(p.path, c)}
      hint="alt+j/k pick a commit · Restore asks first · alt+h close"
    />
  );
}

export function LocalPanel(p: PanelProps) {
  const { got, read } = reader(p.saved, () => loadSnaps(p.root, p.path));
  return (
    <Versions
      panel={p}
      title="Local history"
      note="a copy at each save"
      what="the copies kept"
      got={got}
      read={() => void read()}
      empty={{ text: "No copy yet", body: "A copy is kept each time you save (ctrl+s), the newest 30, in the folder's .orrery/history." }}
      row={(s) => ({ text: when(s.at), note: `${age(s.at / 1000)} · ${size(s.bytes)}`, label: `the copy of ${when(s.at)}` })}
      load={(s) => readSnap(p.root, p.path, s)}
      hint="alt+j/k pick a copy · Restore asks first · alt+l close"
    />
  );
}
