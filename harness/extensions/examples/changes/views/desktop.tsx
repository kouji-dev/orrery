// The Changes panel on the desktop (the board's Changes panel): the branch chip with how far it is from its remote,
// fetch / pull / stashes, the staged and unstaged files (a tree or a flat list) with + to stage, − to unstage and
// ↺ to discard each, the picked file's change below them (split or unified) with its hunks, and the commit box with
// the action bar: Commit, Push, Open PR. Anything that throws work away asks first. A second press on a file opens
// it in Files; r reads again, t switches tree and flat. Same git as the terminal's (`./changes`, `./controller`).

import { notify } from "@getorrery/app";
import {
  Badge,
  Button,
  Check,
  cleanup,
  Close,
  computed,
  DiffView,
  ds,
  Empty,
  Field,
  Icon,
  IconButton,
  keymap,
  Loading,
  Modal,
  Notice,
  palette,
  Row as UiRow,
  Scroll,
  Section,
  signal,
  Text,
  Toggle,
  tone,
  View,
} from "@getorrery/app/ui";
import {
  applyHunk,
  branchProblem,
  commit,
  commitProblem,
  createBranch,
  discard,
  discardAll,
  fetch,
  hunkPlace,
  loadBranches,
  loadPatch,
  loadSides,
  loadStashes,
  openFile,
  openPr,
  pendingText,
  phase,
  pull,
  rowProps,
  rows,
  stage,
  stageAll,
  stashApply,
  stashDrop,
  stashSave,
  switchTo,
  syncText,
  trailing,
  unstage,
  unstageAll,
  type Branch,
  type FileChange,
  type HunkAction,
  type Patch,
  type Row,
  type Sides,
  type Stash,
} from "./changes";
import { controller } from "./controller";

type Pick = { staged: boolean; path: string };
type Confirm = { title: string; text: string; yes: string; run: () => void };

export default function DesktopChanges() {
  const pick = signal<Pick | undefined>(undefined);
  const sides = signal<Sides | "reading" | undefined>(undefined);
  const patch = signal<Patch | undefined>(undefined);
  const g = controller((dir) => readSides(dir));
  const { state, sync, busy, problem, cwd, changes, refresh, run, pending } = g;
  const flat = signal(false);
  const folded = { s: signal<ReadonlySet<string>>(new Set()), u: signal<ReadonlySet<string>>(new Set()) };
  const split = signal(true);
  const message = signal("");
  const amend = signal(false);
  const andPush = signal(false);
  const confirm = signal<Confirm | undefined>(undefined);
  const sheet = signal<"" | "branches" | "stashes" | "upstream">("");
  const branches = signal<Branch[] | undefined>(undefined);
  const stashes = signal<Stash[] | undefined>(undefined);
  const newBranch = signal("");
  const stashNote = signal("");
  const sheetProblem = signal("");

  const picked = (): FileChange | undefined => {
    const p = pick();
    return p && (p.staged ? changes().staged : changes().unstaged).find((c) => c.path === p.path);
  };
  async function readSides(dir: string) {
    const c = picked();
    const p = pick();
    if (!c || !p) return sides.set(undefined);
    if (!sides()) sides.set("reading");
    const s = await loadSides(dir, c, p.staged);
    const h = s.ok ? await loadPatch(dir, c, p.staged) : undefined;
    if (pick() !== p) return;
    sides.set(s);
    patch.set(h?.ok ? h.patch : undefined);
  }

  const press = async (staged: boolean, r: Row) => {
    const dir = cwd();
    if (!dir) return;
    if (r.dir) {
      const f = staged ? folded.s : folded.u;
      const next = new Set(f());
      if (!next.delete(r.key)) next.add(r.key);
      return f.set(next);
    }
    const p = pick();
    if (p && p.staged === staged && p.path === r.change.path) {
      const why = await openFile(dir, r.change);
      if (why) notify(why);
      return;
    }
    pick.set({ staged, path: r.change.path });
    sides.set("reading");
    patch.set(undefined);
    void readSides(dir);
  };
  const move = (staged: boolean, c: FileChange) =>
    run(staged ? "Unstaging…" : "Staging…", (d) => (staged ? unstage(d, c.path) : stage(d, c.path))).then((ok) => {
      const p = pick();
      if (ok && p && p.path === c.path) pick.set({ staged: !staged, path: c.path });
    });
  /** A destructive action is off while a merge or rebase is half done: the reason shows instead. */
  const blocked = () => {
    const p = pendingText(pending());
    if (p) problem.set(p);
    return !!p;
  };
  const ask = (c: Confirm) => !blocked() && confirm.set(c);
  const discardOne = (c: FileChange) =>
    ask({
      title: c.kind === "untracked" ? "Delete this file?" : "Discard these changes?",
      text: c.kind === "untracked" ? `${c.path} is not in git: deleting it cannot be undone.` : `The changes to ${c.path} that are not staged go back to the last staged state. This cannot be undone.`,
      yes: c.kind === "untracked" ? "Delete" : "Discard",
      run: () => void run("Discarding…", (d) => discard(d, c), `Discarded ${c.path}`),
    });
  const hunk = (i: number, how: HunkAction) => {
    const p = patch();
    if (!p) return;
    const go = () => void run(how === "discard" ? "Discarding the hunk…" : how === "stage" ? "Staging the hunk…" : "Unstaging the hunk…", (d) => applyHunk(d, p, i, how));
    if (how !== "discard") return go();
    ask({ title: "Discard this hunk?", text: `The change at ${hunkPlace(p.hunks[i][0])} goes back to the staged state. This cannot be undone.`, yes: "Discard", run: go });
  };

  function doCommit() {
    const { staged, branch } = changes();
    const why = commitProblem(message(), staged.length, amend(), pending());
    if (why) return problem.set(why);
    const a = amend();
    void run(a ? "Amending…" : "Committing…", (d) => commit(d, message(), a), a ? "Amended the last commit." : `Committed on ${branch}.`).then((ok) => {
      if (!ok) return;
      message.set("");
      amend.set(false);
      if (andPush()) doPush();
    });
  }
  function doPush() {
    if (g.needsUpstream()) return sheet.set("upstream");
    void g.pushNow();
  }
  async function openSheet(which: "branches" | "stashes") {
    const dir = cwd();
    if (!dir) return;
    sheetProblem.set("");
    sheet.set(which);
    if (which === "branches") {
      branches.set(undefined);
      const r = await loadBranches(dir);
      if (r.ok) branches.set(r.branches);
      else sheetProblem.set(`${r.why} ${r.fix}`);
    } else {
      stashes.set(undefined);
      const r = await loadStashes(dir);
      if (r.ok) stashes.set(r.stashes);
      else sheetProblem.set(`${r.why} ${r.fix}`);
    }
  }

  cleanup(
    keymap.bind(
      {
        r: () => void refresh(),
        t: () => flat.set(!flat()),
        escape: () => (confirm() ? confirm.set(undefined) : sheet() ? sheet.set("") : pick.set(undefined)),
      },
      { when: "notEditing" },
    ),
  );

  // Nothing but the kit's Loading at the full size until the folder's first answer: no header, list or commit box
  // drawn small, then jumping when it arrives. A computed: a new status (same phase) keeps the list and its scroll.
  const now = computed(() => phase(cwd(), state()));
  return (
    <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.panel }}>
      {now() === "ready" ? header() : null}
      {notices()}
      {now() === "ready" ? (
        <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{list()}</Scroll>
      ) : now() === "loading" ? (
        <View style={{ flexGrow: 1, flexBasis: 0, paddingHorizontal: 12, paddingVertical: 8 }}>
          <Loading text="Reading git…" rows={6} />
        </View>
      ) : (
        <View style={{ flexGrow: 1, flexBasis: 0, justifyContent: "center" }}>
          <Empty icon="branch" text="Open an agent to see the changes in its folder." />
        </View>
      )}
      {diff()}
      {commitBox()}
      {sheets()}
      {confirmSheet()}
    </View>
  );

  function header() {
    const { staged, unstaged, branch, detached } = changes();
    const n = staged.length + unstaged.length;
    const badge = syncText(sync(), detached);
    return (
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingHorizontal: 8, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        {/* The branch chip: a press lists the branches. */}
        <View
          onPress={() => cwd() && state()?.ok && void openSheet("branches")}
          hoverStyle={{ borderColor: ds.hair2 }}
          style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 24, paddingHorizontal: 8, flexShrink: 1, minWidth: 0, borderRadius: 12, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, cursor: "pointer" }}
        >
          <Icon name="branch" size={13} />
          <Text style={{ numberOfLines: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{detached ? `detached ${branch}` : branch || "…"}</Text>
          <Icon name="chevron-down" size={11} />
        </View>
        {badge ? <Badge text={badge} tint={sync()?.upstream && !sync()?.gone ? "lv" : "at"} /> : null}
        {n ? <Text style={{ fontSize: 12, color: palette.dd, flexShrink: 0 }}>{`${n}`}</Text> : null}
        <View style={{ flexGrow: 1 }} />
        <IconButton icon="layers" size={26} title={flat() ? "Show as a tree (t)" : "Show as a flat list (t)"} active={!flat()} onPress={() => flat.set(!flat())} />
        <IconButton icon="download" size={26} title="Fetch" onPress={() => void run("Fetching…", fetch, "Fetched.")} />
        <IconButton icon="pull" size={26} title="Pull (fast-forward only)" onPress={() => !blocked() && void run("Pulling…", pull, "Pulled.")} />
        <IconButton icon="archive" size={26} title="Stashes" onPress={() => cwd() && state()?.ok && void openSheet("stashes")} />
        <IconButton icon="refresh" size={26} title="Read again (r)" onPress={() => void refresh()} />
      </View>
    );
  }

  /** What runs now, the last failure (git's words and the fix) and a half-done merge or rebase. */
  function notices() {
    const p = problem();
    const pend = pendingText(pending());
    if (!busy() && !p && !pend) return null;
    return (
      <View style={{ flexDirection: "column", gap: 6, padding: 8, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair }}>
        {busy() ? <Notice kind="info" text={busy()} /> : null}
        {p ? (
          <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 4 }}>
            <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, gap: 4 }}>
              <Notice kind="er" text={p.why} />
              <Text style={{ fontSize: 12, color: palette.d2 }}>{p.fix}</Text>
            </View>
            <Close onPress={() => problem.set(undefined)} />
          </View>
        ) : null}
        {pend && !p ? <Notice kind="at" text={`${pend.why} ${pend.fix}`} /> : null}
      </View>
    );
  }

  function quiet(text: string) {
    return (
      <View style={{ padding: 16 }}>
        <Text style={{ color: palette.d }}>{text}</Text>
      </View>
    );
  }

  // Drawn once the first answer is in (`phase`): no agent and loading are drawn in its place.
  function list() {
    const s = state();
    if (!s) return null;
    if (!s.ok)
      return (
        <View style={{ padding: 10, gap: 8, alignItems: "flex-start" }}>
          <Notice kind="er" text={s.why} />
          <Text style={{ color: palette.d2 }}>{s.fix}</Text>
          <Button text="Try again" onPress={() => void refresh()} />
        </View>
      );
    const { staged, unstaged } = s.changes;
    if (!staged.length && !unstaged.length) return quiet("No changes: the folder matches the last commit.");
    return (
      <View style={{ flexDirection: "column", paddingBottom: 6 }}>
        {staged.length ? section(true, staged) : null}
        {unstaged.length ? section(false, unstaged) : null}
      </View>
    );
  }

  function section(staged: boolean, files: FileChange[]) {
    const p = pick();
    const right = staged ? (
      <IconButton icon="minus" size={22} title="Unstage all" onPress={() => void run("Unstaging everything…", unstageAll)} />
    ) : (
      <View style={{ flexDirection: "row", gap: 2 }}>
        {pending() ? null : (
          <IconButton
            icon="discard"
            size={22}
            title="Discard all"
            onPress={() =>
              ask({
                title: "Discard every change?",
                text: "Every change goes back to the last commit, staged ones and new files too. This cannot be undone.",
                yes: "Discard all",
                run: () => void run("Discarding everything…", discardAll, "Discarded every change."),
              })
            }
          />
        )}
        <IconButton icon="plus" size={22} title="Stage all" onPress={() => void run("Staging everything…", stageAll)} />
      </View>
    );
    return (
      <Section title={`${staged ? "Staged" : "Changes"} · ${files.length}`} right={right}>
        {rows(files, !flat(), staged ? folded.s() : folded.u()).map((r) => {
          const on = !r.dir && !!p && p.staged === staged && p.path === r.change.path;
          return <UiRow {...rowProps(r, on)} onPress={() => void press(staged, r)} trailing={r.dir ? null : end(staged, r.change)} />;
        })}
      </Section>
    );
  }

  /** A file row's end: its counts, then ↺ (discard, unstaged only) and + (stage) or − (unstage). */
  function end(staged: boolean, c: FileChange) {
    const t = trailing(c) ?? [];
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 2, flexShrink: 0 }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 11 }}>
          {t.map(([text, tn]) => (
            <Text style={{ color: tone(tn) }}>{text}</Text>
          ))}
        </Text>
        {!staged && !pending() && c.kind !== "conflict" ? <IconButton icon="discard" size={22} title={c.kind === "untracked" ? "Delete" : "Discard"} onPress={() => discardOne(c)} /> : null}
        <IconButton icon={staged ? "minus" : "plus"} size={22} title={staged ? "Unstage" : "Stage"} onPress={() => void move(staged, c)} />
      </View>
    );
  }

  function diff() {
    const c = picked();
    const p = pick();
    if (!c || !p) return null;
    const s = sides();
    const name = c.path.replace(/\/$/, "");
    return (
      <View style={{ flexGrow: 1.4, flexBasis: 0, flexDirection: "column", borderTopWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 34, gap: 6, paddingHorizontal: 10, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
          <Icon name="diff" size={14} />
          <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>
            {c.from ? `${c.from} → ${name}` : name}
          </Text>
          <Text style={{ fontSize: 11, color: palette.dd }}>{p.staged ? "staged" : "unstaged"}</Text>
          <Toggle options={["Split", "Unified"]} value={split() ? "Split" : "Unified"} onChange={(v) => split.set(v === "Split")} />
          <Close onPress={() => pick.set(undefined)} />
        </View>
        {hunks(p.staged)}
        {!s || s === "reading" ? (
          quiet("Reading the change…")
        ) : !s.ok ? (
          <View style={{ padding: 10, gap: 6 }}>
            <Notice kind={/over 1 MB|binary/.test(s.why) ? "info" : "er"} text={s.why} />
            <Text style={{ color: palette.d2 }}>{s.fix}</Text>
          </View>
        ) : (
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
            <DiffView
              style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0 }}
              oldValue={s.old}
              newValue={s.new}
              language={name.slice(name.lastIndexOf("/") + 1)}
              layout={split() ? "split" : "unified"}
              fontFamily={ds.mono}
            />
          </View>
        )}
      </View>
    );
  }

  /** One line per hunk: where it is, then stage or unstage it, and discard it when it is not staged. */
  function hunks(staged: boolean) {
    const p = patch();
    if (!p || p.hunks.length === 0) return null;
    return (
      <Scroll style={{ maxHeight: 112, flexShrink: 0, borderBottomWidth: 1, borderColor: ds.hair }}>
        {p.hunks.map((h, i) => (
          <View style={{ flexDirection: "row", alignItems: "center", height: 28, gap: 4, paddingLeft: 10, paddingRight: 6 }}>
            <Text style={{ numberOfLines: 1, minWidth: 0, flexGrow: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.ch }}>{`${i + 1} · ${hunkPlace(h[0])}`}</Text>
            {!staged && !pending() ? <Button size="sm" kind="ghost" text="Discard" onPress={() => hunk(i, "discard")} /> : null}
            <Button size="sm" text={staged ? "Unstage" : "Stage"} onPress={() => hunk(i, staged ? "unstage" : "stage")} />
          </View>
        ))}
      </Scroll>
    );
  }

  /** The commit box and the action bar: Commit (or Amend), Push, Open PR. */
  function commitBox() {
    const s = state();
    if (!cwd() || !s?.ok) return null;
    const { staged, detached } = s.changes;
    const y = sync();
    const canPr = !!y?.upstream && !y.gone && y.ahead === 0 && !detached;
    const label = amend() ? (andPush() ? "Amend & push" : "Amend") : andPush() ? "Commit & push" : "Commit";
    return (
      <View style={{ flexDirection: "column", gap: 8, padding: 10, flexShrink: 0, borderTopWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Field
          value={message()}
          onChange={({ value }: { value: string }) => message.set(value)}
          onSubmit={doCommit}
          placeholder={amend() ? "New message (empty keeps the last one)" : staged.length ? `Message for ${staged.length} staged ${staged.length === 1 ? "file" : "files"}` : "Stage files, then say what changed"}
        />
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 12 }}>
          <Check checked={amend()} label="Amend last commit" onChange={(v) => amend.set(v)} disabled={!!pending()} />
          <Check checked={andPush()} label="Push after" onChange={(v) => andPush.set(v)} />
        </View>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
          <Button kind="primary" icon="commit" text={label} disabled={!!busy()} onPress={doCommit} />
          <Button icon="push" text={y?.ahead ? `Push ↑${y.ahead}` : "Push"} disabled={!!busy() || detached} onPress={doPush} />
          <View style={{ flexGrow: 1 }} />
          <Button kind="ghost" icon="pr" text="Open PR" disabled={!canPr || !!busy()} onPress={() => void run("Opening the pull request page…", openPr)} />
        </View>
        {!canPr && !detached ? <Text style={{ fontSize: 11, color: palette.dd }}>{y?.upstream ? "Push first to open a pull request." : "Push the branch first to open a pull request."}</Text> : null}
      </View>
    );
  }

  function sheets() {
    const w = sheet();
    if (!w) return null;
    const close = () => sheet.set("");
    if (w === "upstream") {
      const b = changes().branch;
      return (
        <Modal
          title={`Push ${b}`}
          width={420}
          onClose={close}
          footer={[
            <Button kind="ghost" text="Cancel" onPress={close} />,
            <Button
              kind="primary"
              icon="push"
              text="Push and track"
              onPress={() => {
                close();
                void g.pushNow(true);
              }}
            />,
          ]}
        >
          <Text style={{ color: palette.d2 }}>{`${b} tracks no remote branch yet. It will be pushed under the same name and tracked from now on (--set-upstream).`}</Text>
        </Modal>
      );
    }
    if (w === "branches") {
      const list = branches();
      const create = () => {
        const why = branchProblem(newBranch(), list ?? []);
        if (why) return sheetProblem.set(`${why.why} ${why.fix}`);
        const name = newBranch().trim();
        close();
        newBranch.set("");
        void run(`Creating ${name}…`, (d) => createBranch(d, name), `On ${name}.`);
      };
      return (
        <Modal title="Branches" width={440} onClose={close}>
          {pending() ? <Notice kind="at" text={pendingText(pending())!.why} /> : null}
          <View style={{ flexDirection: "row", gap: 6, alignItems: "flex-end" }}>
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
              <Field label="New branch from here" value={newBranch()} onChange={({ value }: { value: string }) => newBranch.set(value)} onSubmit={create} placeholder="feat/retry-webhooks" />
            </View>
            <Button kind="primary" icon="plus" text="Create" onPress={create} />
          </View>
          {sheetProblem() ? <Notice kind="er" text={sheetProblem()} /> : null}
          {!list ? (
            <Text style={{ color: palette.d }}>Reading the branches…</Text>
          ) : !list.length ? (
            <Text style={{ color: palette.d }}>No branches yet: make the first commit.</Text>
          ) : (
            <View style={{ flexDirection: "column" }}>
              {list.map((b) => (
                <UiRow
                  glyph={b.current ? "check" : "branch"}
                  glyphTone={b.current ? "ok" : "d"}
                  text={b.name}
                  note={b.current ? "current" : b.remote ? `on ${b.remote}` : undefined}
                  selected={b.current}
                  quiet
                  onPress={() => {
                    if (b.current || blocked()) return;
                    close();
                    void run(`Switching to ${b.name}…`, (d) => switchTo(d, b.name), `On ${b.name}.`);
                  }}
                />
              ))}
            </View>
          )}
        </Modal>
      );
    }
    const list = stashes();
    const save = () => {
      if (blocked()) return;
      const note = stashNote();
      void run("Stashing…", (d) => stashSave(d, note), "Stashed the changes.").then((ok) => {
        if (ok) stashNote.set("");
        void openSheet("stashes");
      });
    };
    return (
      <Modal title="Stashes" width={460} onClose={close}>
        <View style={{ flexDirection: "row", gap: 6, alignItems: "flex-end" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
            <Field label="Put every change away" value={stashNote()} onChange={({ value }: { value: string }) => stashNote.set(value)} onSubmit={save} placeholder="A note (optional)" />
          </View>
          <Button kind="primary" icon="archive" text="Stash" disabled={!!pending()} onPress={save} />
        </View>
        {sheetProblem() ? <Notice kind="er" text={sheetProblem()} /> : null}
        {!list ? (
          <Text style={{ color: palette.d }}>Reading the stashes…</Text>
        ) : !list.length ? (
          <Text style={{ color: palette.d }}>No stashes. A stash keeps changes aside without a commit.</Text>
        ) : (
          <View style={{ flexDirection: "column" }}>
            {list.map((s) => (
              <UiRow
                glyph="archive"
                text={s.ref}
                note={s.text}
                quiet
                trailing={
                  <View style={{ flexDirection: "row", gap: 4 }}>
                    <Button size="sm" text="Apply" disabled={!!pending()} onPress={() => !blocked() && void run("Applying the stash…", (d) => stashApply(d, s.ref), `Applied ${s.ref}.`).then(close)} />
                    <IconButton
                      icon="trash"
                      size={22}
                      title="Drop"
                      onPress={() =>
                        confirm.set({
                          title: "Drop this stash?",
                          text: `${s.ref} (${s.text}) is deleted for good. This cannot be undone.`,
                          yes: "Drop",
                          run: () => void run("Dropping…", (d) => stashDrop(d, s.ref), `Dropped ${s.ref}.`).then(() => openSheet("stashes")),
                        })
                      }
                    />
                  </View>
                }
              />
            ))}
          </View>
        )}
      </Modal>
    );
  }

  function confirmSheet() {
    const c = confirm();
    if (!c) return null;
    const close = () => confirm.set(undefined);
    return (
      <Modal
        title={c.title}
        width={400}
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button
            kind="danger"
            text={c.yes}
            onPress={() => {
              close();
              c.run();
            }}
          />,
        ]}
      >
        <Text style={{ color: palette.d2 }}>{c.text}</Text>
      </Modal>
    );
  }
}
