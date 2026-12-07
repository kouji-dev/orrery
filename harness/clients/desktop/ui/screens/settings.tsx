// Settings: the keys of config-ade.toml, each row naming its key, so writing the key by hand does the same.
// Only what the host can write is editable (layout sizes, hidden views); the rest is shown with where to set it.
import * as nsh from "nsh";
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Field, Kbd, Muted, Notice, OnOff, Pick, Scroll, Seg, ds, palette, setLook } from "@getorrery/app/ui";
import { call, explain, params } from "app/orrery.js";
import { hideView, region, save as saveLayout, showView } from "app/layout.js";
import { hiddenViews, machines, say, screen, sizes, views } from "app/state.js";
import { chordFromEvent, COMMANDS, PRESET_LABEL, type Preset } from "../keys.js";
import { chords, keyConfig, loadKeys } from "../keybind.js";
import { launchers, loadLaunchers, question } from "../bits.js";
import { motionSetting } from "../shell.js";
import { CUES, playCue } from "app/cue.js";
import { openFeedback } from "../feedback-dialog.js";
import { defaultShell, defaults, foundShells, home, load as loadSessions, removeShell, saveDefaults, saveShell, sessions, setDefaultShell, shells, type Defaults, type Shell } from "../sessions.js";

/** What `orrery.about` replies: where this Orrery's setup is, and what the file says now. */
interface AboutInfo {
  version: string;
  home?: string;
  userFile?: string;
  workspaceFile: string;
  leader: string;
  keys?: { preset: Preset; bind: Record<string, string> };
  look?: { theme: string };
  updates: { mode: string; channel: string };
  notifications: { "needs-you": boolean; done: boolean; when: string; sound?: boolean; cue?: string; volume?: number };
  log?: { trace: boolean };
  node: { running: boolean };
}
const about = signal<AboutInfo | null>(null);
const loadAbout = () => call<AboutInfo>("about").then((a) => about.set(a ?? null), () => undefined);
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

type Section = "keys" | "appearance" | "terminals" | "layout" | "views" | "updates" | "notifications" | "machines" | "about";
const SECTIONS: { id: Section; label: string; icon: string; sub: string }[] = [
  { id: "keys", label: "Keys", icon: "terminal", sub: "The leader key, and the chords that run a command at once" },
  { id: "appearance", label: "Appearance", icon: "sun", sub: "Dark, light, or what the system uses" },
  { id: "terminals", label: "Terminals", icon: "terminal", sub: "The shells a session can run, and the default one" },
  { id: "layout", label: "Layout", icon: "split", sub: "How wide the side panes are and how tall the bottom one" },
  { id: "views", label: "Views", icon: "sidebar", sub: "Views kept off screen until you show them" },
  { id: "updates", label: "Updates", icon: "refresh", sub: "When a new version of Orrery is installed" },
  { id: "notifications", label: "Notifications", icon: "bell", sub: "When Orrery tells you an agent needs you or is done" },
  { id: "machines", label: "Machines", icon: "machines", sub: "Computers your agents run on" },
  { id: "about", label: "About", icon: "info", sub: "This Orrery and where its setup lives" },
];

/** One setting: label, its config key and a hint on the left; the control on the right. */
function SetRow(p: { label: string; config?: string; hint?: string; children?: any }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 16, paddingVertical: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
      {/* minWidth: a long value (a path) beside it must not squeeze the label into one letter a line. */}
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 180, gap: 3 }}>
        <Text style={{ color: palette.ink, fontWeight: "500" }}>{p.label}</Text>
        {p.config ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{p.config}</Text> : null}
        {p.hint ? <Text style={{ fontSize: 12, color: palette.d }}>{p.hint}</Text> : null}
      </View>
      {p.children ?? null}
    </View>
  );
}

/** A value at the row's right: a long one (a path) is cut with an ellipsis, its whole text in the tooltip. */
const Value = (p: { text: string }) => (
  <View tooltip={p.text} style={{ flexShrink: 1, minWidth: 0 }}>
    <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{p.text}</Text>
  </View>
);

export function Settings() {
  const section = signal<Section>("keys");
  loadAbout();
  const stop = keymap.bind({ escape: () => screen.set(null) }, { when: "always" });
  cleanup(stop);
  const cur = () => SECTIONS.find((s) => s.id === section())!;
  return (
    <Frame
      icon="settings"
      title="Settings"
      sub="config-ade.toml"
      nav={
        <View style={{ gap: 2 }}>
          {SECTIONS.map((s) => (
            <NavItem icon={s.icon} text={s.label} on={section() === s.id} onPress={() => section.set(s.id)} />
          ))}
        </View>
      }
      head={cur().label}
      headSub={cur().sub}
    >
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
        {section() === "keys" ? <Keys /> : section() === "appearance" ? <Appearance /> : section() === "terminals" ? <Terminals /> : section() === "layout" ? <Layout /> : section() === "views" ? <Views /> : section() === "updates" ? <Updates /> : section() === "notifications" ? <Notifications /> : section() === "machines" ? <MachinesLink /> : <About />}
      </Scroll>
    </Frame>
  );
}

function Keys() {
  const draft = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const now = () => about()?.leader || params.leader || "ctrl+space";
  return (
    <View>
      <SetRow label="Leader" config="[keys] leader" hint="A key like ctrl+space or alt+a. It applies the next time Orrery starts.">
        <Kbd k={now()} />
        <Field value={draft() ?? now()} onChange={({ value }: any) => draft.set(value)} accessibilityLabel="Leader key" style={{ width: 140 }} />
        <Button text="Save" kind="primary" onPress={() => write(["keys", "leader"], (draft() ?? now()).trim(), (w) => failed.set(w))} />
      </SetRow>
      <SetRow label="Preset" config="[keys] preset" hint="Chords from the editor you know, beside the leader. Orrery: the leader, and ctrl+b for the sidebar.">
        <Pick
          label="Keys preset"
          options={(Object.keys(PRESET_LABEL) as Preset[]).map((value) => ({ value, label: PRESET_LABEL[value] }))}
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
        A chord needs ctrl, alt or meta, or is an F-key. It runs anywhere but in a screen like this one, an agent's terminal included: that agent never gets the chord, unless you turn its In a terminal off. Close's is off until you change it, so a shell keeps ctrl+w. A workspace's config-ade.toml wins over what is written here.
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
          style={{ paddingHorizontal: 10, height: 26, justifyContent: "center", borderWidth: 1, borderRadius: 6, borderColor: palette.pri }}
        >
          <Text style={{ fontSize: 12, color: palette.d2 }}>Press a chord…</Text>
        </View>
      ) : chords()[p.what] ? (
        <Kbd k={chords()[p.what]} />
      ) : (
        <Muted style={{ fontSize: 12 }}>none</Muted>
      )}
      {/* `find` has none: it already runs only in a terminal. Off = `[keys] terminal` lists it; unset reads as
          `TERMINAL_DEFAULT`, and a change writes the whole list (`terminal = []` when it is empty). */}
      {chords()[p.what] && p.what !== "find" ? (
        <View tooltip="Off: while a terminal has the keys, this chord goes to the program in it. It still runs everywhere else.">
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
      <Button text="Change" kind="ghost" onPress={() => listening.set(true)} />
      {mine() !== undefined ? <Button text="Reset" kind="ghost" onPress={() => write(["keys", "bind", p.what], "", done)} /> : null}
    </SetRow>
  );
}

/** `[look] theme`: applied at once (the kit swaps its tokens and the views load again). */
function Appearance() {
  const failed = signal<string | null>(null);
  const now = () => about()?.look?.theme ?? (params as { theme?: string }).theme ?? "dark";
  return (
    <View>
      <SetRow label="Theme" config="[look] theme" hint="Applies now. An agent's terminal keeps the colours its program draws.">
        <View style={{ flexDirection: "row", gap: 6 }}>
          {([["dark", "Dark"], ["light", "Light"], ["system", "System"]] as [string, string][]).map(([v, text]) => (
            <Button text={text} kind={now() === v ? "primary" : "ghost"} onPress={() => write(["look", "theme"], v, (w) => { failed.set(w); if (!w) setLook(v); })} />
          ))}
        </View>
      </SetRow>
      <SetRow label="Motion" config="[layout] motion" hint="The sidebar's slide, the working mark's turn, the logo's fade. System follows your computer's reduce-motion setting.">
        <View style={{ flexDirection: "row", gap: 6 }}>
          {([["system", "System"], ["on", "On"], ["off", "Off"]] as ["system" | "on" | "off", string][]).map(([v, text]) => (
            <Button text={text} kind={motionSetting() === v ? "primary" : "ghost"} onPress={() => write(["layout", "motion"], v, (w) => { failed.set(w); if (!w) motionSetting.set(v); })} />
          ))}
        </View>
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
    question.set({
      title: `Remove ${name}?`,
      text: n === 1 ? "A session uses it: started again, it runs the default shell." : `${n} sessions use it: started again, they run the default shell.`,
      yes: "Remove",
      act: () => run(removeShell(name)),
    });
  };
  const set = (k: "name" | "command" | "args") => ({ value }: any) => draft.update((d) => ({ ...d, [k]: value }));
  // Made once: beside the rows that come and go, a field placed inline would be built again and lose its focus.
  const fields = (
    <View style={{ gap: 10, paddingVertical: 12 }}>
      <View style={{ flexDirection: "row", gap: 10 }}>
        <View style={{ width: 140 }}>
          <Field label="Name" value={draft().name} onChange={set("name")} placeholder="pwsh" accessibilityLabel="Shell name" />
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
          <Field label="Command" value={draft().command} onChange={set("command")} placeholder="A path, or a program on PATH" accessibilityLabel="Shell command" />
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
      <SetRow label="System shell" config="[terminal] shell" hint="What your computer opens. Sessions run it while no shell is the default.">
        {defaultShell() === null ? <Badge text="default" tint="ac" /> : <Button text="Make default" kind="ghost" onPress={() => run(setDefaultShell(null))} />}
      </SetRow>
      {shells().length === 0 ? <Muted style={{ paddingVertical: 12 }}>No shell configured: sessions run the system shell</Muted> : null}
      {shells().map((s) => (
        <SetRow label={s.name} config={commandLine(s)}>
          {defaultShell() === s.name ? <Badge text="default" tint="ac" /> : <Button text="Make default" kind="ghost" onPress={() => run(setDefaultShell(s.name))} />}
          <Button text="Edit" kind="ghost" onPress={() => edit(s)} />
          <Button text="Remove" kind="ghost" onPress={() => remove(s.name)} />
        </SetRow>
      ))}
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Text style={{ paddingTop: 16, fontWeight: "600", color: palette.ink }}>{editing() ? `Edit ${editing()}` : "Add a shell"}</Text>
      {fields}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 8 }}>
        {editing() ? <Button text="Cancel" kind="ghost" onPress={clear} /> : null}
        <Button text={editing() ? "Save" : "Add"} kind="primary" onPress={save} />
      </View>
      {foundShells().length ? <Text style={{ paddingTop: 16, fontWeight: "600", color: palette.ink }}>Found on this computer</Text> : null}
      {foundShells().map((f) => (
        <SetRow label={f.name} config={commandLine(f)}>
          <Button text="Add" onPress={() => run(saveShell(f))} />
        </SetRow>
      ))}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>{`A session runs its own shell, else the default. It starts in its directory, else your home folder${home() ? ` (${home()})` : ""}. Written to your config-ade.toml:`}</Muted>
      <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{configLines()}</Text>
      <NewSession />
    </View>
  );
}

/** `[new-session]`: what New session starts on. Each row writes its key on change (a field on blur or Enter); a
 *  refusal is said under its row and nothing is written. */
function NewSession() {
  loadLaunchers();
  const failed = signal<Partial<Record<keyof Defaults, string>>>({});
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
  const worktreesField = field("worktrees", "Worktrees folder", "{repo}-worktrees");
  const err = (k: keyof Defaults) => (failed()[k] ? <Notice kind="er" text={failed()[k]!} /> : null);
  return (
    <View>
      <Text style={{ paddingTop: 16, fontWeight: "600", color: palette.ink }}>New session</Text>
      <SetRow label="Run" config="[new-session] run" hint="What Run starts picked on. One not on this computer: the default shell.">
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

/** `[updates]`: read by the desktop app only. A build that was not installed never updates itself. */
function Updates() {
  const failed = signal<string | null>(null);
  const pick = (key: "mode" | "channel", values: [string, string][]) => (
    <View style={{ flexDirection: "row", gap: 6 }}>
      {values.map(([value, text]) => (
        <Button text={text} kind={about()?.updates?.[key] === value ? "primary" : "ghost"} onPress={() => write(["updates", key], value, (w) => failed.set(w))} />
      ))}
    </View>
  );
  return (
    <View>
      <SetRow label="New versions" config="[updates] mode" hint="Tell me: Orrery says when one is out and installs it when you ask. Install: it installs it. Never: it does not look.">
        {pick("mode", [["notify", "Tell me"], ["auto", "Install"], ["off", "Never"]])}
      </SetRow>
      <SetRow label="Channel" config="[updates] channel" hint="Beta also gets the builds before a release.">
        {pick("channel", [["stable", "Stable"], ["beta", "Beta"]])}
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
  const play = <Button text="Play" kind="ghost" onPress={() => playCue(sound(), volume())} />;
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
      <SetRow label="Needs you" config="[notifications] needs-you" hint="An agent stops to ask you something.">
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
        <View style={{ flexDirection: "row", gap: 6 }}>
          {([["unfocused", "While away"], ["always", "Always"], ["never", "Never"]] as [string, string][]).map(([value, text]) => (
            <Button text={text} kind={(n()?.when ?? "unfocused") === value ? "primary" : "ghost"} onPress={() => write(["notifications", "when"], value, (w) => failed.set(w))} />
          ))}
        </View>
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
      <SetRow label="Left pane" config="[layout.size] left" hint="Columns. Default 32.">{field("left")}</SetRow>
      <SetRow label="Right pane" config="[layout.size] right" hint="Columns. Default 39.">{field("right")}</SetRow>
      <SetRow label="Bottom pane" config="[layout.size] below" hint="Rows. Default 10.">{field("below")}</SetRow>
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>Which view sits in which pane is set by Layout mode ([layout] left, right, below).</Muted>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <View style={{ flexDirection: "row", justifyContent: "flex-end", paddingTop: 8 }}>
        <Button text="Save" kind="primary" onPress={save} />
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
      {list().map((v) => {
        const hidden = () => hiddenViews().includes(v.key);
        return (
          <SetRow label={v.title} config={`[layout] hidden  ${v.key}`} hint={hidden() ? "Off screen" : `Shown in the ${region(v) === "below" ? "bottom" : region(v)} pane`}>
            {hidden() ? <Button text="Show" onPress={() => showView(v.key)} /> : <Button text="Hide" kind="ghost" onPress={() => hideView(v.key)} />}
          </SetRow>
        );
      })}
      {views().some((v) => v.ext === "changes") ? <ChangesList /> : null}
      {views().some((v) => v.ext === "files") ? <FilesAutosave /> : null}
    </View>
  );
}

/** `[extensions.files] autosave` in config.toml: when a file tab saves by itself. Files reads it when it starts. */
function FilesAutosave() {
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
      <SetRow label="Autosave" config="[extensions.files] autosave" hint="When a file tab saves by itself: never, when it loses the focus, or a second after the last edit. Applies to files opened after the change.">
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
      <SetRow label="Changes list" config="[extensions.changes] list" hint="How the Changes dialog lists the changed files; the dialog's own switch changes it too.">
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
    </View>
  );
}

function MachinesLink() {
  const others = () => machines().filter((m) => !m.local && !m.unused);
  return (
    <View>
      <SetRow label="Machines" config="[machines.<name>] ssh" hint={others().length ? `${others().length} besides this computer` : "Only this computer"}>
        <Button text="Open Machines" onPress={() => screen.set("machines")} />
      </SetRow>
    </View>
  );
}

function About() {
  const running = () => about()?.node.running ?? !params.nodeError;
  const failed = signal<string | null>(null);
  const trace = () => about()?.log?.trace ?? false;
  return (
    <View>
      <SetRow label="Version">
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
        <Button text="Open the log file" onPress={() => call("openLog").catch((e) => say(`✗ The log did not open: ${explain(e)}`))} />
      </SetRow>
      <SetRow label="Trace events" config="[log] trace" hint="Writes every event and call between the window and Orrery into the log, for a bug report. Applies now; stops by itself at 20 MB. Names and sizes only, never what an event carries.">
        <OnOff on={trace()} label={trace() ? "On" : "Off"} onChange={(on) => write(["log", "trace"], String(on), (w) => failed.set(w))} />
      </SetRow>
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <SetRow label="Send feedback" config="[feedback] url" hint={'A message to the Orrery team, with this version and your system only. With url = "" your mail app opens instead.'}>
        <Button text="Send feedback…" onPress={openFeedback} />
      </SetRow>
      {os() === "windows" ? <DefenderRow /> : null}
      <SetRow label="Orrery ADE" config="[migration] old-ade" hint="Its projects as folders, its worktrees as sessions; only what is new comes.">
        <Button text="Import from the old Orrery ADE…" onPress={() => screen.set("migrate")} />
      </SetRow>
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
        <Button text="Copy" kind="ghost" onPress={copy} />
      </View>
    </SetRow>
  );
}
