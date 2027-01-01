// New session and Edit session (board: desktop.dc.html `new-session`, `new-session-repo`, `edit-session`), and the
// rail's hooks (`act`: open, delete, "Shell in ~"). Starting a terminal is `lifecycle.ts`'s. The screen keeps the name
// `new-agent`. A session and its terminal are matched by name. The launchers, model and effort are `startModel`'s.
import * as nsh from "nsh";
import { cleanup, computed, effect, signal, Text, untracked, View } from "nsh";
import { AgentIcon, Button, Field, Icon, Modal, Muted, Notice, OnOff, Pick, Toggle, cutMiddle, ds, keymap, palette, tip, radius } from "@getorrery/app/ui";
import { nameProblem, renameAgent, sendText, startModel, type Launcher } from "app/panels.js";
import { call, explain } from "app/orrery.js";
import { LOCAL, active, machineLabel, machines, newFolder, say, screen, tabs } from "app/state.js";
import { newPrompt } from "app/wiring.js";
import { act, defaultShell, defaults, draft, home, load, loaded, saveFolder, saveSession, sessionFolders, sessions, shells, type Session } from "../sessions.js";
import { inOrder } from "../pins.js";
import { closeForGood, refusal, start, startSession } from "../lifecycle.js";
import { saveRefusal } from "../trouble.js";
import { FieldButton, PathField } from "../path-field.js";
import { openSession, sessionFront, splitPane, swapPane } from "../tabs.js";
import { landIn } from "../switcher.js";
import {
  BRANCHES,
  HEAD,
  branchFor,
  branchProblem,
  defaultName,
  needsRestart,
  parseBranches,
  parseOrigin,
  REMOTES,
  parseHead,
  runFor,
  uniqueName,
  worktreeDir,
} from "../spawn.js";
import { addWorktree, git, startSaved, type Ran } from "../create.js";
import { AccountField, AddAccount, accountModel } from "./add-account.js";

// ── What the rail asks of the part that starts terminals ──────────────────────────────────────────────────────────

/** Shows `i`'s tab (the screen over it closes). */
const show = (i: number) => {
  active.set(i);
  screen.set(null);
};

/** The caret's "Shell in ~": a shell session in the home folder, no folder, named after the shell, started at once. */
function quick() {
  const s: Session = { name: uniqueName(defaultShell() ?? "shell", sessions().map((x) => x.name)) };
  saveSession(s)
    .then(() => startSession(s))
    .then(show, (e) => say(`✗ ${s.name}: ${explain(e)}`));
}

act.open = openSession;
act.quick = quick;

/** A `[new-session]` value that does not hold here is said once while the app runs, not at each New session. */
const said = new Set<string>();
const sayOnce = (text: string) => void (said.has(text) || (said.add(text), say(`✗ ${text}`)));

// ── The dialog ──────────────────────────────────────────────────────────────────────────────────────────────────

type Repo =
  | { s: "asking" | "none" | "nohost" }
  | { s: "failed"; why: string }
  | { s: "repo"; top: string; current: string; branches: string[]; origin: string[] };
const NEW = "\u0000new";
const NEW_FOLDER = "\u0000folder";

/** `.o-label`: uppercase, spaced; `optional` after it lighter. */
const label = (t: string, optional?: boolean) => (
  <View style={{ flexDirection: "row", gap: 4 }}>
    <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{t.toUpperCase()}</Text>
    {optional ? <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>OPTIONAL</Text> : null}
  </View>
);
const half = { gap: 4, flexGrow: 1, flexBasis: 0, minWidth: 0 };

/** A Run card (`.ss-tile`): 32 high, its launcher's mark (`AgentIcon`; a shell's prompt sign), its title. One that is
 *  not installed is drawn too, dashed and dimmed, "not installed" at its right, and cannot be picked: its tip says how
 *  to install it. */
/** `checking`: whether its CLI is here is not known yet: dimmed, a turning ring at its end, no press. */
function Tile(p: { on: boolean; brand?: string; glyph?: string; color?: string | null; title: string; missing?: string; checking?: () => number; onPress?: () => void }) {
  const off = p.missing !== undefined || !!p.checking;
  return (
    <View
      focusable={false}
      onPress={off ? undefined : p.onPress}
      tooltip={tip(p.checking ? "Checking whether it is installed" : off ? (p.missing ? `Not installed · ${p.missing}` : "Not installed") : undefined)}
      accessibilityLabel={p.checking ? `${p.title}, checking` : off ? `${p.title}, not installed` : p.title}
      hoverStyle={off ? undefined : { borderColor: p.on ? ds.onRing : ds.hair2 }}
      style={{ height: 32, flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderStyle: off ? "dashed" : "solid", borderColor: p.on ? ds.onRing : ds.hair, backgroundColor: off ? "transparent" : palette.bar, cursor: off ? "default" : "pointer" }}
    >
      {p.glyph ? (
        <View style={{ flexShrink: 0, opacity: off ? 0.5 : 1 }}>
          <AgentIcon brand={p.brand} label={p.title} dim={off} glyph={p.glyph} color={p.color ?? undefined} size={16} />
        </View>
      ) : (
        <View style={{ width: 16, height: 16, borderRadius: 4, alignItems: "center", justifyContent: "center", backgroundColor: palette.chip, flexShrink: 0 }}>
          <Icon name="terminal" size={11} color={palette.d2} />
        </View>
      )}
      {/* The name gives way first: "not installed" stays whole at the right. */}
      <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: off ? palette.d : palette.ink }}>{p.title}</Text>
      {p.checking ? (
        <View style={{ width: 10, height: 10, borderRadius: 5, borderWidth: 1.5, borderColor: palette.d, borderRightColor: "transparent", flexShrink: 0, transform: [{ rotate: `${p.checking()}deg` }] }} />
      ) : off ? (
        <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 11, color: palette.d }}>not installed</Text>
      ) : null}
    </View>
  );
}
/** The Run cards per row: three fill the dialog's width, as the old ADE's grid. */
const PER_ROW = 3;

export function NewAgent(p: { first: boolean; size: () => { cols: number; rows: number }; opened: (i: number) => void }) {
  const wanted = draft();
  const editing = wanted.edit ? sessions().find((s) => s.name === wanted.edit) : undefined;
  // A view's `agent.new <folder>` presets the directory (`startModel` clears it).
  const preset = newFolder();
  // `agent.new <folder> <prompt>` (Backlog's Start in a new session) seeds the first prompt: read once, then cleared.
  const seeded = newPrompt();
  newPrompt.set(null);
  // Machines › Open presets the machine through `where`, which `startModel` reads into `on` (and clears).
  const m = startModel({ size: p.size, opened: () => {} });
  const { launchers, failed, pick, choices, missing, model, effort, models, efforts, on, goTo } = m;
  if (!loaded()) load().catch((e) => failed.set(explain(e)));

  const name = signal(editing?.name ?? "");
  // Every session is in a folder (decision 0179): the one asked for, else the one in front now (a key, Commands), not
  // the one in front at the last save.
  const folder = signal(editing ? (editing.folder ?? "") : (wanted.folder ?? untracked(sessionFront) ?? ""));
  const newFolderName = signal("");
  const dir = signal(editing?.dir ?? preset ?? "");
  // Run: an agent's launcher id, else a shell (`undefined`: the default shell; null: the system's).
  const agent = signal<string | null>(editing?.run ?? null);
  const shell = signal<string | null | undefined>(editing ? (editing.shell ?? undefined) : undefined);
  const shellNow = () => (shell() === undefined ? (defaultShell() ?? null) : shell()!);
  const prompt = signal(seeded ?? "");
  const restart = signal(true);
  const busy = signal(false);
  const done = () => {
    draft.set({});
    screen.set(null);
  };

  // The launcher picked drives the terminal's model and effort.
  effect(() => {
    const id = agent();
    const i = choices().findIndex((c) => c?.id === id);
    if (i >= 0) pick.set(i);
  });
  const launcher = () => (agent() ? (choices().find((c) => c?.id === agent()) ?? null) : null);

  // The directory's repository: asked a moment after it stops changing, the home folder when none is typed.
  const repo = signal<Repo>({ s: "none" });
  const branch = signal("");
  const typed = signal("");
  // `[new-session] branch` is proposed until the person types (Edit session ignores the defaults).
  const touched = signal(!!editing);
  const proposal = () => (editing ? "" : branchFor(defaults().branch, name()));
  const typedNow = () => (touched() ? typed() : proposal());
  const making = () => branch() === NEW;
  // An origin branch not here yet is `origin:<name>` in the list (`:` is in no branch name): git makes it, tracking origin's, when its worktree is added.
  const chosen = () => (making() ? typedNow().trim() : branch().replace(/^origin:/, ""));
  const where = () => (editing ? undefined : defaults().worktrees);
  const worktree = signal(false);
  // Another branch than the one checked out always goes in a new worktree (the app never switches a directory's
  // branch): the switch is then on and locked. It was a refusal at Create before, and a Return after a click on the
  // switch (nsh presses the focused control) turned it off unseen, so Create refused a choice the person had made.
  const other = () => {
    const r = repo();
    return r.s === "repo" && !!chosen() && chosen() !== r.current;
  };
  const inWorktree = () => worktree() || other();
  // An edited session keeps its machine; a new one runs where Machine says (this computer unless Machines › Open set it).
  const machine = () => editing?.machine ?? on();
  const places = () => machines().filter((x) => x.local || x.state === "connected").map((x) => x.name);
  let asked = 0;
  effect(() => {
    const mc = machine();
    // Another machine's home is not this one's: with no directory typed there, no branch is read.
    const f = dir().trim() || (mc === LOCAL ? home() : "");
    const n = ++asked;
    repo.set({ s: f ? "asking" : "none" });
    if (!f) return;
    const late = (fn: (v: any) => void) => (v: any) => (n === asked ? fn(v) : undefined);
    const lost = late((e: any) => repo.set(/handles no/.test(String(e?.message ?? e)) ? { s: "nohost" } : { s: "failed", why: explain(e) }));
    const t = setTimeout(() => {
      git(mc, f, HEAD).then(
        late((h: Ran) => {
          const head = h.code === 0 ? parseHead(h.out) : null;
          if (!head) return repo.set({ s: "none" });
          git(mc, head.top, BRANCHES).then(
            late((b: Ran) => {
              const branches = b.code === 0 ? parseBranches(b.out) : [head.branch];
              repo.set({ s: "repo", top: head.top, current: head.branch, branches, origin: [] });
              branch.set(editing?.branch && branches.includes(editing.branch) ? editing.branch : head.branch);
              // Origin's branches arrive after: what git already knows of them, nothing is fetched. A refusal (an older host, no remote) leaves the list local.
              git(mc, head.top, REMOTES).then(
                late((o: Ran) => {
                  const r = repo();
                  if (o.code === 0 && r.s === "repo") repo.set({ ...r, origin: parseOrigin(o.out, branches) });
                }),
                () => undefined,
              );
            }),
            lost,
          );
        }),
        lost,
      );
    }, 300);
    cleanup(() => clearTimeout(t));
  });
  const isRepo = () => repo().s === "repo";
  const wtDir = () => {
    const r = repo();
    return r.s === "repo" && inWorktree() && chosen() ? worktreeDir(r.top, chosen(), where(), home()) : null;
  };

  const account = accountModel({ launcher, agent, local: () => machine() === LOCAL, folder: () => (folder() === NEW_FOLDER ? "" : folder()), editing, locked: () => busy() && !checking() });
  /** Why the first prompt cannot go yet, beside it, and that this is being asked. */
  const promptWaits = signal<string | null>(null);
  const checking = signal(false);

  const taken = computed(() => sessions().map((s) => s.name).filter((n) => n !== editing?.name));
  const namePh = () => editing?.name ?? defaultName(dir(), home(), agent() ?? shellNow() ?? "shell", taken());
  /** The session as the dialog would save it (the worktree's directory once it is added). */
  const result = (wt: string | null): Session => {
    const s: Session = { name: name().trim() || namePh() };
    const f = folder() === NEW_FOLDER ? newFolderName().trim() : folder();
    if (f) s.folder = f;
    const d = wt ?? dir().trim();
    if (d) s.dir = d;
    // While the branches are read, an edited session keeps its own.
    const b = isRepo() ? chosen() : repo().s === "none" ? undefined : editing?.branch;
    if (b) s.branch = b;
    if (agent()) s.run = agent()!;
    else if (shellNow() && shellNow() !== defaultShell()) s.shell = shellNow()!;
    if (account.saved()) s.account = account.saved();
    // The CLI's own session goes on while the same agent runs in the same place, on the same account.
    if (editing?.session && editing.run === s.run && !needsRestart(editing, { ...s, shell: editing.shell })) s.session = editing.session;
    if (machine() !== LOCAL) s.machine = machine();
    // Only when made now; an edited one's mark is kept by the host while its folder and branch stay (audit A18).
    if (wt) s.worktree = true;
    return s;
  };
  const changed = () => !!editing && (inWorktree() || needsRestart(editing, result(null)));

  const create = async () => {
    if (busy() || account.adding()) return;
    failed.set(null);
    promptWaits.set(null);
    // Before a worktree is made: the session could not be saved after.
    const held = saveRefusal();
    if (held) return failed.set(held);
    const typedName = name().trim();
    const why = typedName ? nameProblem(typedName) : null;
    if (why) return failed.set(why);
    if (folder() === NEW_FOLDER && !newFolderName().trim()) return failed.set("Type the new folder’s name, or pick another folder.");
    if (!editing && prompt().trim() && !agent()) return failed.set("A first prompt goes to an agent: pick one under Run, or clear the prompt.");
    if (!editing && machine() !== LOCAL && !dir().trim()) return failed.set(`Type the directory on ${machineLabel(machine())} the session starts in, like /home/me/project.`);
    const stops = account.stops();
    if (stops) return failed.set(stops);
    const r = repo();
    let wt: string | null = null;
    busy.set(true);
    try {
      // The agent's sign-in screen would take the prompt: asked first, and the words stay here.
      if (!editing && agent() && prompt().trim()) {
        const asked = agent();
        checking.set(true);
        const waits = await account.promptWaits();
        checking.set(false);
        // Another Run was picked meanwhile: all of it is checked again.
        if (agent() !== asked) return (busy.set(false), await create());
        if (waits) return (busy.set(false), promptWaits.set(waits));
      }
      if (r.s === "repo" && inWorktree()) wt = await addWorktree({ machine: machine(), top: r.top, branch: chosen(), making: making(), where: where() });
      const restarting = changed() && restart();
      const s = result(wt);
      if (folder() === NEW_FOLDER) await saveFolder(s.folder!);
      await saveSession(s, editing?.name);
      if (!editing) account.remember(s.folder);
      busy.set(false);
      done();
      if (editing) {
        if (restarting && tabs().some((t) => t.kind !== "view" && t.name === editing.name)) {
          const why = (await refusal(s)) ?? (await closeForGood(editing.name).then(() => null, explain));
          if (why === null) {
            const at = await start(s.name);
            if (at >= 0) show(at);
            return;
          }
          say(`✗ ${editing.name} did not stop, so it runs on as it was: ${why}`);
        }
        const t = tabs().find((x) => x.kind !== "view" && x.name === editing.name);
        if (t && s.name !== editing.name) void renameAgent(t, s.name);
        return;
      }
      const l = launcher();
      const i = await startSaved(s, l, { model: model(), effort: effort() });
      if (i < 0) return;
      // Asked from a pane's switcher (New session…): it lands in that pane, or beside it for a split.
      const at = landIn();
      landIn.set(null);
      if (at) at.dir ? splitPane(at.pane, at.dir, s.name) : swapPane(at.pane, s.name);
      show(i);
      // The first prompt types nothing by itself: the Send question asks first, as for any text sent to an agent.
      const text = prompt().trim();
      const t = tabs()[i];
      if (text && l && t?.kind === "agent")
        sendText("New session", t, text, (r) => {
          if (r.ok || r.declined) return;
          // The dialog that held it is gone: the person keeps their words.
          Promise.resolve((nsh as any).Clipboard?.writeText(text)).catch(() => {});
          say(`✗ The first prompt was not sent, it is on the clipboard: ${r.refused.why}. ${r.refused.fix}`);
        }, true);
    } catch (e) {
      busy.set(false);
      failed.set(explain(e));
    }
  };

  const inPrompt = signal(false);
  effect(() => {
    if (inPrompt() || account.adding()) return;
    cleanup(keymap.bind({ enter: () => void create() }));
  });
  const cancel = () => {
    landIn.set(null);
    draft.set({});
    screen.set(null);
  };

  const runs = computed(() => [
    ...(defaultShell() === null ? [{ shell: null as string | null, title: "System shell" }] : []),
    ...shells().map((x) => ({ shell: x.name as string | null, title: x.name })),
  ]);
  const agents = computed(() => choices().filter((c): c is Launcher => !!c));
  // `[new-session] run`, once the launchers are read, unless a card was picked first; one not here: the default shell.
  let ranDefault = !!editing;
  effect(() => {
    if (ranDefault || !loaded() || launchers() === null) return;
    ranDefault = true;
    untracked(() => {
      if (agent() !== null || shell() !== undefined) return;
      const run = defaults().run;
      const r = runFor(run, agents().map((l) => l.id), shells().map((x) => x.name));
      if (r && "agent" in r) agent.set(r.agent);
      else if (r) shell.set(r.shell);
      else if (run) sayOnce(`[new-session] run = "${run}" is not an agent installed here or a shell in Settings: New session starts on the default shell. Install it, or pick another Run in Settings › New session.`);
    });
  });
  // `[new-session] model` and `effort`, once Run's default launcher is the one picked; a value it does not list is
  // said once and left at the CLI's default. After a tick: picking a launcher clears both (`startModel`).
  let modelDefault = !!editing;
  effect(() => {
    const d = defaults();
    const id = agent();
    if (modelDefault || !ranDefault || choices()[pick()]?.id !== id) return;
    modelDefault = true;
    if (!id || id !== d.run || (!d.model && !d.effort)) return;
    // Not cleared on a re-run: this runs once, and a closed dialog's signals are only dropped.
    setTimeout(() =>
      untracked(() => {
        if (agent() !== id) return; // another card was picked meanwhile
        const title = launcher()?.title ?? id;
        const fix = "Pick another in Settings › New session, or remove the key.";
        if (d.model && models().includes(d.model)) model.set(d.model);
        else if (d.model) sayOnce(`[new-session] model = "${d.model}" is not one ${title} offers: New session starts on its default. ${fix}`);
        if (d.effort && efforts().includes(d.effort)) effort.set(d.effort);
        else if (d.effort) sayOnce(`[new-session] effort = "${d.effort}" is not one ${title} offers: New session adds none. ${fix}`);
      }),
    );
  });
  // Every choice as a card, in rows of three: the shells, the agents found, then the agents not installed (dimmed).
  // While the agents are checked: the same list with nothing run (`probe: false`), each card with a turning ring until
  // the checked list says installed or not. A host from before it answers the checked list here too, or nothing.
  const listed = signal<Launcher[]>([]);
  const turn = signal(0);
  call<Launcher[]>("launchers", { probe: false }).then((l) => launchers() === null && listed.set(l ?? []), () => undefined);
  let turning: any = null;
  const step = () => {
    turning = null;
    if (launchers() !== null || failed()) return;
    turn.update((d) => (d + 30) % 360);
    turning = setTimeout(step, 100);
  };
  turning = setTimeout(step, 100);
  cleanup(() => clearTimeout(turning));
  type Run = { title: string; shell?: string | null; l?: Launcher; off?: boolean; checking?: boolean };
  const runRows = computed(() => {
    const all: Run[] = [...runs().map((r) => ({ title: r.title, shell: r.shell })), ...agents().map((l) => ({ title: l.title, l })), ...missing().map((l) => ({ title: l.title, l, off: true })), ...(launchers() === null ? listed() : []).map((l) => ({ title: l.title, l, checking: true }))];
    const rows: Run[][] = [];
    for (let i = 0; i < all.length; i += PER_ROW) rows.push(all.slice(i, i + PER_ROW));
    return rows;
  });
  const shown = () => wtDir() ?? (dir().trim() || "~");
  const dest = () => {
    if (editing) return changed() ? `${restart() ? "Restarts in " : "On restart: "}${shown()}` : "";
    return agent() ? `Runs ${launcher()?.title ?? agent()} in ${shown()}` : `Opens your shell in ${shown()}`;
  };

  // Made once: a control beside the conditional parts below would be built again each time one of them changes.
  const nameField = <Field value={name()} onChange={({ value }: any) => name.set(value)} onSubmit={() => void create()} placeholder={namePh()} autoFocus />;
  const folderPick = (
    <Pick
      options={[...(sessionFolders().length ? [] : [{ value: "", label: "home" }]), ...inOrder(sessionFolders()).map((f) => ({ value: f.name, label: f.name })), { value: NEW_FOLDER, label: "New folder…" }]}
      value={folder()}
      onChange={(v) => folder.set(v)}
    />
  );
  const dirField = (
    <PathField
      kind="folder"
      label="Directory"
      value={dir()}
      onChange={({ value }: any) => dir.set(value)}
      onPick={(path) => dir.set(path)}
      onSubmit={() => void create()}
      placeholder="Your terminal’s default · ~"
      remote={machine() === LOCAL ? null : machine()}
    />
  );
  const promptField = (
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
  );
  // Machine: New session only, and only while another machine is connected or Machines › Open set one.
  const machinePick = <Pick options={places().map((x) => ({ value: x, label: machineLabel(x) }))} value={on()} onChange={(v) => goTo(v)} />;
  const accountField = <AccountField model={account} launcher={launcher} />;
  const hint = (t: string) => <Muted style={{ fontSize: 12 }}>{t}</Muted>;

  return (
    <>
    <Modal
      title={editing ? "Edit session" : "New session"}
      size="md"
      onClose={cancel}
      footer={
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, height: 16, overflow: "hidden", fontFamily: ds.mono, fontSize: 12, color: palette.d }} tooltip={tip(cutMiddle(dest(), 44) === dest() ? undefined : dest())}>{cutMiddle(dest(), 44)}</Text>
          <Button text="Cancel" onPress={cancel} />
          <Button text={checking() ? "Checking…" : busy() ? "Adding the worktree…" : editing ? "Save" : "Create"} kind="primary" disabled={busy()} onPress={() => void create()} />
        </View>
      }
    >
      <View style={{ flexDirection: "row", gap: 12 }}>
        <View style={half}>
          {label("Name", true)}
          {nameField}
        </View>
        <View style={half}>
          {label("Folder")}
          <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>{folderPick}</View>
            <FieldButton icon="plus" label="New folder" tip="New folder: type its name" onPress={() => folder.set(NEW_FOLDER)} />
          </View>
          {folder() === NEW_FOLDER ? <Field value={newFolderName()} onChange={({ value }: any) => newFolderName.set(value)} placeholder="New folder’s name" autoFocus /> : null}
        </View>
      </View>
      {!editing && (places().length > 1 || on() !== LOCAL) ? (
        <View style={{ gap: 4 }}>
          {label("Machine")}
          {machinePick}
        </View>
      ) : null}
      <View style={{ gap: 4 }}>
        {dirField}
        {repo().s === "asking" ? hint("Reading the directory’s branches…") : null}
        {repo().s === "nohost" ? hint("Branch and a new worktree need a newer Orrery: this one cannot run git here.") : null}
        {repo().s === "failed" ? <Notice kind="at" panel text={`The branches could not be read: ${(repo() as { why: string }).why}`} /> : null}
      </View>
      {repo().s === "repo" ? (
        <View style={{ gap: 4 }}>
          <View style={{ flexDirection: "row", gap: 12, alignItems: "flex-end" }}>
            <View style={half}>
              {label("Branch")}
              <Pick
                options={[
                  ...(repo() as { branches: string[] }).branches.map((b) => ({ value: b, group: "Local" })),
                  ...(repo() as { origin: string[] }).origin.map((b) => ({ value: `origin:${b}`, label: `origin/${b}`, group: "Origin" })),
                  { value: NEW, label: "+ New branch…" },
                ]}
                value={branch()}
                onChange={(v) => branch.set(v)}
              />
            </View>
            <View style={half}>
              {label("Worktree")}
              <OnOff on={inWorktree()} disabled={other()} label="In a new worktree" onChange={(v) => worktree.set(v)} />
            </View>
          </View>
          {making() ? (
            <Field
              value={typedNow()}
              onChange={({ value }: any) => {
                if (!touched() && value === proposal()) return;
                typed.set(value);
                touched.set(true);
              }}
              placeholder="the new branch, e.g. fix/login"
              autoFocus
            />
          ) : null}
          {making() && typedNow().trim() && branchProblem(typedNow()) ? <Muted style={{ fontSize: 12, color: palette.er }}>{branchProblem(typedNow())!}</Muted> : null}
          <Text tooltip={tip(wtDir() && cutMiddle(wtDir()!, 68) !== wtDir() ? wtDir() : undefined)} style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{wtDir() ? `→ ${cutMiddle(wtDir()!, 68)}` : `checked out: ${(repo() as { current: string }).current}`}</Text>
        </View>
      ) : null}
      <View style={{ gap: 4 }}>
        {label("Run")}
        <View style={{ gap: 6 }}>
        <Each of={runRows()}>
          {(row: () => Run[]) => (
            <View style={{ flexDirection: "row", gap: 6 }}>
              {[0, 1, 2].map((i) => {
                const r = row()[i];
                if (!r) return <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, paddingHorizontal: 8, borderWidth: 1, borderColor: "transparent" }} />;
                if (r.l && r.checking) return <Tile on={false} brand={r.l.id} glyph={r.l.glyph ?? r.l.title.slice(0, 1).toUpperCase()} color={r.l.color} title={r.l.title} checking={turn} />;
                if (r.l && r.off) return <Tile on={false} brand={r.l.id} glyph={r.l.glyph ?? r.l.title.slice(0, 1).toUpperCase()} color={r.l.color} title={r.l.title} missing={r.l.install ?? ""} />;
                if (r.l) return <Tile on={agent() === r.l.id} brand={r.l.id} glyph={r.l.glyph ?? r.l.title.slice(0, 1).toUpperCase()} color={r.l.color} title={r.l.title} onPress={() => agent.set(r.l!.id)} />;
                return (
                  <Tile
                    on={!agent() && shellNow() === r.shell}
                    title={r.title}
                    onPress={() => {
                      agent.set(null);
                      shell.set(r.shell ?? null);
                    }}
                  />
                );
              })}
            </View>
          )}
        </Each>
        </View>
        {launchers() === null && !failed() ? hint("Checking which agent CLIs are installed…") : null}
      </View>
      {account.shown() ? (
        <View style={{ gap: 4 }}>
          {label("Account")}
          {accountField}
        </View>
      ) : null}
      {account.drops() ? hint(`Accounts are for this computer: saved, this session is on none, no longer on ${account.drops()}.`) : null}
      {agent() && (models().length || efforts().length) ? (
        <View style={{ flexDirection: "row", gap: 12 }}>
          {models().length ? (
            <View style={half}>
              {label("Model")}
              <Pick options={[{ value: "", label: "default" }, ...models()]} value={model()} onChange={(v) => model.set(v)} />
            </View>
          ) : null}
          {efforts().length ? (
            <View style={half}>
              {label("Effort")}
              <View style={{ flexDirection: "row" }}>
                <Toggle options={efforts()} value={effort()} onChange={(v) => effort.set(v === effort() ? "" : v)} />
              </View>
            </View>
          ) : null}
        </View>
      ) : null}
      {(agent() || seeded) && !editing ? promptField : null}
      {promptWaits() ? <Notice kind="er" panel text={promptWaits()!} /> : null}
      {changed() ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 10, paddingVertical: 6, borderRadius: 8, borderWidth: 1, borderColor: `${palette.at}66`, backgroundColor: `${palette.at}1a` }}>
          <Icon name="refresh" size={14} color={palette.at} />
          <Text style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: palette.ink }}>Applies when the session restarts</Text>
          <OnOff on={restart()} label="Restart now" onChange={(v) => restart.set(v)} />
        </View>
      ) : null}
      {failed() ? <Notice kind="er" panel text={failed()!} /> : null}
    </Modal>
    {account.adding() && launcher()?.account ? <AddAccount launcher={launcher()!} onClose={account.close} onAdded={account.took} /> : null}
    </>
  );
}
