// Settings: the keys of config-ade.toml, each row naming its key, so writing the key by hand does the same.
// Only what the host can write is editable (layout sizes, hidden views); the rest is shown with where to set it.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Field, Kbd, Muted, Notice, OnOff, Pick, Scroll, ds, palette, setLook } from "@getorrery/app/ui";
import { call, explain, params } from "app/orrery.js";
import { hideView, region, save as saveLayout, showView } from "app/layout.js";
import { hiddenViews, machines, say, screen, sizes, views } from "app/state.js";
import { chordFromEvent, COMMANDS, PRESET_LABEL, type Preset } from "../keys.js";
import { chords, keyConfig, loadKeys } from "../keybind.js";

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
  notifications: { "needs-you": boolean; done: boolean; when: string };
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

type Section = "keys" | "appearance" | "layout" | "views" | "updates" | "notifications" | "machines" | "about";
const SECTIONS: { id: Section; label: string; icon: string; sub: string }[] = [
  { id: "keys", label: "Keys", icon: "terminal", sub: "The leader key, and the chords that run a command at once" },
  { id: "appearance", label: "Appearance", icon: "sun", sub: "Dark, light, or what the system uses" },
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
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 3 }}>
        <Text style={{ color: palette.ink, fontWeight: "500" }}>{p.label}</Text>
        {p.config ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{p.config}</Text> : null}
        {p.hint ? <Text style={{ fontSize: 12, color: palette.d }}>{p.hint}</Text> : null}
      </View>
      {p.children ?? null}
    </View>
  );
}

const Value = (p: { text: string }) => <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{p.text}</Text>;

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
        {section() === "keys" ? <Keys /> : section() === "appearance" ? <Appearance /> : section() === "layout" ? <Layout /> : section() === "views" ? <Views /> : section() === "updates" ? <Updates /> : section() === "notifications" ? <Notifications /> : section() === "machines" ? <MachinesLink /> : <About />}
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
      <SetRow label="Preset" config="[keys] preset" hint="Chords from the editor you know, beside the leader. Orrery: the leader only.">
        <Pick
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
        A chord needs ctrl, alt or meta, or is an F-key. It runs anywhere but in a screen like this one, an agent's terminal included: that agent never gets the chord. A workspace's config-ade.toml wins over what is written here.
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
      {failed() ? <Notice kind="er" text={failed()!} /> : null}
      <Muted style={{ fontSize: 12, paddingVertical: 10 }}>System follows the light or dark setting of your computer while Orrery runs. A workspace's config-ade.toml wins over what is written here.</Muted>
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
  return (
    <View>
      <SetRow label="Needs you" config="[notifications] needs-you" hint="An agent stops to ask you something.">
        {toggle("needs-you")}
      </SetRow>
      <SetRow label="Done" config="[notifications] done" hint="An agent finishes its turn.">
        {toggle("done")}
      </SetRow>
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
    </View>
  );
}
