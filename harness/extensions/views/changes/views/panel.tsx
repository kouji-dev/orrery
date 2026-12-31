// The Changes panel: the focused agent's folder, staged and unstaged, with +/- per file, as a tree of folders
// or a flat list of paths (t, or a click on ` Tree  Flat `). The header names the branch, how far it is from its
// remote and the file count. Keys (listed under the list): stage, unstage, discard (asked first), commit, amend,
// push, pull, fetch, the branch list, the stash list and a file's diff with its hunks. Opening goes through the
// shell's `open-file`, answered by the Files extension. It reads again by itself when something in the folder
// changes (a watch on the node, so it works on another machine too).

import { notify } from "@getorrery/app";
import { cleanup, desktop, Field, keymap, Muted, Notice, Row as UiRow, Scroll, signal, Text, Toggle, tone, View } from "@getorrery/app/ui";
import { registerActions } from "./actions";
import DesktopChanges from "./desktop";
import {
  applyHunk,
  BRANCH_HINTS,
  branchProblem,
  commit,
  commitProblem,
  createBranch,
  DIFF_HINTS,
  discard,
  discardAll,
  fetch,
  headText,
  HINTS,
  loadBranches,
  loadPatch,
  loadStashes,
  openFile,
  pendingText,
  pull,
  rowProps,
  rows,
  sentence,
  stage,
  stageAll,
  STASH_HINTS,
  stashApply,
  stashDrop,
  stashSave,
  switchTo,
  syncText,
  unstage,
  unstageAll,
  type Branch,
  type FileChange,
  type Patch,
  type Row,
  type Stash,
} from "./changes";
import { controller } from "./controller";

/** A patch over this many characters is not drawn: each of its lines is a Text. */
const PATCH_MAX = 1024 * 1024;

type Mode = "list" | "diff" | "branches" | "stashes";
type Ask = { kind: "commit" | "amend" | "commit-push" | "branch" | "stash"; text: string };
type Confirm = { text: string; yes: () => void };
type Picked = { staged: boolean; change: FileChange };

const ASK_LABEL: Record<Ask["kind"], string> = {
  commit: "Commit message",
  amend: "Amend: new message (empty keeps the last)",
  "commit-push": "Commit and push: message",
  branch: "New branch name",
  stash: "Stash message (optional)",
};

export default function Changes() {
  registerActions(); // before the desktop branch: the agent's commands are the same in both drawings
  if (desktop) return <DesktopChanges />;
  const g = controller();
  const { state, sync, busy, problem, cwd, changes, refresh, run, pending } = g;
  const selected = signal(0);
  // Per view, never saved: a new panel opens as a tree, every folder open.
  const flat = signal(false);
  const foldedStaged = signal<ReadonlySet<string>>(new Set());
  const foldedUnstaged = signal<ReadonlySet<string>>(new Set());
  const mode = signal<Mode>("list");
  const ask = signal<Ask | undefined>(undefined);
  const confirm = signal<Confirm | undefined>(undefined);
  const branches = signal<Branch[]>([]);
  const stashes = signal<Stash[]>([]);
  const pick = signal(0); // the row in the branch or stash list
  const patch = signal<{ file: Picked; patch?: Patch; why?: string } | undefined>(undefined);
  const hunk = signal(0);
  // The row pressed last (`s:path`, `u:path`): a press on it again opens the file.
  let last: string | undefined;

  const stagedRows = () => rows(changes().staged, !flat(), foldedStaged());
  const unstagedRows = () => rows(changes().unstaged, !flat(), foldedUnstaged());
  /** Every row, staged first: ↑/↓ move through both. */
  const all = () => [...stagedRows().map((r) => ({ staged: true, r })), ...unstagedRows().map((r) => ({ staged: false, r }))];
  const current = () => all()[Math.min(selected(), all().length - 1)];
  const clamp = () => {
    const n = all().length;
    if (selected() >= n) selected.set(Math.max(0, n - 1));
  };
  const fold = (folded: typeof foldedStaged, key: string) => {
    const next = new Set(folded());
    if (!next.delete(key)) next.add(key);
    folded.set(next);
    clamp();
  };
  const setFlat = (v: boolean) => {
    flat.set(v);
    clamp();
  };
  const open = async (row: Row) => {
    const dir = cwd();
    if (!dir || row.dir) return;
    const why = await openFile(dir, row.change);
    if (why) notify(why);
  };
  const press = (staged: boolean, row: Row, i: number) => {
    selected.set(staged ? i : stagedRows().length + i);
    if (row.dir) {
      last = undefined;
      return fold(staged ? foldedStaged : foldedUnstaged, row.key);
    }
    const id = `${staged ? "s" : "u"}:${row.change.path}`;
    if (last === id) {
      last = undefined;
      return void open(row);
    }
    last = id;
  };
  /** Destructive actions are off while a merge or rebase is half done; the reason shows instead. */
  const blocked = () => {
    const p = pendingText(pending());
    if (p) problem.set(p);
    return !!p;
  };
  const ok = (r: { why: string; fix: string } | undefined) => {
    if (r) problem.set(r);
    return !r;
  };

  // ── Lists ──────────────────────────────────────────────────────────────────────────────────────────────────
  async function readBranches() {
    const dir = cwd();
    if (!dir) return;
    const r = await loadBranches(dir);
    if (!r.ok) return problem.set(r);
    branches.set(r.branches);
    pick.set(Math.max(0, r.branches.findIndex((b) => b.current)));
  }
  async function readStashes() {
    const dir = cwd();
    if (!dir) return;
    const r = await loadStashes(dir);
    if (!r.ok) return problem.set(r);
    stashes.set(r.stashes);
    pick.set(Math.min(pick(), Math.max(0, r.stashes.length - 1)));
  }
  async function readPatch(file: Picked) {
    const dir = cwd();
    if (!dir) return;
    const r = await loadPatch(dir, file.change, file.staged);
    if (!r.ok) return patch.set({ file, why: `${r.why} ${r.fix}` });
    if (r.patch.binary) return patch.set({ file, why: "This is a binary file: there are no lines to show." });
    if (!r.patch.hunks.length) return patch.set({ file, why: file.change.kind === "untracked" ? "A new file: stage it whole with s." : "No lines changed." });
    if (r.patch.hunks.flat().join("\n").length > PATCH_MAX) return patch.set({ file, why: "Its changed lines are over 1 MB: they are not drawn. Open the file with enter." });
    patch.set({ file, patch: r.patch });
    hunk.set(Math.min(hunk(), r.patch.hunks.length - 1));
  }

  // ── Actions ────────────────────────────────────────────────────────────────────────────────────────────────
  function submit() {
    const a = ask();
    if (!a) return;
    ask.set(undefined);
    const { staged, branch } = changes();
    if (a.kind === "branch") {
      if (!ok(branchProblem(a.text, branches()))) return;
      return void run("Creating the branch…", (d) => createBranch(d, a.text), `On ${a.text.trim()}.`).then((y) => y && mode.set("list"));
    }
    if (a.kind === "stash") return void run("Stashing…", (d) => stashSave(d, a.text), "Stashed the changes.").then(readStashes);
    const amend = a.kind === "amend";
    if (!ok(commitProblem(a.text, staged.length, amend, pending()))) return;
    void run(amend ? "Amending…" : "Committing…", (d) => commit(d, a.text, amend), amend ? "Amended the last commit." : `Committed on ${branch}.`).then((y) => {
      if (y && a.kind === "commit-push") pushOrAsk();
    });
  }
  function pushOrAsk() {
    if (!g.needsUpstream()) return void g.pushNow();
    const b = changes().branch;
    confirm.set({ text: `${b} tracks no remote branch. Push it and track it (--set-upstream)?`, yes: () => void g.pushNow(true) });
  }
  function toggleFile() {
    const c = current();
    const dir = cwd();
    if (!c || c.r.dir || !dir) return;
    const path = c.r.change.path;
    void run(c.staged ? "Unstaging…" : "Staging…", (d) => (c.staged ? unstage(d, path) : stage(d, path)), `${c.staged ? "Unstaged" : "Staged"} ${path}`);
  }
  function discardFile() {
    const c = current();
    if (!c || c.r.dir || blocked()) return;
    if (c.staged) return problem.set({ why: "This file's change is staged.", fix: "Unstage it with s first; discard puts back only what is not staged." });
    const f = c.r.change;
    void g.ask(
      f,
      {
        look: { discard: true, head: false },
        question: (there, failed) =>
          failed
            ? { title: `${sentence(failed.why)} Throw away the changes to ${f.path} for good?`, text: "They cannot be brought back.", yes: "y" }
            : { title: `Discard ${f.path}?`, text: there ? "The file as it is now goes to the trash." : "It is put back as it was.", yes: "y" },
        act: (d, forGood) => discard(d, f, { forGood }),
        label: "Discarding…",
        done: () => `Discarded ${f.path}`,
      },
      (q) => confirm.set({ text: `${q.title} ${q.text}`, yes: q.run }),
    );
  }
  function hunkAct(how: "toggle" | "discard") {
    const p = patch();
    if (!p?.patch) return;
    const i = hunk();
    const go = (a: "stage" | "unstage" | "discard", label: string) =>
      void run(label, (d) => applyHunk(d, p.patch!, i, a)).then(() => readPatch(p.file));
    if (how === "toggle") return go(p.file.staged ? "unstage" : "stage", p.file.staged ? "Unstaging the hunk…" : "Staging the hunk…");
    if (p.file.staged) return problem.set({ why: "This hunk is staged.", fix: "Unstage it with h first; discard throws away only what is not staged." });
    if (blocked()) return;
    confirm.set({ text: "Throw away this hunk? It cannot be brought back.", yes: () => go("discard", "Discarding the hunk…") });
  }

  // While a confirm line is up only y, n and esc act; while a field is up its own keys do.
  const key = (fn: () => void) => () => {
    if (!confirm() && !ask()) fn();
  };
  const inList = (fn: () => void) => key(() => mode() === "list" && fn());
  const move = (d: number) =>
    key(() => {
      if (mode() === "list") selected.update((i) => Math.max(0, Math.min(all().length - 1, i + d)));
      else if (mode() === "diff") hunk.update((i) => Math.max(0, Math.min((patch()?.patch?.hunks.length ?? 1) - 1, i + d)));
      else pick.update((i) => Math.max(0, Math.min((mode() === "branches" ? branches() : stashes()).length - 1, i + d)));
    });

  cleanup(
    keymap.bind(
      {
        up: move(-1),
        down: move(1),
        "[": move(-1),
        "]": move(1),
        t: inList(() => setFlat(!flat())),
        enter: key(() => {
          if (mode() === "branches") {
            const b = branches()[pick()];
            if (!b || b.current || blocked()) return;
            return void run(`Switching to ${b.name}…`, (d) => switchTo(d, b.name), `On ${b.name}.`).then((y) => y && mode.set("list"));
          }
          if (mode() === "stashes") {
            const s = stashes()[pick()];
            if (!s || blocked()) return;
            return void run("Applying the stash…", (d) => stashApply(d, s.ref), `Applied ${s.ref}.`);
          }
          if (mode() !== "list") return;
          const row = current()?.r;
          if (row?.dir) fold(current()!.staged ? foldedStaged : foldedUnstaged, row.key);
          else if (row) void open(row);
        }),
        r: key(() => {
          void refresh();
          if (mode() === "branches") void readBranches();
          if (mode() === "stashes") void readStashes();
          const p = patch();
          if (mode() === "diff" && p) void readPatch(p.file);
        }),
        s: inList(toggleFile),
        "shift+s": inList(() => void run("Staging everything…", stageAll, "Staged every change.")),
        "shift+u": inList(() => void run("Unstaging everything…", unstageAll, "Unstaged every change.")),
        x: key(() => (mode() === "diff" ? hunkAct("discard") : mode() === "list" ? discardFile() : undefined)),
        "shift+x": inList(() => {
          if (blocked()) return;
          confirm.set({ text: "Throw away every change, staged and untracked files too? It cannot be brought back.", yes: () => void run("Discarding everything…", discardAll, "Discarded every change.") });
        }),
        c: inList(() => ask.set({ kind: "commit", text: "" })),
        a: inList(() => ask.set({ kind: "amend", text: "" })),
        "shift+c": inList(() => ask.set({ kind: "commit-push", text: "" })),
        p: inList(pushOrAsk),
        "shift+p": inList(() => !blocked() && void run("Pulling…", pull, "Pulled.")),
        f: inList(() => void run("Fetching…", fetch, "Fetched.")),
        b: inList(() => {
          mode.set("branches");
          void readBranches();
        }),
        n: () => {
          if (confirm()) return confirm.set(undefined);
          if (!ask() && mode() === "branches") ask.set({ kind: "branch", text: "" });
        },
        z: key(() => {
          if (mode() === "stashes") return blocked() ? undefined : ask.set({ kind: "stash", text: "" });
          if (mode() !== "list") return;
          mode.set("stashes");
          pick.set(0);
          void readStashes();
        }),
        "shift+d": key(() => {
          const s = stashes()[pick()];
          if (mode() !== "stashes" || !s) return;
          confirm.set({ text: `Delete ${s.ref} (${s.text})? It cannot be brought back.`, yes: () => void run("Dropping…", (d) => stashDrop(d, s.ref), `Dropped ${s.ref}.`).then(readStashes) });
        }),
        d: inList(() => {
          const c = current();
          if (!c || c.r.dir) return;
          mode.set("diff");
          hunk.set(0);
          patch.set(undefined);
          void readPatch({ staged: c.staged, change: c.r.change });
        }),
        h: key(() => mode() === "diff" && hunkAct("toggle")),
        y: () => {
          const c = confirm();
          if (!c) return;
          confirm.set(undefined);
          c.yes();
        },
      },
      { when: "notEditing" },
    ),
  );
  // esc also closes the field while it is being edited.
  cleanup(
    keymap.bind(
      {
        escape: () => {
          if (confirm()) return confirm.set(undefined);
          if (ask()) return ask.set(undefined);
          if (problem()) return problem.set(undefined);
          if (mode() !== "list") mode.set("list");
        },
      },
      { when: "always" },
    ),
  );

  return (
    <View style={{ flex: 1, flexDirection: "column" }}>
      {/* `state()` is read first: the folder can arrive after the first frame, and an expression that read only
          `cwd()` would not be drawn again. */}
      {state() && cwd() ? header() : null}
      <Scroll style={{ flexGrow: 1 }}>{(state(), cwd()) ? content() : <Text>Open an agent to see the changes in its folder.</Text>}</Scroll>
      {foot()}
    </View>
  );

  // Pinned above the scroll: the toggle, `branch · n files` and `↑2 ↓1` once there is something to show.
  function header() {
    const s = state();
    if (!s?.ok) return null;
    const { staged, unstaged, branch, detached } = s.changes;
    const badge = syncText(sync(), detached);
    return (
      <View style={{ flexDirection: "row" }}>
        <Text>{" "}</Text>
        {staged.length + unstaged.length ? <Toggle options={["Tree", "Flat"]} value={flat() ? "Flat" : "Tree"} onChange={(v) => setFlat(v === "Flat")} /> : null}
        <View style={{ flexGrow: 1 }} />
        {badge ? <Text style={{ color: tone(sync()?.upstream ? "lv" : "at") }}>{`${badge} `}</Text> : null}
        <Muted>{detached ? `detached ${branch} ` : headText(branch, staged.length + unstaged.length)}</Muted>
      </View>
    );
  }

  /** Under the list: what runs, a failure, a confirm line or a field, then the keys. */
  function foot() {
    const hints = mode() === "diff" ? DIFF_HINTS : mode() === "branches" ? BRANCH_HINTS : mode() === "stashes" ? STASH_HINTS : HINTS;
    const p = problem();
    const c = confirm();
    const a = ask();
    return (
      <View style={{ flexDirection: "column" }}>
        {busy() ? <Notice kind="info" text={busy()} /> : null}
        {p ? <Notice kind="er" text={p.why} /> : null}
        {p ? <Text style={{ color: tone("d2") }}>{` ${p.fix} · esc hide`}</Text> : null}
        {pending() && !p ? <Notice kind="at" text={pendingText(pending())!.why} /> : null}
        {c ? <Notice kind="at" text={`${c.text}  y yes · n or esc cancel`} /> : null}
        {a ? (
          <Field
            label={`${ASK_LABEL[a.kind]} · enter ok · esc cancel`}
            value={a.text}
            onChange={({ value }: { value: string }) => ask.set({ ...a, text: value })}
            onSubmit={submit}
            autoFocus
          />
        ) : null}
        {hints.map((h) => (
          <Muted>{` ${h}`}</Muted>
        ))}
      </View>
    );
  }

  function content() {
    if (mode() === "branches") return list(branches(), (b) => `${b.current ? "● " : "  "}${b.name}${b.remote ? `  (${b.remote})` : ""}`, "No branches yet: make the first commit.");
    if (mode() === "stashes") return list(stashes(), (s) => `${s.ref}  ${s.text}`, "No stashes. z puts every change away.");
    if (mode() === "diff") return diff();
    return body();
  }

  function list<T>(items: T[], text: (t: T) => string, empty: string) {
    if (!items.length) return <Text>{empty}</Text>;
    return (
      <View>
        {items.map((it, i) => (
          <UiRow text={text(it)} selected={i === pick()} onPress={() => pick.set(i)} />
        ))}
      </View>
    );
  }

  function diff() {
    const p = patch();
    if (!p) return <Text>Reading the change…</Text>;
    const name = ` ${p.file.change.path} · ${p.file.staged ? "staged" : "unstaged"}`;
    if (!p.patch) return (
      <View>
        <Muted>{name}</Muted>
        <Text>{p.why}</Text>
      </View>
    );
    return (
      <View>
        <Muted>{name}</Muted>
        {p.patch.hunks.map((h, i) => (
          <View>
            <Text style={{ color: tone(i === hunk() ? "ac" : "ch"), fontWeight: i === hunk() ? "700" : "400" }} onPress={() => hunk.set(i)}>
              {`${i === hunk() ? "▸" : " "}${h[0]}`}
            </Text>
            {h.slice(1).map((l) => (
              <Text numberOfLines={1} style={{ color: tone(l[0] === "+" ? "ok" : l[0] === "-" ? "er" : "d2") }}>{` ${l.replace(/\r$/, "")}`}</Text>
            ))}
          </View>
        ))}
      </View>
    );
  }

  // A JSX expression redraws when the signals it reads change; a function child of <If> would run once.
  function body() {
    const s = state();
    if (!s) return <Text>Reading git…</Text>;
    if (!s.ok)
      return (
        <View>
          <Text>{s.why}</Text>
          <Text>{s.fix}</Text>
        </View>
      );
    const { staged, unstaged } = s.changes;
    if (staged.length === 0 && unstaged.length === 0) return <Text>No changes: the folder matches the last commit.</Text>;
    const key = (r: Row) => (r.dir ? `d:${r.key}` : r.change.path);
    const n = stagedRows().length;
    return (
      <View>
        {staged.length ? <Muted>{" Staged"}</Muted> : null}
        <Each of={stagedRows()} key={key}>
          {(r, i) => <UiRow {...rowProps(r(), i() === selected())} onPress={() => press(true, r(), i())} />}
        </Each>
        {unstaged.length ? <Muted>{" Unstaged"}</Muted> : null}
        <Each of={unstagedRows()} key={key}>
          {(r, i) => <UiRow {...rowProps(r(), n + i() === selected())} onPress={() => press(false, r(), i())} />}
        </Each>
      </View>
    );
  }
}
