// New agent (board: Spawn Agent) and the first run's question. The logic is the terminal's (`startModel`):
// launchers found here first, then not installed, then Other command; where; the project and folder; the branch
// and a new worktree (git through the host, `orrery.git`); a first prompt sent only after the Send question; Start.
import { cleanup, effect, signal, Text, View } from "nsh";
import { Badge, Button, Field, Modal, Muted, Notice, OnOff, Pick, ds, keymap, palette } from "@getorrery/app/ui";
import { askToSend, startModel, type Launcher } from "app/panels.js";
import { call, explain, params, typeTo } from "app/orrery.js";
import { LOCAL, badge, machines, say, screen, tabs } from "app/state.js";
import { projects, sameFolder } from "../bits.js";
import { BRANCHES, HEAD, branchProblem, commandLine, parseBranches, parseHead, worktreeArgs, worktreeDir, worktreeRefusal } from "../spawn.js";

/** The host's git on a machine: `{ code, out, err }` when git ran (any exit code); a rejection when refused. */
type Ran = { code: number; out: string; err: string };
const git = (machine: string, folder: string, args: string[]) => call<Ran>("git", { folder, machine, args });
type Repo =
  | { s: "asking" | "none" | "nohost" }
  | { s: "failed"; why: string }
  | { s: "repo"; top: string; current: string; branches: string[] };
const NEW = "\u0000new";

// The board's section names (`.cs-sec`) are as written; the kit's Field labels (Folder, First prompt) are uppercase.
const label = (t: string) => <Text style={{ fontSize: 12, fontWeight: "500", color: palette.d }}>{t}</Text>;

/** A launcher tile (the board's Agent row, `.o-chip` 36 high): its glyph on its brand's tint, its title. */
function Tile(p: { on: boolean; glyph: string; color?: string | null; title: string; onPress: () => void }) {
  return (
    <View
      onPress={p.onPress}
      hoverStyle={{ borderColor: p.on ? ds.onRing : ds.hair2 }}
      style={{ height: 36, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, borderRadius: 18, borderWidth: 1, borderColor: p.on ? ds.onRing : ds.hair, backgroundColor: p.on ? palette.bgAc : palette.bar, cursor: "pointer" }}
    >
      <View style={{ width: 18, height: 18, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: p.color ? `${p.color}1f` : palette.bar, flexShrink: 0 }}>
        <Text style={{ fontSize: 12, fontWeight: "500", color: p.color ?? palette.d2 }}>{p.glyph}</Text>
      </View>
      <Text style={{ numberOfLines: 1, fontSize: 12, color: p.on ? palette.ink : palette.d2 }}>{p.title}</Text>
    </View>
  );
}

export function NewAgent(p: { first: boolean; size: () => { cols: number; rows: number }; opened: (i: number) => void }) {
  const prompt = signal("");
  // The first prompt types nothing by itself: the Send question asks first, as for any text sent to an agent.
  const opened = (i: number) => {
    p.opened(i);
    const text = prompt().trim();
    const t = tabs()[i];
    if (!text || !t) return;
    if (t.kind !== "agent") return say(`${t.name} opened: type the first prompt in its input`);
    askToSend({ ext: "New agent", agent: t.name, text, go: () => typeTo(t.machine, t.terminal, `\x1b[200~${text}\x1b[201~\r`), no: () => {} });
  };
  const m = startModel({ size: p.size, opened });
  const { launchers, failed, pick, other, on, saved, remote, folder, choices, missing, own, resumes, problem, model, effort, models, efforts, picked } = m;
  const close = () => (p.first ? undefined : screen.set(null));

  // The folder's repository: asked a moment after the folder stops changing, on the machine the agent runs on.
  const repo = signal<Repo>({ s: "none" });
  const branch = signal("");
  const typed = signal("");
  const making = () => branch() === NEW;
  const chosen = () => (making() ? typed().trim() : branch());
  const worktree = signal(false);
  const busy = signal(false);
  let asked = 0;
  effect(() => {
    const f = folder().trim();
    const where = on();
    const n = ++asked;
    repo.set({ s: f && !saved ? "asking" : "none" });
    if (!f || saved) return;
    const late = (fn: (v: any) => void) => (v: any) => (n === asked ? fn(v) : undefined);
    const lost = late((e: any) => repo.set(/handles no/.test(String(e?.message ?? e)) ? { s: "nohost" } : { s: "failed", why: explain(e) }));
    const t = setTimeout(() => {
      git(where, f, HEAD).then(
        late((h: Ran) => {
          const head = h.code === 0 ? parseHead(h.out) : null;
          if (!head) return repo.set({ s: "none" });
          git(where, head.top, BRANCHES).then(
            late((b: Ran) => {
              repo.set({ s: "repo", top: head.top, current: head.branch, branches: b.code === 0 ? parseBranches(b.out) : [head.branch] });
              branch.set(head.branch);
            }),
            lost,
          );
        }),
        lost,
      );
    }, 300);
    cleanup(() => clearTimeout(t));
  });
  const wtDir = () => {
    const r = repo();
    return r.s === "repo" && worktree() && chosen() ? worktreeDir(r.top, chosen()) : null;
  };

  /** Start: in a new worktree first when one is asked for; the folder as it is otherwise. */
  const go = () => {
    const r = repo();
    if (busy() || (launchers() === null && !failed())) return;
    if (r.s !== "repo" || (!worktree() && chosen() === r.current)) return m.start();
    if (problem()) return failed.set(problem());
    if (choices()[pick()] === null && !other().trim()) return failed.set("Type the command to run, for example `claude` or `bash`.");
    const b = chosen();
    if (making() && branchProblem(b)) return failed.set(branchProblem(b));
    if (!b) return failed.set("Pick a branch, or type a new one.");
    if (!worktree())
      return failed.set(`${r.top} has ${r.current} checked out: turn New worktree on to work on ${b} beside it, or switch the folder to ${b} first.`);
    const dir = worktreeDir(r.top, b);
    busy.set(true);
    failed.set(null);
    git(on(), r.top, worktreeArgs(dir, b, !making())).then(
      (x) => {
        busy.set(false);
        if (x.code !== 0) return failed.set(worktreeRefusal(x.err || x.out, dir, b));
        worktree.set(false);
        folder.set(dir);
        m.start();
      },
      (e) => {
        busy.set(false);
        failed.set(/handles no/.test(String(e?.message ?? e)) ? "This build cannot add a worktree yet: turn New worktree off to start in the folder as it is." : explain(e));
      },
    );
  };

  // Up, down, enter and esc work in the fields too, except in the first prompt (its lines and caret need them);
  // left/right and r only off the fields (they move the caret, type).
  const inPrompt = signal(false);
  effect(() => {
    if (inPrompt()) return;
    cleanup(
      keymap.bind({
        up: () => pick.update((i) => Math.max(0, i - 1)),
        down: () => pick.update((i) => Math.min(choices().length - 1, i + 1)),
        enter: go,
      }),
    );
  });
  cleanup(keymap.bind({ escape: close }));
  cleanup(keymap.bind({ left: () => m.step(-1), right: () => m.step(1), r: () => m.look() }, { when: "notEditing" }));
  const glyph = (l: Launcher) => l.glyph ?? l.title.slice(0, 1).toUpperCase();
  const dest = () => {
    const f = wtDir() ?? folder().trim();
    return f ? `→ ${f}${wtDir() ? " (new worktree)" : ""}${remote() ? ` on ${on()}` : ""}` : "";
  };
  const project = () => projects().find((x) => sameFolder(x.path, folder()))?.path ?? "";
  // What will run (a saved agent's resume arguments come after, from the host).
  const line = () => {
    const l = choices()[pick()];
    return l ? commandLine([l.command, ...l.args, ...picked()]) : other().trim();
  };
  const knob = (title: string, s: typeof model, list: string[]) => (
    <View style={{ gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
      {label(title)}
      <Pick options={[{ value: "", label: "default" }, ...list]} value={s()} onChange={(v) => s.set(v)} />
    </View>
  );
  return (
    <Modal
      title={p.first ? "Start an agent" : "New agent"}
      width={640}
      onClose={p.first ? undefined : close}
      footer={
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, height: 16, overflow: "hidden", fontFamily: ds.mono, fontSize: 12, color: palette.dd }}>{[line(), dest()].filter(Boolean).join("  ")}</Text>
          <Button text="Look again" kind="ghost" size="sm" onPress={m.look} />
          {p.first ? null : <Button text="Cancel" size="sm" onPress={close} />}
          <Button text={busy() ? "Adding the worktree…" : "Start"} kind="primary" size="sm" disabled={busy() || (launchers() === null && !failed())} onPress={go} />
        </View>
      }
    >
      {p.first ? <Muted>Welcome to Orrery. Pick the agent to run and the folder it works in: it opens in a tab here.</Muted> : null}
      {saved ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          {label("Saved agent")}
          <Text style={{ fontWeight: "600" }}>{saved.name}</Text>
          <Muted style={{ numberOfLines: 1 }}>{[saved.project, saved.branch].filter(Boolean).join("  ·  ")}</Muted>
        </View>
      ) : null}
      <View style={{ gap: 6 }}>
        {label("Agent")}
        {launchers() === null ? <Muted>Looking for agent CLIs…</Muted> : null}
        {launchers() !== null && choices().length === 1 ? <Notice kind="at" panel text="No agent CLI found on this computer" /> : null}
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8 }}>
          <Each of={choices().slice(0, -1)}>
            {(l: () => Launcher | null, i: () => number) => <Tile on={pick() === i()} glyph={glyph(l()!)} color={l()!.color} title={l()!.title} onPress={() => pick.set(i())} />}
          </Each>
          <Tile on={pick() === choices().length - 1} glyph="❯" title="Other…" onPress={() => pick.set(choices().length - 1)} />
        </View>
        {remote() && choices().length > 1 ? <Muted style={{ fontSize: 12 }}>{`Each is offered as is on ${on()}: Orrery cannot see what is installed there.`}</Muted> : null}
        <Each of={missing()}>
          {(l: () => Launcher) => (
            <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>
              <Text style={{ color: palette.d2 }}>{l().title}</Text>
              {`  not installed${l().install ? ` · ${l().install}` : ""}`}
            </Text>
          )}
        </Each>
        {launchers() !== null && choices().length === 1 && !missing().length ? <Muted style={{ fontSize: 12 }}>Install one of claude, codex or pi, then Look again.</Muted> : null}
        {launchers() !== null && choices()[pick()] === null ? (
          <Field label="Command" value={other()} onChange={({ value }: any) => other.set(value)} placeholder="the command to run, e.g. bash" autoFocus />
        ) : null}
      </View>
      {models().length || efforts().length ? (
        <View style={{ flexDirection: "row", gap: 14 }}>
          {models().length ? knob("Model", model, models()) : null}
          {efforts().length ? knob("Effort", effort, efforts()) : null}
        </View>
      ) : null}
      {!p.first || machines().length > 1 ? (
        <View style={{ gap: 6 }}>
          {label("Where")}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
            {/* Not an SSH entry the relay shadows: that machine is listed once. */}
            <Each of={machines().filter((x) => !x.unused)}>
              {(x: () => any) => {
                const here = () => on() === x().name;
                const b = () => (x().local ? null : badge(x(), true));
                return (
                  <View
                    onPress={() => (m.ready(x()) ? m.goTo(x().name) : undefined)}
                    hoverStyle={{ borderColor: here() ? ds.onRing : ds.hair2 }}
                    style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 4, paddingHorizontal: 8, borderRadius: 11, borderWidth: 1, borderColor: here() ? ds.onRing : ds.hair, backgroundColor: here() ? palette.bgAc : palette.bar, opacity: m.ready(x()) ? 1 : 0.55, cursor: m.ready(x()) ? "pointer" : "default" }}
                  >
                    <Text style={{ fontSize: 12, color: here() ? palette.ink : palette.d2 }}>{x().local ? LOCAL : x().name}</Text>
                    {x().local ? null : <Text style={{ fontSize: 11, color: palette.d }}>{x().how ?? "ssh"}</Text>}
                    {b() ? <Badge text={b()!.text} fg={b()!.fg} bg={b()!.bg} /> : null}
                  </View>
                );
              }}
            </Each>
            <Button text="+ Add a machine…" kind="ghost" size="sm" onPress={() => screen.set("machine-add")} />
          </View>
        </View>
      ) : null}
      {!saved && !remote() && projects().length ? (
        <View style={{ gap: 6 }}>
          {label("Project")}
          <Pick
            options={[...projects().map((x) => ({ value: x.path, label: x.name })), { value: "", label: "Other folder" }]}
            value={project()}
            onChange={(v) => (v ? folder.set(v) : undefined)}
          />
        </View>
      ) : null}
      <Field label="Folder" value={folder()} onChange={({ value }: any) => folder.set(value)} placeholder={remote() ? `the folder on ${on()}, e.g. /home/me/project` : params.cwd} />
      {repo().s === "asking" ? <Muted style={{ fontSize: 12 }}>Reading the folder's branches…</Muted> : null}
      {repo().s === "nohost" ? (
        <Muted style={{ fontSize: 12 }}>Branch and New worktree need a newer Orrery: this one cannot run git here. The agent starts in the folder as it is.</Muted>
      ) : null}
      {repo().s === "failed" ? <Notice kind="at" panel text={`The branches could not be read: ${(repo() as { why: string }).why}`} /> : null}
      {repo().s === "repo" ? (
        <View style={{ gap: 6 }}>
          {label("Branch")}
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
            <Pick
              width={40}
              options={[...(repo() as { branches: string[] }).branches, { value: NEW, label: "+ New branch…" }]}
              value={branch()}
              onChange={(v) => branch.set(v)}
            />
            <Muted style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 11.5 }}>{`checked out: ${(repo() as { current: string }).current}`}</Muted>
          </View>
          {making() ? (
            <Field value={typed()} onChange={({ value }: any) => typed.set(value)} placeholder="the new branch, e.g. fix/login" autoFocus />
          ) : null}
          {making() && typed().trim() && branchProblem(typed()) ? <Muted style={{ fontSize: 12, color: palette.er }}>{branchProblem(typed())!}</Muted> : null}
          <OnOff on={worktree()} label="In a new worktree" onChange={(v) => worktree.set(v)} />
          {wtDir() ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.dd }}>{`→ ${wtDir()}`}</Text> : null}
        </View>
      ) : null}
      <Field
        label="First prompt"
        multiline
        value={prompt()}
        onChange={({ value }: any) => prompt.set(value)}
        onFocus={() => inPrompt.set(true)}
        onBlur={() => inPrompt.set(false)}
        placeholder="optional: what the agent should do first; you are asked before it is sent"
        style={{ height: 72, paddingVertical: 8 }}
      />
      {saved && launchers() !== null ? (
        problem() ? (
          <Notice kind="er" panel text={problem()!} />
        ) : own() ? (
          <Text style={{ fontSize: 12, color: resumes() ? palette.ok : palette.d }}>
            {resumes() ? "↻ Resumes its session" : own()!.resume?.length ? "↻ Opens fresh: it has no saved session" : `↻ Opens fresh: ${own()!.title} cannot resume`}
          </Text>
        ) : null
      ) : null}
      {failed() && failed() !== problem() ? <Notice kind="er" panel text={failed()!} /> : null}
      {p.first ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 4, borderTopWidth: 1, borderColor: ds.hair }}>
          <Muted style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>Want changes, files or a diff beside your agent?</Muted>
          <Button text="Browse extensions" onPress={() => screen.set("extensions")} />
        </View>
      ) : null}
    </Modal>
  );
}
