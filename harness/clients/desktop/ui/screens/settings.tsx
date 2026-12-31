// Settings: the keys of config-ade.toml, each row naming its key, so writing the key by hand does the same.
// Only what the host can write is editable (layout sizes, hidden views); the rest is shown with where to set it.
import * as nsh from "nsh";
import { cleanup, computed, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Field, Icon, IconButton, Kbd, Muted, Notice, OnOff, Pick, Ring, Scroll, Seg, ds, keyText, palette, setLook, tip, fs, radius } from "@getorrery/app/ui";
import { call, explain, on, params } from "app/orrery.js";
import { hideView, region, save as saveLayout, showView } from "app/layout.js";
import { hiddenViews, machines, say, screen, sizes, views } from "app/state.js";
import { copyOnSelect } from "app/terminal.js";
import { chordFromEvent, COMMANDS, PRESET_LABEL, type Preset } from "../keys.js";
import { chords, keyConfig, loadKeys } from "../keybind.js";
import { launchers, loadLaunchers } from "../bits.js";
import { confirm } from "../lifecycle.js";
import { H, motionSetting } from "../shell.js";
import { CUES, playCue } from "app/cue.js";
import { TIERS, WHEN, askable, cannot, choices, linesWhen, now as askNow, problemOf, tierAgent, tierValue, turnOff, type Now, type Status, type TierId, type Write } from "../agent-ask.js";
import { lastOnly } from "../cost.js";
import { openFeedback } from "../feedback-dialog.js";
import { troubleLine } from "../notices.js";
import { PathField } from "../path-field.js";
import { trouble } from "../trouble.js";
import { checkNow, installLabel, installUpdate, updateState } from "../update.js";
import { AgentAskFirst, writeAll } from "./agent-ask-first.js";
import { openChangelog } from "./changelog.js";
import { Cost, bodyWidth, narrow } from "./cost.js";
import { openMigration } from "./migrate.js";
import { SkillStatus, skillHint, skills, skillsOp } from "../skills.js";
import { defaultShell, defaults, foundShells, home, load as loadSessions, migrationSources, removeShell, saveDefaults, saveShell, sessions, setDefaultShell, shells, type Defaults, type MigrationSource, type Shell } from "../sessions.js";

/** What `orrery.about` replies: where this Orrery's setup is, and what the file says now. */
interface AboutInfo {
  version: string;
  home?: string;
  userFile?: string;
  workspaceFile: string;
  leader: string;
  keys?: { preset: Preset; bind: Record<string, string> };
  look?: { theme: string };
  updates: { mode: string; channel: string; service?: string; extensions?: boolean };
  notifications: { "needs-you": boolean; done: boolean; when: string; sound?: boolean; cue?: string; volume?: number };
  log?: { trace: boolean };
  feedback?: { errors: boolean; on: boolean };
  node: { running: boolean };
}
const about = signal<AboutInfo | null>(null);
export const loadAbout = () => call<AboutInfo>("about").then((a) => about.set(a ?? null), () => undefined);
/** Writes one key of your config-ade.toml (`orrery.setting`); the host refuses a key or a value that does not hold. */
function write(key: string[], value: string, failed: (why: string | null) => void) {
  call<{ file: string }>("setting", { key, value }).then(
    (r) => {
      failed(null);
      say(`✓ ${key.join(".")} = ${value} in ${r?.file ?? "config-ade.toml"}`);
      loadAbout();
    },
    (e) => failed(explain(e)),
  );
}
import { Frame, NavItem } from "./addons.js";

type Section = "keys" | "appearance" | "terminals" | "newsession" | "changes" | "layout" | "views" | "updates" | "notifications" | "agent" | "cost" | "machines" | "migrations" | "skill" | "about";
export const SECTIONS: { id: Section; label: string; icon: string; sub: string }[] = [
  { id: "keys", label: "Keys", icon: "terminal", sub: "The leader key, and the chords that run a command at once" },
  { id: "appearance", label: "Appearance", icon: "sun", sub: "Dark, light, or what the system uses" },
  { id: "terminals", label: "Terminals", icon: "terminal", sub: "The shells a session can run, and the default one" },
  { id: "newsession", label: "New session", icon: "plus", sub: "What New session starts on" },
  { id: "changes", label: "Changes", icon: "branch", sub: "How the Changes dialog lists the changed files" },
  { id: "layout", label: "Layout", icon: "columns", sub: "How wide the side panes are and how tall the bottom one" },
  { id: "views", label: "Views", icon: "panel-right", sub: "Views kept off screen until you show them" },
  { id: "updates", label: "Updates", icon: "refresh", sub: "When a new version of Orrery is installed" },
  { id: "notifications", label: "Notifications", icon: "bell", sub: "When Orrery tells you an agent needs you or is done" },
  { id: "agent", label: "Your agent", icon: "bot", sub: "The agent Orrery asks for a line of text" },
  { id: "cost", label: "Cost", icon: "timeline", sub: "What Orrery asked your agent" },
  { id: "machines", label: "Machines", icon: "server", sub: "Computers your agents run on" },
  { id: "migrations", label: "Migrations", icon: "download", sub: "Folders and sessions from another app" },
  { id: "skill", label: "Skill", icon: "terminal", sub: "Orrery's skill in your agents, so they can use its commands" },
  { id: "about", label: "About", icon: "info", sub: "This Orrery and where its setup lives" },
];

/**
 * One setting: label, its config key and a hint on the left; the controls on the right, at the label's line.
 * `.sg-body .o-set-row + .o-set-row`: the rule is above a row that follows another row; `first` (a page's first row,
 * or one after a heading or a note) has none. `stack`: on a narrow page the controls go under the words.
 */
function SetRow(p: { label: string; config?: string; hint?: string; first?: boolean; stack?: boolean; children?: any }) {
  const under = () => p.stack && narrow();
  return (
    // `.o-set-row`: 10 above and below, 16 between; `.o-set-row__ctl`: 8 between the controls, 1 lower.
    <View style={{ flexDirection: under() ? "column" : "row", alignItems: "flex-start", gap: under() ? 6 : 16, paddingVertical: 10, borderTopWidth: p.first ? 0 : 1, borderColor: ds.hair }}>
      {/* minWidth: a long value (a path) beside it must not squeeze the label into one letter a line. */}
      <View style={{ flexGrow: 1, flexBasis: under() ? undefined : 0, minWidth: 180, gap: 2 }}>
        <Text style={{ color: palette.ink, fontWeight: "500" }}>{p.label}</Text>
        {p.config ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{p.config}</Text> : null}
        {p.hint ? <Text style={{ fontSize: 13, lineHeight: 19, color: palette.d }}>{p.hint}</Text> : null}
      </View>
      {p.children ? <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 1, flexShrink: 1, minWidth: 0 }}>{p.children}</View> : null}
    </View>
  );
}

/** A two- or three-way choice (`.o-seg--xs`, words only): `[value, word]` pairs, the one now raised. */
const Choice = (p: { label: string; options: [string, string][]; value: string; onChange: (v: string) => void }) => (
  <Seg label={p.label} options={p.options.map(([value, label]) => ({ value, label }))} value={p.value} onChange={p.onChange} />
);

/** A heading inside a page (`.ad-sec.o-label`): small capitals, then a rule to the edge. */
const Group = (p: { text: string }) => (
  <View style={{ flexDirection: "row", alignItems: "center", gap: 8, marginTop: 10 }}>
    <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{p.text.toUpperCase()}</Text>
    <View style={{ flexGrow: 1, height: 1, backgroundColor: ds.hair }} />
  </View>
);

/** A value at the row's right: a long one (a path) is cut with an ellipsis, its whole text in the tooltip. */
const Value = (p: { text: string }) => (
  <View tooltip={tip(p.text)} style={{ flexShrink: 1, minWidth: 0 }}>
    <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{p.text}</Text>
  </View>
);

/** The page Settings opens on next (`openSettings`); Keys otherwise. */
let opening: Section = "keys";
export function openSettings(section: Section) {
  opening = section;
  screen.set("settings");
}

export function Settings() {
  const section = signal<Section>(opening);
  opening = "keys";
  loadAbout();
  const stop = keymap.bind({ escape: () => screen.set(null) }, { when: "always" });
  cleanup(stop);
  const cur = () => SECTIONS.find((s) => s.id === section())!;
  /** The first yes (Your agent), over the whole window. */
  const first = signal<{ status: () => Status; done: () => void } | null>(null);
  return (
    <>
    <Frame
      icon="settings"
      title="Settings"
      sub="config-ade.toml"
      navWidth={212}
      nav={
        // A low window shows fewer entries than there are: the list scrolls under the title (84 with its padding).
        <Scroll style={{ maxHeight: Math.min(640, H() - 32) - 84 }}>
          <View style={{ gap: 2 }}>
            {SECTIONS.map((s) => (
              <NavItem icon={s.icon} text={s.label} on={section() === s.id} onPress={() => section.set(s.id)} />
            ))}
          </View>
        </Scroll>
      }
      head={cur().label}
      headSub={cur().sub}
    >
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        {section() === "keys" ? <Keys /> : section() === "appearance" ? <Appearance /> : section() === "terminals" ? <Terminals /> : section() === "newsession" ? <NewSession /> : section() === "changes" ? <Changes /> : section() === "layout" ? <Layout /> : section() === "views" ? <Views /> : section() === "updates" ? <Updates /> : section() === "notifications" ? <Notifications /> : section() === "agent" ? <YourAgent onFirst={(status, done) => first.set({ status, done })} /> : section() === "cost" ? <Cost toAgent={() => section.set("agent")} /> : section() === "machines" ? <MachinesLink /> : section() === "migrations" ? <Migrations /> : section() === "skill" ? <Skill /> : <About />}
      </Scroll>
    </Frame>
    {first() ? <AgentAskFirst status={first()!.status} onClose={() => first.set(null)} onYes={() => (first()!.done(), first.set(null))} /> : null}
    </>
  );
}

function Keys() {
  const draft = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const now = () => about()?.leader || params.leader || "ctrl+space";
  return (
    <View>
      <SetRow first label="Leader" config="[keys] leader" hint="A key like ctrl+space or alt+a. It applies the next time Orrery starts.">
        <Kbd k={now()} />
        <Field value={draft() ?? now()} onChange={({ value }: any) => draft.set(value)} accessibilityLabel="Leader key" style={{ width: 140 }} />
        <Button text="Save" size="sm" onPress={() => write(["keys", "leader"], (draft() ?? now()).trim(), (w) => failed.set(w))} />
      </SetRow>
      <SetRow label="Preset" config="[keys] preset" hint="Chords from the editor you know, beside the leader. Orrery: the leader, and ctrl+b for the sidebar.">
        <Pick
          label="Keys preset"
          // Mac's ⌘ chords only on macOS (or while it is the one set, so the row still says it).
          options={(Object.keys(PRESET_LABEL) as Preset[]).filter((p) => p !== "mac" || os() === "macos" || keyConfig().preset === "mac").map((value) => ({ value, label: PRESET_LABEL[value] }))}
          value={keyConfig().preset}
          width={24}
          onChange={(v) => write(["keys", "preset"], v, (w) => (failed.set(w), w ? undefined : loadKeys()))}
        />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      {COMMANDS.map(([what, title]) => (
        <ChordRow what={what} title={title} failed={(w) => failed.set(w)} />
      ))}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>
        A chord needs ctrl, alt or meta, or is an F-key. It runs anywhere but in a screen like this one, an agent's terminal included: that agent never gets the chord, unless you turn its In a terminal off. Close's and the sidebar's are off until you change them, so a shell keeps ctrl+w and an agent CLI or tmux ctrl+b. A workspace's config-ade.toml wins over what is written here.
      </Muted>
    </View>
  );
}

/** One command's chord: Change listens for the next chord and writes `[keys.bind] <command>`; Reset takes it out. */
function ChordRow(p: { what: string; title: string; failed: (why: string | null) => void }) {
  const listening = signal(false);
  const mine = () => keyConfig().bind[p.what];
  const done = (w: string | null) => {
    p.failed(w);
    listening.set(false);
    if (!w) loadKeys();
  };
  return (
    <SetRow label={p.title} config={`[keys.bind] ${p.what}`} hint={mine() === "" ? "No chord: you took the preset's away." : mine() ? "Yours" : chords()[p.what] ? "From the preset" : undefined}>
      {listening() ? (
        <View
          focusable
          autoFocus
          captureKeys="all"
          ref={(r: any) => [0, 50].forEach((ms) => setTimeout(() => r?.focus?.(), ms))}
          onKeyDown={(e: any) => {
            const chord = chordFromEvent(e?.nativeEvent ?? e);
            if (chord) write(["keys", "bind", p.what], chord, done);
          }}
          onBlur={() => listening.set(false)}
          style={{ paddingHorizontal: 10, height: 26, justifyContent: "center", borderWidth: 1, borderRadius: radius.sm, borderColor: palette.pri }}
        >
          <Text style={{ fontSize: 12, color: palette.d2 }}>Press a chord…</Text>
        </View>
      ) : (
        // The board's chord: dim mono 11.5, "none" alike.
        <Text style={{ fontFamily: ds.mono, fontSize: fs.badge, color: palette.d }}>{keyText(chords()[p.what] ?? "") || "none"}</Text>
      )}
      {/* `find` has none: it already runs only in a terminal. Off = `[keys] terminal` lists it; unset reads as
          `TERMINAL_DEFAULT`, and a change writes the whole list (`terminal = []` when it is empty). */}
      {chords()[p.what] && p.what !== "find" ? (
        <View tooltip={tip("Off: while a terminal has the keys, this chord goes to the program in it. It still runs everywhere else.")}>
          <OnOff
            on={!keyConfig().terminal.includes(p.what)}
            label="In a terminal"
            onChange={(on) => {
              const rest = keyConfig().terminal.filter((c) => c !== p.what);
              write(["keys", "terminal"], (on ? rest : [...rest, p.what]).join(","), done);
            }}
          />
        </View>
      ) : null}
      <Button text="Change" kind="ghost" size="sm" onPress={() => listening.set(true)} />
      {mine() !== undefined ? <Button text="Reset" kind="ghost" size="sm" onPress={() => write(["keys", "bind", p.what], "", done)} /> : null}
    </SetRow>
  );
}

/** `[look] theme`: applied at once (the kit swaps its tokens and the views load again). */
function Appearance() {
  const failed = signal<string | null>(null);
  const now = () => about()?.look?.theme ?? (params as { theme?: string }).theme ?? "dark";
  return (
    <View>
      <SetRow first label="Theme" config="[look] theme" hint="Applies now. An agent's terminal keeps the colours its program draws.">
        <Choice label="Theme" options={[["dark", "Dark"], ["light", "Light"], ["system", "System"]]} value={now()} onChange={(v) => write(["look", "theme"], v, (w) => { failed.set(w); if (!w) setLook(v); })} />
      </SetRow>
      <SetRow label="Motion" config="[layout] motion" hint="The sidebar's slide, the working mark's turn, the logo's fade. System follows your computer's reduce-motion setting.">
        <Choice label="Motion" options={[["system", "System"], ["on", "On"], ["off", "Off"]]} value={motionSetting()} onChange={(v) => write(["layout", "motion"], v, (w) => { failed.set(w); if (!w) motionSetting.set(v as "system" | "on" | "off"); })} />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>System follows the light or dark setting of your computer while Orrery runs. A workspace's config-ade.toml wins over what is written here.</Muted>
    </View>
  );
}

/** Arguments typed as one line: split on spaces, a quoted part kept whole (`-Command "echo hi"`). */
export const splitArgs = (line: string) => [...line.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((m) => m[1] ?? m[2] ?? m[3]);
const joinArgs = (args: string[]) => args.map((a) => (a === "" || /\s/.test(a) ? `"${a}"` : a)).join(" ");
const commandLine = (s: Shell) => [s.command, joinArgs(s.args ?? [])].filter(Boolean).join(" ");
const toml = (s: string) => JSON.stringify(s);

/** `[[shells]]` and `[terminal] shell`: each call answers the whole list again, or a refusal with its fix. */
function Terminals() {
  const failed = signal<string | null>(null);
  /** The shell being edited; null: the form adds one. */
  const editing = signal<string | null>(null);
  const draft = signal({ name: "", command: "", args: "" });
  const run = (p: Promise<unknown>, done?: () => void) => p.then(() => (failed.set(null), done?.()), (e) => failed.set(explain(e)));
  run(loadSessions());
  const clear = () => (editing.set(null), draft.set({ name: "", command: "", args: "" }));
  const edit = (s: Shell) => (editing.set(s.name), draft.set({ name: s.name, command: s.command, args: joinArgs(s.args ?? []) }));
  const save = () => {
    const d = draft();
    run(saveShell({ name: d.name.trim(), command: d.command.trim(), args: splitArgs(d.args) }, editing() ?? undefined), clear);
  };
  // A session with no shell of its own runs the default one: removing the default changes those too.
  const users = (name: string) => sessions().filter((s) => s.shell === name || (!s.shell && defaultShell() === name)).length;
  const remove = (name: string) => {
    const n = users(name);
    if (!n) return run(removeShell(name));
    confirm({
      title: `Remove ${name}?`,
      text: n === 1 ? "A session uses it: started again, it runs the default shell." : `${n} sessions use it: started again, they run the default shell.`,
      yes: "Remove",
      act: () => run(removeShell(name)),
    });
  };
  const set = (k: "name" | "command" | "args") => ({ value }: any) => draft.update((d) => ({ ...d, [k]: value }));
  // Made once: beside the rows that come and go, a field placed inline would be built again and lose its focus.
  const fields = (
    <View style={{ gap: 8, paddingVertical: 8 }}>
      <View style={{ flexDirection: "row", gap: 10 }}>
        <View style={{ width: 140 }}>
          <Field label="Name" value={draft().name} onChange={set("name")} placeholder="pwsh" accessibilityLabel="Shell name" />
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <PathField kind="file" label="Command" value={draft().command} onChange={set("command")} onPick={(path) => draft.update((d) => ({ ...d, command: path }))} placeholder="A path, or a program on PATH" accessibilityLabel="Shell command" />
        </View>
      </View>
      <Field label="Arguments" value={draft().args} onChange={set("args")} placeholder={'-NoLogo -Command "…"'} accessibilityLabel="Shell arguments" />
    </View>
  );
  const configLines = () =>
    [
      "[terminal]",
      defaultShell() ? `shell = ${toml(defaultShell()!)}` : "# shell unset: the system shell",
      ...shells().flatMap((s) => ["", "[[shells]]", `name = ${toml(s.name)}`, `command = ${toml(s.command)}`, `args = [${(s.args ?? []).map(toml).join(", ")}]`]),
    ].join("\n");
  return (
    <View>
      <SetRow first label="Copy on select" config="[terminal] copy-on-select" hint="A selection is copied when you let go of it, and Copied is said. Off: Ctrl+C or a right click copies it.">
        <OnOff on={copyOnSelect()} label={copyOnSelect() ? "On" : "Off"} onChange={(on) => write(["terminal", "copy-on-select"], String(on), (w) => (failed.set(w), w || copyOnSelect.set(on)))} />
      </SetRow>
      <SetRow label="System shell" config="[terminal] shell" hint="What your computer opens. Sessions run it while no shell is the default.">
        {defaultShell() === null ? <Badge text="default" tint="ac" /> : <Button text="Make default" kind="ghost" size="sm" onPress={() => run(setDefaultShell(null))} />}
      </SetRow>
      {shells().length === 0 ? <Muted style={{ paddingVertical: 12 }}>No shell configured: sessions run the system shell</Muted> : null}
      {shells().map((s) => (
        <SetRow label={s.name} config={commandLine(s)}>
          {defaultShell() === s.name ? <Badge text="default" tint="ac" /> : <Button text="Make default" kind="ghost" size="sm" onPress={() => run(setDefaultShell(s.name))} />}
          <Button text="Edit" kind="ghost" size="sm" onPress={() => edit(s)} />
          <Button text="Remove" kind="ghost" size="sm" onPress={() => remove(s.name)} />
        </SetRow>
      ))}
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Group text={editing() ? `Edit ${editing()}` : "Add a shell"} />
      {fields}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 8 }}>
        {editing() ? <Button text="Cancel" kind="ghost" size="sm" onPress={clear} /> : null}
        <Button text={editing() ? "Save" : "Add"} kind="primary" size="sm" onPress={save} />
      </View>
      {foundShells().length ? <Group text="Found on this computer" /> : null}
      {foundShells().map((f, i) => (
        <SetRow first={i === 0} label={f.name} config={commandLine(f)}>
          <Button text="Add" size="sm" onPress={() => run(saveShell(f))} />
        </SetRow>
      ))}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>{`A session runs its own shell, else the default. It starts in its directory, else your home folder${home() ? ` (${home()})` : ""}. Written to your config-ade.toml:`}</Muted>
      <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{configLines()}</Text>
    </View>
  );
}

/** `[new-session]`: what New session starts on. Each row writes its key on change (a field on blur or Enter); a
 *  refusal is said under its row and nothing is written. */
function NewSession() {
  loadLaunchers();
  const failed = signal<Partial<Record<keyof Defaults, string>>>({});
  // Its own page now: the shells and the saved defaults are read here too (Terminals read them before).
  loadSessions().catch((e) => failed.update((f) => ({ ...f, run: explain(e) })));
  // `clear`: keys written empty with it (a new Run's launcher lists other models and efforts).
  const save = (k: keyof Defaults, v: string, clear: (keyof Defaults)[] = []) => {
    if (v.trim() === (defaults()[k] ?? "")) return failed.update((f) => ({ ...f, [k]: undefined }));
    saveDefaults({ ...Object.fromEntries(clear.filter((c) => defaults()[c]).map((c) => [c, null])), [k]: v.trim() || null }).then(
      () => (failed.update((f) => ({ ...f, [k]: undefined })), say(`✓ [new-session] ${k} ${v.trim() ? `= ${toml(v.trim())}` : "cleared"} in config-ade.toml`)),
      (e) => failed.update((f) => ({ ...f, [k]: explain(e) })),
    );
  };
  const runs = () => {
    const now = defaults().run;
    const opts = [
      { value: "", label: "Default shell" },
      ...shells().map((x) => ({ value: x.name, label: x.name })),
      ...launchers().filter((l) => l.found).map((l) => ({ value: l.id, label: l.title })),
    ];
    // Named but not here (not installed, a shell removed): kept visible; New session runs the default shell then.
    return now && !opts.some((o) => o.value === now) ? [...opts, { value: now, label: `${now} (not here)` }] : opts;
  };
  // Run's launcher, when it is installed here: its models and efforts are what Model and Effort offer.
  const runLauncher = () => launchers().find((l) => l.found && l.id === defaults().run);
  /** "default" (the key unset), the launcher's list, and a saved value it does not list, kept visible. */
  const listed = (k: "model" | "effort", list: string[]) => {
    const now = defaults()[k];
    const opts = [{ value: "", label: "default" }, ...list.map((v) => ({ value: v, label: v }))];
    return now && !list.includes(now) ? [...opts, { value: now, label: `${now} (not here)` }] : opts;
  };
  const draft = { branch: signal<string | null>(null), worktrees: signal<string | null>(null) };
  // Made once, as the shell form's fields: a field built again loses its focus.
  const field = (k: "branch" | "worktrees", label: string, ph: string) => (
    <Field
      value={draft[k]() ?? defaults()[k] ?? ""}
      onChange={({ value }: any) => draft[k].set(value)}
      onBlur={() => draft[k]() !== null && save(k, draft[k]()!)}
      onSubmit={() => draft[k]() !== null && save(k, draft[k]()!)}
      placeholder={ph}
      accessibilityLabel={label}
      style={{ width: 220 }}
    />
  );
  const branchField = field("branch", "Branch template", "none proposed");
  // A folder picked is saved at once: no blur follows a dialog.
  const worktreesField = (
    <View style={{ width: 248 }}>
      <PathField
        kind="folder"
        value={draft.worktrees() ?? defaults().worktrees ?? ""}
        onChange={({ value }: any) => draft.worktrees.set(value)}
        onPick={(path) => (draft.worktrees.set(path), save("worktrees", path))}
        onBlur={() => draft.worktrees() !== null && save("worktrees", draft.worktrees()!)}
        onSubmit={() => draft.worktrees() !== null && save("worktrees", draft.worktrees()!)}
        placeholder="{repo}-worktrees"
        accessibilityLabel="Worktrees folder"
      />
    </View>
  );
  const err = (k: keyof Defaults) => (failed()[k] ? <Notice kind="er" text={failed()[k]!} /> : null);
  return (
    <View>
      <SetRow first label="Run" config="[new-session] run" hint="What Run starts picked on. One not on this computer: the default shell.">
        <Pick label="Run" options={runs()} value={defaults().run ?? ""} width={24} onChange={(v) => save("run", v, ["model", "effort"])} />
      </SetRow>
      {err("run")}
      {runLauncher()?.models?.length ? (
        <SetRow label="Model" config="[new-session] model" hint={`${runLauncher()!.title}'s model New session starts on. Default: the CLI's own.`}>
          <Pick label="Model" options={listed("model", runLauncher()!.models!)} value={defaults().model ?? ""} width={24} onChange={(v) => save("model", v)} />
        </SetRow>
      ) : null}
      {err("model")}
      {runLauncher()?.efforts?.length ? (
        <SetRow label="Effort" config="[new-session] effort" hint={`${runLauncher()!.title}'s effort New session starts on. Default: none added.`}>
          <Pick label="Effort" options={listed("effort", runLauncher()!.efforts!)} value={defaults().effort ?? ""} width={24} onChange={(v) => save("effort", v)} />
        </SetRow>
      ) : null}
      {err("effort")}
      <SetRow label="Branch template" config="[new-session] branch" hint="Proposed for a new branch; {name} is the session's name, so the proposal waits for one.">
        {branchField}
      </SetRow>
      {err("branch")}
      <SetRow label="Worktrees folder" config="[new-session] worktrees" hint="In a new worktree goes in <this>/<branch>. {repo} is the repository's folder; ~ your home. A whole path.">
        {worktreesField}
      </SetRow>
      {err("worktrees")}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>Applies to sessions made after the change; Edit session keeps a session's own. Empty: the default. Model and Effort apply while New session runs Run's agent; changing Run clears them.</Muted>
    </View>
  );
}

/** "12 min ago" from an ISO time; "just now" under a minute. */
const ago = (iso: string) => {
  const min = Math.floor((Date.now() - Date.parse(iso)) / 60000);
  return !(min >= 1) ? "just now" : min < 60 ? `${min}m ago` : min < 1440 ? `${Math.floor(min / 60)}h ago` : `${Math.floor(min / 1440)}d ago`;
};

/** `[updates]`: read by the desktop app only. A build that was not installed never updates itself. */
function Updates() {
  const failed = signal<string | null>(null);
  const checking = signal(false);
  const pick = (key: "mode" | "channel" | "service", label: string, values: [string, string][]) => (
    <Choice label={label} options={values} value={about()?.updates?.[key] ?? ""} onChange={(v) => write(["updates", key], v, (w) => failed.set(w))} />
  );
  const u = () => updateState();
  const version = () => u().current || about()?.version || params.version || "";
  const channel = () => about()?.updates?.channel || "stable";
  // The old Updates section: "Orrery v… · stable channel · checked 5m ago", then the card when one is out.
  const hint = () => `Orrery ${version() ? `v${version().replace(/^v/, "")}` : "a dev build"} · ${channel()} channel${checking() ? " · checking now…" : u().checked ? ` · checked ${ago(u().checked!)}` : ""}`;
  // A check that failed by hand has no version to offer: its reason is said under the row, with no card.
  const offered = () => u().state !== "none" && !(u().state === "failed" && !u().version);
  const why = () => u().checkError ?? (u().state === "failed" && !u().version ? u().error : undefined);
  const busy = () => u().state === "downloading" || u().state === "ready";
  const check = () => {
    checking.set(true);
    // A failure is updateState's checkError, said under the row.
    const done = () => checking.set(false);
    checkNow().then(done, done);
  };
  return (
    <View>
      <SetRow first label="Version" hint={hint()}>
        <Value text={version() ? `v${version().replace(/^v/, "")} · ${channel() === "beta" ? "BETA" : "STABLE"}` : "a dev build"} />
        <Button text={checking() ? "Checking…" : "Check now"} icon="refresh" size="sm" disabled={checking()} onPress={check} />
        <Button text="See what changed" kind="ghost" size="sm" onPress={() => openChangelog("all")} />
      </SetRow>
      {why() ? <Notice kind="er" text={`The last check failed: ${why()}`} /> : null}
      {offered() ? (
        // The update card (`.o-banner--accent.set-upd`): 16 inside, 13 between; the icon plate, the version over its summary, the buttons.
        <View style={{ gap: 13, padding: 16, marginBottom: 10, borderRadius: 8, borderWidth: 1, borderColor: ds.onRing, backgroundColor: palette.sel }}>
          <View style={{ flexDirection: "row", alignItems: "center", gap: 11 }}>
            <View style={{ width: 32, height: 32, flexShrink: 0, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.selP }}>
              <Icon name="stage" size={16} color={palette.ac} />
            </View>
            <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0, gap: 2 }}>
              <Text style={{ color: palette.ink }}>{`Orrery ${u().version ?? "a new version"} is out`}</Text>
              {u().notes?.trim() ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{u().notes!.trim().split("\n")[0].replace(/^#+\s*/, "")}</Text> : null}
            </View>
          </View>
          {u().state === "failed" ? <Notice kind="er" text={u().error ?? "The update could not be installed. Try again."} /> : null}
          <View style={{ flexDirection: "row", gap: 8 }}>
            <Button text={installLabel()} icon="stage" kind="primary" size="sm" disabled={busy()} onPress={() => void installUpdate()} />
            <Button text="What's new" kind="ghost" size="sm" onPress={() => openChangelog("update")} />
          </View>
        </View>
      ) : u().checked && !why() ? (
        <Muted style={{ fontSize: 12, paddingBottom: 10 }}>{`You're up to date · checked ${ago(u().checked!)}`}</Muted>
      ) : null}
      <SetRow label="New versions" config="[updates] mode" hint="Tell me: Orrery says when one is out and installs it when you ask. Install: it installs it. Never: it does not look.">
        {pick("mode", "New versions", [["notify", "Tell me"], ["auto", "Install"], ["off", "Never"]])}
      </SetRow>
      <SetRow label="Service after an update" config="[updates] service" hint="Restart it: the node restarts once its agents are idle and each session continues. Ask me: nothing restarts by itself.">
        {pick("service", "Service after an update", [["restart", "Restart it"], ["ask", "Ask me"]])}
      </SetRow>
      <SetRow label="Extensions" config="[updates] extensions" hint="On: at a start Orrery updates the extensions you installed from the list. One that asks for a new permission waits for you in Extensions.">
        <OnOff on={about()?.updates?.extensions ?? true} label={about()?.updates?.extensions ?? true ? "Update them" : "Leave them"} onChange={(on) => write(["updates", "extensions"], String(on), (w) => failed.set(w))} />
      </SetRow>
      <SetRow label="Channel" config="[updates] channel" hint="Beta also gets the builds before a release.">
        {pick("channel", "Channel", [["stable", "Stable"], ["beta", "Beta"]])}
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>A workspace's config-ade.toml wins over what is written here. A build you made yourself never updates itself.</Muted>
    </View>
  );
}

/** `[notifications]`: a system notification when an agent needs you or is done; read when one fires, no restart. */
function Notifications() {
  const failed = signal<string | null>(null);
  const n = () => about()?.notifications;
  const toggle = (key: "needs-you" | "done") => (
    <OnOff on={n()?.[key] ?? true} label={n()?.[key] ?? true ? "On" : "Off"} onChange={(on) => write(["notifications", key], String(on), (w) => failed.set(w))} />
  );
  // None is `sound = false`; System and the cues are `cue`, turning `sound` on again when it was off.
  const sound = () => (n()?.sound === false ? "none" : (n()?.cue ?? "system"));
  const own = () => (CUES as readonly string[]).includes(sound());
  const volume = () => n()?.volume ?? 70;
  // Tens, and a number written by hand between them, kept visible.
  const volumes = () => [...new Set([...Array.from({ length: 11 }, (_, i) => i * 10), volume()])].sort((a, b) => a - b);
  const pickSound = (v: string) =>
    v === "none"
      ? write(["notifications", "sound"], "false", (w) => failed.set(w))
      : write(["notifications", "cue"], v, (w) => (failed.set(w), !w && n()?.sound === false ? write(["notifications", "sound"], "true", (x) => failed.set(x)) : undefined));
  // Made once: shown and hidden below as the sound changes, never built again.
  const play = <Button text="Play" kind="ghost" size="sm" onPress={() => playCue(sound(), volume())} />;
  const volumeRow = (
    <SetRow label="Volume" config="[notifications] volume" hint="Orrery's cue only, 0 to 100. Default 70.">
      <Pick
        label="Volume"
        options={volumes().map((v) => ({ value: String(v), label: v === 0 ? "0 (silent)" : String(v) }))}
        value={String(volume())}
        width={12}
        onChange={(v) => write(["notifications", "volume"], v, (w) => failed.set(w))}
      />
    </SetRow>
  );
  return (
    <View>
      <SetRow first label="Needs you" config="[notifications] needs-you" hint="An agent stops to ask you something.">
        {toggle("needs-you")}
      </SetRow>
      <SetRow label="Done" config="[notifications] done" hint="An agent finishes its turn.">
        {toggle("done")}
      </SetRow>
      <SetRow label="Sound" config="[notifications] sound, cue" hint="System: the toast plays your system's sound. A cue: Orrery plays its own and the toast is silent. None: silent.">
        <Pick
          label="Sound"
          options={[
            { value: "none", label: "None" },
            { value: "system", label: "System" },
            ...CUES.map((c) => ({ value: c, label: c[0].toUpperCase() + c.slice(1) })),
          ]}
          value={sound()}
          width={24}
          onChange={pickSound}
        />
        {own() ? play : null}
      </SetRow>
      {own() ? volumeRow : null}
      <SetRow label="When" config="[notifications] when" hint="While away: only when Orrery is not the window in front. Always: also when it is, but never for the agent you are looking at.">
        <Choice label="When" options={[["unfocused", "While away"], ["always", "Always"], ["never", "Never"]]} value={n()?.when ?? "unfocused"} onChange={(v) => write(["notifications", "when"], v, (w) => failed.set(w))} />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>Three or more within two seconds come as one. On Windows, Focus Assist hides them, and a toast shows the app's name only once its Start-menu shortcut exists (the tray adds it).</Muted>
    </View>
  );
}

/** `[layout.size]`: columns for the sides, rows for the bottom (a column is 8 points here, a row 16). */
function Layout() {
  const draft = signal({ left: String(sizes().left), right: String(sizes().right), below: String(sizes().below) });
  const failed = signal<string | null>(null);
  const field = (k: "left" | "right" | "below") => (
    <Field value={draft()[k]} onChange={({ value }: any) => draft.update((d) => ({ ...d, [k]: value }))} accessibilityLabel={`${k} size`} style={{ width: 80 }} />
  );
  const save = () => {
    const n = (s: string) => Number(s.trim());
    const next = { left: n(draft().left), right: n(draft().right), below: n(draft().below) };
    const bad = (Object.keys(next) as (keyof typeof next)[]).find((k) => !Number.isInteger(next[k]) || next[k] < 1 || next[k] > 500);
    if (bad) return failed.set(`The ${bad} size must be a whole number from 1 to 500.`);
    failed.set(null);
    sizes.set(next);
    saveLayout("Sizes saved to");
  };
  return (
    <View>
      <SetRow first label="Left pane" config="[layout.size] left" hint="Columns. Default 32.">{field("left")}</SetRow>
      <SetRow label="Right pane" config="[layout.size] right" hint="Columns. Default 39.">{field("right")}</SetRow>
      <SetRow label="Bottom pane" config="[layout.size] below" hint="Rows. Default 10.">{field("below")}</SetRow>
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>Which view sits in which pane is set by Layout mode ([layout] left, right, below).</Muted>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", paddingTop: 8 }}>
        <Button text="Save" kind="primary" size="sm" onPress={save} />
      </View>
    </View>
  );
}

/** `[layout] hidden`: Show and Hide write it at once (the same as a block's ✕ and Commands' Show). */
function Views() {
  const list = () => views().filter((v) => v.place === "pane.left" || v.place === "pane.right" || v.place === "below");
  return (
    <View>
      {list().length === 0 ? <Muted style={{ paddingVertical: 12 }}>No view beside your agents yet: install one from Add-ons.</Muted> : null}
      {list().map((v, i) => {
        const hidden = () => hiddenViews().includes(v.key);
        return (
          <SetRow first={i === 0} label={v.title} config={`[layout] hidden  ${v.key}`} hint={hidden() ? "Off screen" : `Shown in the ${region(v) === "below" ? "bottom" : region(v)} pane`}>
            {hidden() ? <Button text="Show" size="sm" onPress={() => showView(v.key)} /> : <Button text="Hide" kind="ghost" size="sm" onPress={() => hideView(v.key)} />}
          </SetRow>
        );
      })}
      {views().some((v) => v.ext === "files") ? <FilesAutosave first={list().length === 0} /> : null}
    </View>
  );
}

/** Changes' own page: its list setting, once the Changes extension is installed (it is its key). */
function Changes() {
  return views().some((v) => v.ext === "changes") ? <ChangesList /> : <Muted style={{ paddingVertical: 12 }}>Changes is not installed: install it from Add-ons.</Muted>;
}

/** `[extensions.files] autosave` in config.toml: when a file tab saves by itself. Files reads it when it starts. */
function FilesAutosave(p: { first?: boolean }) {
  const now = signal("off");
  const failed = signal<string | null>(null);
  call<{ value?: unknown }>("extSetting", { id: "files", key: "autosave" }).then((r) => now.set(r?.value === "focus" || r?.value === "delay" ? r.value : "off"), () => undefined);
  const set = (v: string) =>
    call("extSetting", { id: "files", key: "autosave", value: v }).then(
      () => (failed.set(null), now.set(v), say(`✓ [extensions.files] autosave = "${v}" in config.toml`)),
      (e) => failed.set(explain(e)),
    );
  return (
    <View>
      <SetRow first={p.first} label="Autosave" config="[extensions.files] autosave" hint="When a file tab saves by itself: never, when it loses the focus, or a second after the last edit. Applies to files opened after the change.">
        <Seg
          label="Autosave"
          text
          options={[
            { value: "off", icon: "close", label: "Off" },
            { value: "focus", icon: "eye", label: "On focus loss" },
            { value: "delay", icon: "clock", label: "After 1 s" },
          ]}
          value={now()}
          onChange={set}
        />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
    </View>
  );
}

/** `[extensions.changes] list` in config.toml: how the Changes dialog lists files; its own switch writes it too. */
function ChangesList() {
  const now = signal("tree");
  const failed = signal<string | null>(null);
  call<{ value?: unknown }>("extSetting", { id: "changes", key: "list" }).then((r) => now.set(r?.value === "flat" ? "flat" : "tree"), () => undefined);
  const set = (v: string) =>
    call("extSetting", { id: "changes", key: "list", value: v }).then(
      () => (failed.set(null), now.set(v), say(`✓ [extensions.changes] list = "${v}" in config.toml`)),
      (e) => failed.set(explain(e)),
    );
  return (
    <View>
      <SetRow first label="Changes list" config="[extensions.changes] list" hint="How the Changes dialog lists the changed files; the dialog's own switch changes it too.">
        <Seg
          label="Changes list"
          text
          options={[
            { value: "tree", icon: "branch", label: "Tree" },
            { value: "flat", icon: "menu", label: "Flat" },
          ]}
          value={now()}
          onChange={set}
        />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>{`[extensions.changes] list = "${now()}" in config.toml: written when you change it here.`}</Muted>
    </View>
  );
}

/** The status box's mark: its icon, and the token of its colour. */
const ASK_MARK: Record<Now["kind"], [icon: string, tone: "ok" | "at" | "d"]> = {
  ready: ["check", "ok"],
  checking: ["", "d"],
  off: ["bot", "d"],
  none: ["bot", "d"],
  silent: ["alert", "at"],
  out: ["alert", "at"],
  gone: ["alert", "at"],
  paused: ["alert", "at"],
  trouble: ["alert", "at"],
};

/** `[new-session.ask]` (decision 0213, board `#settings-agent`): whether Orrery may ask an agent, which one, for what. */
function YourAgent(p: { onFirst: (status: () => Status, done: () => void) => void }) {
  // For the first yes, which names another agent of this computer.
  loadLaunchers();
  const s = signal<Status | null>(null);
  /** Why the status did not come, and why the last press wrote nothing. */
  const unread = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const answers = lastOnly<{ s: Status; checked: boolean }>(
    ({ s: now, checked }) => {
      unread.set(null);
      s.set(now);
      // What is known at once, then again with the sign-in, which may take seconds. Before the yes no program runs.
      if (!checked && now.on && !now.trouble) ask();
    },
    (e) => unread.set(explain(e)),
  );
  /** `check`: false runs nothing, true asks every agent (the dialog is open); left out, those that are named. */
  const ask = (check?: boolean) => answers.ask(call<Status>("ask.status", { check }).then((s) => ({ s, checked: check !== false })));
  const load = () => ask(false);
  load();
  const offs = [on("ask.changed", load), on("config.changed", load)];
  cleanup(() => (offs.forEach((off) => off()), answers.drop()));

  const put = (writes: Write[]) => writeAll(writes).then(() => (failed.set(null), load()), (e) => (failed.set(explain(e)), load()));
  const again = () => call("ask.again", {}).then(() => (failed.set(null), load()), (e) => failed.set(explain(e)));
  const state = computed(() => (s() ? askNow(s()!, trouble() ? troubleLine(trouble()!, Date.now()) : null) : null));
  const kind = computed(() => state()?.kind);
  const isOn = () => kind() !== "none" && !!s()?.on;
  /** What stands below is chosen only while Orrery may ask. */
  const off = () => kind() === "off" || kind() === "trouble";
  return (
    <View>
      {s() ? (
        <SetRow first label="Use my agent" config="[new-session.ask] on" hint="Off: nothing is asked, and the lines you wrote yourself stay.">
          <OnOff on={isOn()} label={isOn() ? "On" : "Off"} disabled={kind() === "none" || kind() === "trouble"} onChange={(to) => (to ? (p.onFirst(() => s()!, load), ask(true)) : put(turnOff()))} />
        </SetRow>
      ) : null}
      {state() ? <AskState now={() => state()!} /> : null}
      {kind() === "paused" ? (
        <View style={{ flexDirection: "row", paddingTop: 8 }}>
          <Button text="Try again" icon="refresh" size="sm" onPress={again} />
        </View>
      ) : null}
      {unread() || failed() ? (
        <View style={{ paddingTop: 8 }}>
          <Notice kind="er" text={(unread() ?? failed())!} />
        </View>
      ) : null}
      {kind() === "none" ? <NoAgents status={() => s()!} /> : null}
      {s() && kind() !== "none" ? (
        <View>
          <Group text="Which agent for which work" />
          <Muted style={{ fontSize: 13, paddingTop: 4, paddingBottom: 6 }}>A line for a session is simple work. A list of risks is hard work.</Muted>
          {TIERS.map((t, i) => (
            <AskTier first={i === 0} id={t.id} label={t.label} status={() => s()!} disabled={off()} put={put} />
          ))}
          {cannot(s()!) ? <Muted style={{ fontSize: 13, paddingVertical: 4 }}>{cannot(s()!)}</Muted> : null}
          <Group text="Lines of folders and sessions" />
          <SetRow first stack label="When it writes the lines" config="[new-session.ask] lines" hint="A line you typed yourself is never written over.">
            <Pick label="When it writes the lines" options={WHEN} value={s()!.lines ?? "finish"} width={32} disabled={off()} onChange={(v) => put(linesWhen(v))} />
          </SetRow>
          <Muted style={{ fontSize: 13, paddingBottom: 6 }}>When your plan is used up, Orrery stops asking and says so here. What was used is in Cost.</Muted>
        </View>
      ) : null}
    </View>
  );
}

/** What stands now: who would be asked, whose account pays, or what stops it and the way out. */
function AskState(p: { now: () => Now }) {
  const n = p.now;
  const mark = () => ASK_MARK[n().kind];
  const at = () => mark()[1] === "at";
  const copy = () => {
    try {
      (nsh as any).Clipboard.writeText(n().command);
      say(`✓ Copied: ${n().command}`);
    } catch (e) {
      say(`✗ Not copied (${explain(e)}): type it in a terminal`);
    }
  };
  return (
    <View style={{ flexDirection: "row", gap: 8, paddingVertical: 10, paddingHorizontal: 12, borderWidth: 1, borderColor: at() ? `${palette.at}66` : ds.hair, borderRadius: radius.md, backgroundColor: at() ? `${palette.at}1a` : palette.bar }}>
      <View style={{ paddingTop: 3, flexShrink: 0 }}>{mark()[0] ? <Icon name={mark()[0]} size={14} color={palette[mark()[1]]} /> : <Ring size={14} />}</View>
      <View style={{ flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
        <Text style={{ fontSize: 13, lineHeight: 19, color: palette.d2 }}>
          {n().lead ? <Text style={{ fontWeight: "500", color: at() ? palette.at : palette.ink }}>{`${n().lead} `}</Text> : null}
          <Text>{n().text}</Text>
        </Text>
        {n().command ? (
          <View style={{ flexDirection: "row", alignItems: "center", alignSelf: "flex-start", gap: 2, height: 26, paddingLeft: 8, borderWidth: 1, borderColor: ds.hair, borderRadius: radius.sm, backgroundColor: ds.well }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{n().command}</Text>
            <IconButton icon="copy" size="sm" title={`Copy ${n().command}`} onPress={copy} />
          </View>
        ) : null}
        {n().small ? <Text style={{ fontSize: 12, lineHeight: 18, color: at() ? palette.d2 : palette.d }}>{n().small}</Text> : null}
      </View>
    </View>
  );
}

/** One kind of work: its agent, model and effort, side by side, one under the other on a narrow page. */
function AskTier(p: { id: TierId; label: string; first: boolean; status: () => Status; disabled: boolean; put: (w: Write[]) => void }) {
  const c = () => choices(p.status(), p.id);
  // `Pick` counts its width in cells of 8 points.
  const width = () => Math.floor((narrow() ? bodyWidth() : (bodyWidth() - 20) / 3) / 8);
  const field = (name: string, of: "agent" | "model" | "effort", onChange: (v: string) => void) => (
    <View style={{ gap: 4 }}>
      <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>{name.toUpperCase()}</Text>
      <Pick label={`${p.label}: ${name}`} options={c()[of].options} value={c()[of].value} width={width()} disabled={p.disabled} onChange={onChange} />
    </View>
  );
  return (
    <View style={{ paddingTop: 8, paddingBottom: 4, borderTopWidth: p.first ? 0 : 1, borderColor: ds.hair }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: 8 }}>
        <Text style={{ fontWeight: "500", color: palette.ink }}>{p.label}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`[new-session.ask.${p.id}]`}</Text>
      </View>
      <View style={{ flexDirection: narrow() ? "column" : "row", gap: narrow() ? 6 : 10, paddingVertical: 8 }}>
        {field("Agent", "agent", (v) => p.put(tierAgent(p.status(), p.id, v)))}
        {field("Model", "model", (v) => p.put(tierValue(p.id, "model", v)))}
        {field("Effort", "effort", (v) => p.put(tierValue(p.id, "effort", v)))}
      </View>
      {problemOf(p.status(), p.id) ? <Notice kind="er" text={problemOf(p.status(), p.id)!} /> : null}
    </View>
  );
}

/** Nobody to ask: how to get an agent that can answer, and the names of those that cannot yet. */
function NoAgents(p: { status: () => Status }) {
  const open = (url: string) => (nsh as any).openUrl(url).catch((e: unknown) => say(`✗ The browser did not open (${explain(e)}): the page is ${url}`));
  return (
    <View>
      <Group text="Agents" />
      {askable(p.status()).map((a, i) => (
        <SetRow first={i === 0} label={a.title} hint="Not installed on this computer.">
          {a.install?.startsWith("https://") ? <Button text="How to install" icon="external" size="sm" onPress={() => open(a.install!)} /> : null}
        </SetRow>
      ))}
      {p.status().candidates.filter((a) => !a.canAsk).map((a) => (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, height: 32, borderTopWidth: 1, borderColor: ds.hair }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: palette.d }}>{a.title}</Text>
          <Text style={{ fontSize: 12, color: palette.d }}>cannot answer without tools yet</Text>
        </View>
      ))}
    </View>
  );
}

function MachinesLink() {
  const others = () => machines().filter((m) => !m.local && !m.unused);
  return (
    <View>
      <SetRow first label="Machines" config="[machines.<name>] ssh" hint={others().length ? `${others().length} besides this computer` : "Only this computer"}>
        <Button text="Open Machines" size="sm" onPress={() => screen.set("machines")} />
      </SetRow>
    </View>
  );
}

/** One row per app Orrery can bring folders and sessions from (`migrationSources`); Import… opens the one dialog on it. */
function Migrations() {
  const list = signal<MigrationSource[] | null>(null);
  const failed = signal<string | null>(null);
  migrationSources().then(
    (l) => list.set(l ?? []),
    (e) => failed.set(explain(e)),
  );
  return (
    <View>
      {failed() ? <Notice kind="er" text={`Could not list the apps to import from: ${failed()}`} /> : null}
      {list() === null && !failed() ? <Muted style={{ paddingVertical: 10 }}>Looking for other apps…</Muted> : null}
      {(list() ?? []).map((s, i) => (
        <SetRow first={i === 0} label={s.name} config={`[migration] ${s.id}`} hint={s.hint}>
          {s.canImport ? (
            <Button text="Import…" size="sm" onPress={() => openMigration(s.id)} />
          ) : (
            <View tooltip={tip(s.why)} accessibilityLabel={s.why ? `Import… · ${s.why}` : "Import…"}>
              <Button text="Import…" size="sm" disabled />
            </View>
          )}
        </SetRow>
      ))}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>Each import lists only what is new since the last one, and changes nothing in the other app. Sessions arrive stopped. Don't ask again stops only the question at start; Import… here still works.</Muted>
    </View>
  );
}

/**
 * Orrery's skill (decision 0189 §7, board `#settings-skill-agents`): a row per agent found with its state and Install,
 * Update or Remove; Install for all on top. The same writer as `orrery skills`; a failure stays on the page.
 */
function Skill() {
  const busy = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const run = (op: string, ids: string[] | undefined, what: string, done: string) => {
    busy.set(what);
    failed.set(null);
    skillsOp(op, ids).then(
      (s) => {
        busy.set(null);
        if (s?.failed.length) failed.set(s.failed.map((f) => `${f.title}: ${f.why}`).join("\n"));
        else if (s) say(`✓ ${done}`);
      },
      (e) => {
        busy.set(null);
        failed.set(explain(e));
      },
    );
  };
  skillsOp("status").then(undefined, (e) => failed.set(explain(e)));
  const found = () => skills()?.agents ?? [];
  const remove = (id: string, title: string) =>
    confirm({ title: `Remove Orrery's skill from ${title}?`, text: "Only what Orrery wrote goes: its skill, and its block between its markers.", yes: "Remove", act: () => run("remove", [id], id, `Orrery's skill removed from ${title}`) });
  return (
    <View>
      <Group text="Orrery's skill" />
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      {skills()?.keyError ? <Notice kind="er" text={`skills.install: ${skills()!.keyError}`} /> : null}
      {skills() === null && !failed() ? <Muted style={{ paddingVertical: 10 }}>Looking for agents…</Muted> : null}
      {skills() && !found().length ? <Muted style={{ paddingVertical: 10 }}>No agent found on this computer.</Muted> : null}
      {found().length ? (
        <SetRow first label="All agents" config="[skills] install" hint="Install or update the skill in every agent found below.">
          <Button text={busy() === "all" ? "Installing…" : "Install for all"} kind="primary" size="sm" disabled={!!busy()} onPress={() => run("install", undefined, "all", "Orrery's skill installed for every agent found")} />
        </SetRow>
      ) : null}
      {found().map((a) => (
        <SetRow label={a.title} hint={skillHint(a)}>
          <SkillStatus state={a.state} />
          {a.state === "not-installed" ? <Button text={busy() === a.id ? "Installing…" : "Install"} kind="primary" size="sm" disabled={!!busy()} onPress={() => run("install", [a.id], a.id, `Orrery's skill installed for ${a.title}`)} /> : null}
          {a.state === "update-available" ? <Button text={busy() === a.id ? "Updating…" : "Update"} kind="primary" size="sm" disabled={!!busy()} onPress={() => run("update", [a.id], a.id, `Orrery's skill updated for ${a.title}`)} /> : null}
          {a.state === "damaged" ? <Button text="Try again" size="sm" disabled={!!busy()} onPress={() => run("install", [a.id], a.id, `Orrery's skill installed for ${a.title}`)} /> : null}
          {a.state !== "not-installed" && a.state !== "damaged" ? <Button text="Remove" kind="ghost" size="sm" disabled={!!busy()} onPress={() => remove(a.id, a.title)} /> : null}
        </SetRow>
      ))}
    </View>
  );
}

function About() {
  const running = () => about()?.node.running ?? !params.nodeError;
  const failed = signal<string | null>(null);
  const trace = () => about()?.log?.trace ?? false;
  return (
    <View>
      <SetRow first label="Version">
        <Value text={about()?.version ?? params.version ?? "a dev build"} />
      </SetRow>
      <SetRow label="Node" hint={running() ? undefined : "Run orrery node up in a terminal, then reopen Orrery."}>
        {running() ? <Badge text="● running" tint="ok" /> : <Badge text="✗ not running" tint="er" />}
      </SetRow>
      {!running() && params.nodeError ? <Notice kind="er" text={params.nodeError} /> : null}
      <SetRow label="Workspace" hint="Its own config-ade.toml, read after yours.">
        <Value text={about()?.workspaceFile ?? params.cwd} />
      </SetRow>
      <SetRow label="Your setup" hint="config-ade.toml in Orrery's home (ORRERY_HOME, or ~/.orrery).">
        <Value text={about()?.userFile ?? ""} />
      </SetRow>
      <SetRow label="Orrery's home" hint="Extensions, sessions and sign-ins live here.">
        <Value text={about()?.home ?? ""} />
      </SetRow>
      <SetRow label="Log file" hint="logs/desktop.log in Orrery's home: what went wrong on this computer. Never terminal text, keys or file contents.">
        <Button text="Open the log file" size="sm" onPress={() => call("openLog").catch((e) => say(`✗ The log did not open: ${explain(e)}`))} />
      </SetRow>
      <SetRow label="Trace events" config="[log] trace" hint="Writes every event and call between the window and Orrery into the log, for a bug report. Applies now; stops by itself at 20 MB. Names and sizes only, never what an event carries.">
        <OnOff on={trace()} label={trace() ? "On" : "Off"} onChange={(on) => write(["log", "trace"], String(on), (w) => failed.set(w))} />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <SetRow label="Send error reports" config="[feedback] errors" hint={about()?.feedback?.on === false ? "Every 30 minutes, the warnings and errors of Orrery's own log would go to the Orrery team. Nothing is sent now: [feedback] url or key is empty." : "Every 30 minutes, the warnings and errors of Orrery's own log go to the Orrery team, with this version and your system. Keys, tokens, passwords in links and your home folder are masked first; never terminal text or file contents."}>
        <OnOff on={about()?.feedback?.errors ?? true} label={(about()?.feedback?.errors ?? true) ? "Sending" : "Not sending"} onChange={(on) => write(["feedback", "errors"], String(on), (w) => failed.set(w))} />
      </SetRow>
      <SetRow label="Send feedback" config="[feedback] url" hint={'A message to the Orrery team, with this version and your system only. With url = "" your mail app opens instead.'}>
        <Button text="Send feedback…" size="sm" onPress={openFeedback} />
      </SetRow>
      {os() === "windows" ? <DefenderRow /> : null}
    </View>
  );
}

const os = () => String((nsh as any).platform?.os ?? "");

/** The folder every directory is in, when deeper than a drive and not the home folder itself; else a path to edit. */
export function commonFolder(dirs: string[], home: string): string {
  const parts = (d: string) => d.replace(/\//g, "\\").replace(/\\+$/, "").split("\\");
  const lists = dirs.filter(Boolean).map(parts);
  let common = lists[0] ?? [];
  for (const l of lists) {
    let i = 0;
    while (i < common.length && i < l.length && common[i].toLowerCase() === l[i].toLowerCase()) i++;
    common = common.slice(0, i);
  }
  const path = common.join("\\");
  return common.length > 1 && path.toLowerCase() !== parts(home).join("\\").toLowerCase() ? path : "C:\\path\\to\\your\\code";
}

/** Windows only: Defender scans every file a checkout writes; the line that stops it for one folder, run by the person. */
function DefenderRow() {
  // The folder every session's directory is in (deeper than a drive or the home folder), else the person names it.
  const folder = () => commonFolder(sessions().map((s) => s.dir ?? ""), home() ?? "");
  const line = () => `Add-MpPreference -ExclusionPath '${folder().replace(/'/g, "''")}'`;
  const copy = () => {
    try {
      (nsh as any).Clipboard.writeText(line());
      say("✓ Copied: run it in PowerShell opened as administrator");
    } catch (e) {
      say(`✗ Not copied (${explain(e)}): select the line and copy it by hand`);
    }
  };
  return (
    <SetRow label="Slow checkouts on Windows?" hint="Windows Defender scans every file a new worktree or checkout writes. Excluding the folder your code is in makes it several times faster, and Defender then no longer scans what is in it. Run this line in PowerShell opened as administrator; Orrery never runs it for you.">
      <View style={{ gap: 6, alignItems: "flex-end", maxWidth: 320 }}>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{line()}</Text>
        <Button text="Copy" kind="ghost" size="sm" onPress={copy} />
      </View>
    </SetRow>
  );
}
