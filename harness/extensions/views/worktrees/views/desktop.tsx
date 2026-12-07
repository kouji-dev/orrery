// The Worktrees tab on the desktop: the repository's worktrees, the main one first, each with its branch, how far
// it is ahead of and behind its upstream, its changed files and the agents working in it. A row's press selects
// it; New agent here, Lock or Unlock, and Delete (asked first; git refuses a worktree with changes), act on it. New
// worktree makes one for a new branch from a base picked, beside the main one. Prune (asked first) forgets the
// worktrees whose folder is gone. Same logic and keys as the terminal's (`./worktrees`).

import { agents, focused, notify, type Agent } from "@getorrery/app";
import { Badge, Button, cleanup, computed, ds, effect, Empty, Field, Icon, IconButton, keymap, Loading, Modal, Notice, palette, Pick, Scroll, signal, Text, View } from "@getorrery/app/ui";
import { createWorktree, loadBranches, loadStatus, loadWorktrees, newAgentIn, pruneWorktrees, removeWorktree, samePath, setLocked, type Listed, type Problem, type Worktree, type WtStatus } from "./worktrees";


const DOT: Record<Agent["state"], string> = { running: palette.lv, "needs-you": palette.at, exited: palette.dd };
const base = (p: string) => p.slice(Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")) + 1);

export default function DesktopWorktrees() {
  const listed = signal<Listed | undefined>(undefined);
  const states = signal<Record<string, WtStatus | undefined>>({});
  const selected = signal(0);
  const naming = signal(false);
  const branch = signal("");
  const from = signal("");
  const bases = signal<string[]>([]);
  const pruning = signal(false);
  const asking = signal<string | undefined>(undefined);
  const problem = signal<Problem | undefined>(undefined);
  const busy = signal(false);
  let last: Agent | undefined;
  const cwd = computed(() => (last = focused() ?? last ?? agents()[0])?.cwd);
  const list = () => {
    const l = listed();
    return l?.ok ? l.worktrees : [];
  };

  const load = async () => {
    const c = cwd();
    if (!c) return;
    const l = await loadWorktrees(c);
    listed.set(l);
    selected.set(Math.min(selected(), Math.max(0, list().length - 1)));
    if (!l.ok) return;
    // Each worktree's state in its own folder, all at once: a slow one does not hold the others.
    const read = await Promise.all(l.worktrees.map(async (w) => [w.path, w.bare || w.prunable ? undefined : await loadStatus(w.path)] as const));
    states.set(Object.fromEntries(read));
  };
  const create = async () => {
    const c = cwd();
    const main = list()[0];
    if (!c || !main || busy()) return;
    busy.set(true);
    const r = await createWorktree(c, main.path, branch().trim(), from() || undefined);
    busy.set(false);
    if (!r.ok) return problem.set(r);
    problem.set(undefined);
    naming.set(false);
    notify(`Worktree made: ${r.path}`);
    void load();
  };
  const here = async (w: Worktree) => {
    if (w.bare || w.prunable) return;
    const r = await newAgentIn(w.path);
    problem.set(r.ok ? undefined : r);
  };
  const remove = async (w: Worktree) => {
    const c = cwd();
    asking.set(undefined);
    if (!c) return;
    busy.set(true);
    const r = await removeWorktree(c, w.path);
    busy.set(false);
    problem.set(r.ok ? undefined : r);
    if (r.ok) {
      notify(`Worktree deleted: ${w.path}. Its branch ${w.branch || "(detached)"} is kept.`);
      void load();
    }
  };
  const startNaming = async () => {
    const c = cwd();
    if (!c || !list().length) return;
    branch.set("");
    problem.set(undefined);
    naming.set(true);
    const bs = await loadBranches(c);
    bases.set(bs);
    from.set(bs.includes(list()[0].branch) ? list()[0].branch : (bs[0] ?? ""));
  };
  const lock = async (w: Worktree) => {
    const c = cwd();
    if (!c) return;
    const r = await setLocked(c, w.path, !w.locked);
    problem.set(r.ok ? undefined : r);
    if (r.ok) void load();
  };
  const prune = async () => {
    const c = cwd();
    pruning.set(false);
    if (!c) return;
    busy.set(true);
    const r = await pruneWorktrees(c);
    busy.set(false);
    problem.set(r.ok ? undefined : r);
    if (r.ok) {
      notify("Worktrees whose folder was gone are forgotten. Their branches stay.");
      void load();
    }
  };
  const stale = () => list().filter((w) => w.prunable).length;

  effect(() => {
    cwd();
    void load();
  });
  cleanup(
    keymap.bind(
      {
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(list().length - 1, i + 1)),
        enter: () => {
          const w = list()[selected()];
          if (w) void here(w);
        },
        n: () => void startNaming(),
        l: () => {
          const w = list()[selected()];
          if (w && selected() > 0 && !w.bare) void lock(w);
        },
        p: () => (stale() ? pruning.set(true) : notify("No worktree's folder is gone: nothing to prune.")),
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        naming.set(false);
        asking.set(undefined);
        pruning.set(false);
      },
      { when: "always" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Icon name="branch" size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, fontSize: 13, fontWeight: "600", color: palette.ink }}>Worktrees</Text>
        {listed()?.ok ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{String(list().length)}</Text> : null}
        <View style={{ flexGrow: 1 }} />
        {stale() ? <Button kind="ghost" size="sm" icon="trash" text={`Prune ${stale()}`} onPress={() => pruning.set(true)} /> : null}
        <Button size="sm" icon="plus" text="New worktree" disabled={!list().length || naming()} onPress={() => void startNaming()} />
        <IconButton icon="refresh" size={24} title="Read again (r)" onPress={() => void load()} />
      </View>
      {naming() ? (
        <View style={{ flexDirection: "row", alignItems: "flex-end", flexWrap: "wrap", gap: 8, padding: 10, borderBottomWidth: 1, borderColor: ds.hair }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 160 }}>
            <Field
              label="New branch, beside the main worktree"
              value={branch()}
              onChange={({ value }: { value: string }) => branch.set(value)}
              onSubmit={create}
              submitBehavior="submit"
              placeholder="fix/login"
              autoFocus
            />
          </View>
          {bases().length ? (
            <View style={{ flexDirection: "column", gap: 6 }}>
              <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.4, color: palette.d }}>FROM</Text>
              <Pick options={bases()} value={from()} onChange={(v) => from.set(v)} width={18} />
            </View>
          ) : null}
          <Button kind="primary" text={busy() ? "Making…" : "Make"} disabled={busy()} onPress={() => void create()} />
          <Button kind="ghost" text="Cancel" onPress={() => naming.set(false)} />
        </View>
      ) : null}
      {problem() ? (
        <View style={{ padding: 8 }}>
          <Notice kind="er" text={`${problem()!.why} ${problem()!.fix}`} />
        </View>
      ) : null}
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
      {pruning() ? (
        <Modal
          title="Prune worktrees"
          width={420}
          onClose={() => pruning.set(false)}
          footer={[<Button kind="ghost" text="Keep" onPress={() => pruning.set(false)} />, <Button kind="danger" text={busy() ? "Pruning…" : "Prune"} disabled={busy()} onPress={() => void prune()} />]}
        >
          <Text style={{ fontSize: 14, color: palette.d2 }}>
            {`git forgets the ${stale()} worktree${stale() === 1 ? "" : "s"} whose folder is gone. Their branches and commits stay; a locked one is kept.`}
          </Text>
        </Modal>
      ) : null}
    </View>
  );

  function body() {
    if (!cwd()) return <Empty icon="branch" text="No session open" body="Open a session in a git repository to see its worktrees." />;
    const l = listed();
    if (!l) return <View style={{ padding: 12 }}><Loading text="Reading worktrees…" rows={3} /></View>;
    if (!l.ok) return <Empty icon="warning" text={l.why} body={l.fix} action={<Button text="Read again" icon="refresh" onPress={() => void load()} />} />;
    return (
      <View style={{ flexDirection: "column", paddingBottom: 8 }}>
        <Each of={l.worktrees} key={(w: Worktree) => w.path}>
          {(w: () => Worktree, i: () => number) => (
            <View style={{ flexDirection: "column" }}>
              {row(w(), i())}
              {i() === selected() ? actions(w(), i()) : null}
            </View>
          )}
        </Each>
      </View>
    );
  }

  function row(w: Worktree, i: number) {
    const sel = i === selected();
    const st = states()[w.path];
    const on = agents().filter((a) => samePath(a.cwd, w.path));
    return (
      <View
        onPress={() => {
          asking.set(undefined);
          selected.set(i);
        }}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "row",
          alignItems: "center",
          gap: 10,
          minHeight: 48,
          paddingVertical: 6,
          paddingLeft: 10,
          paddingRight: 12,
          borderLeftWidth: 2,
          borderLeftColor: sel ? palette.pri : "transparent",
          borderBottomWidth: 1,
          borderBottomColor: ds.hair,
          backgroundColor: sel ? palette.sel : "transparent",
          cursor: "pointer",
          opacity: w.prunable ? 0.6 : 1,
        }}
      >
        <Icon name={i === 0 ? "home" : "branch"} size={14} color={sel ? palette.ac : palette.d} />
        <View style={{ flexDirection: "column", flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6, height: 20, overflow: "hidden" }}>
            <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 14, fontWeight: "500", color: sel ? palette.ink : palette.d2 }}>
              {w.branch || `detached at ${w.head}`}
            </Text>
            {i === 0 ? <Badge text="main" tint="d" /> : null}
            {w.locked ? <Badge text="locked" tint="at" /> : null}
            {w.bare ? <Badge text="bare" tint="d" /> : null}
            {w.prunable ? <Badge text="✗ folder gone" tint="er" /> : null}
          </View>
          <View style={{ flexDirection: "row", height: 16, overflow: "hidden" }}>
            <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, lineHeight: 16, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>
              {`${w.head} · ${base(w.path)}`}
            </Text>
          </View>
          {on.length ? (
            <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
              {on.map((a) => (
                <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
                  <View style={{ width: 6, height: 6, borderRadius: 3, backgroundColor: DOT[a.state] ?? palette.dd }} />
                  <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{a.name}</Text>
                </View>
              ))}
            </View>
          ) : null}
        </View>
        {trail(st)}
      </View>
    );
  }

  /** Ahead/behind and the changed files, flush right; `…` while it is read. */
  function trail(st: WtStatus | undefined) {
    if (!st) return null;
    return (
      <View style={{ flexDirection: "column", alignItems: "flex-end", gap: 2, flexShrink: 0 }}>
        {st.ahead !== undefined ? (
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: st.ahead || st.behind ? palette.d2 : palette.dd }}>{`↑${st.ahead} ↓${st.behind}`}</Text>
        ) : (
          <Text style={{ fontSize: 11, color: palette.dd }}>no upstream</Text>
        )}
        {st.changed ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.at }}>{`● ${st.changed} changed`}</Text> : <Text style={{ fontSize: 11, color: palette.dd }}>clean</Text>}
      </View>
    );
  }

  /** Under the selected row: New agent here and Delete (not on the main one); or Delete's question. */
  function actions(w: Worktree, i: number) {
    const pad = { flexDirection: "row" as const, alignItems: "center" as const, flexWrap: "wrap" as const, gap: 6, paddingLeft: 36, paddingRight: 12, paddingVertical: 6, backgroundColor: palette.sel, borderBottomWidth: 1, borderColor: ds.hair };
    if (asking() === w.path)
      return (
        <View style={pad}>
          <Text style={{ fontSize: 13, color: palette.ink }}>{`Delete the folder ${base(w.path)}? Its branch stays.`}</Text>
          <Button kind="danger" size="sm" text={busy() ? "Deleting…" : "Delete"} disabled={busy()} onPress={() => void remove(w)} />
          <Button size="sm" text="Keep" onPress={() => asking.set(undefined)} />
        </View>
      );
    return (
      <View style={pad}>
        <Button kind="primary" size="sm" icon="plus" text="New agent here" disabled={w.bare || w.prunable} onPress={() => void here(w)} />
        {i > 0 && !w.bare ? <Button kind="ghost" size="sm" icon="lock" text={w.locked ? "Unlock" : "Lock"} onPress={() => void lock(w)} /> : null}
        {i > 0 && !w.bare ? <Button kind="ghost" size="sm" icon="trash" text="Delete" onPress={() => asking.set(w.path)} /> : null}
      </View>
    );
  }
}
