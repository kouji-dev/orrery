// Coming from another app (board: desktop `migration`, `migration-cmux`, `migration-cmux-states`): the old Orrery ADE's
// projects or cmux's workspaces become folders, their worktrees or terminals sessions with their agents. One dialog
// for every source (`openMigration`). Asked once at the first start (`checkMigrations`, and the app's shared
// `checkMigration`); Settings › Migrations and the palette open it too.
import { cleanup, signal, Text, View } from "nsh";
import { Badge, Button, Check, Icon, Modal, Muted, Notice, Seg, ds, keymap, palette, type CheckState, fs, radius } from "@getorrery/app/ui";
import { explain } from "app/orrery.js";
import { plural } from "app/migrate.js";
import { say, screen } from "app/state.js";
import { LauncherIcon, launchers, loadLaunchers } from "../bits.js";
import { migrationImport, migrationPreview, migrationSources, type MigrationPlan, type MigrationSource, type MigrationSourceId, type PlannedFolder, type PlannedSession } from "../sessions.js";
import { welcomeDue } from "./welcome.js";
import { ago } from "./addons.js";
import { openSettings } from "./settings.js";
import { loadTabs } from "../tabs.js";

/** The source the dialog opens on; null: the first start's, picked from the sources that ask. */
const opening = signal<MigrationSourceId | null>(null);
export function openMigration(source: MigrationSourceId | null) {
  opening.set(source);
  screen.set("migrate");
}

/** At start: opens the dialog when a source asks (cmux found, nothing answered). A host without the call: nothing. */
export function checkMigrations() {
  Promise.resolve()
    .then(() => migrationSources())
    .then(
      (all) => {
        if ((all ?? []).some((s) => s.ask) && [null, "start", "welcome", "whats-new"].includes(screen())) openMigration(null);
      },
      () => {},
    );
}

const NAMES: Record<MigrationSourceId, string> = { "old-ade": "Orrery ADE", cmux: "cmux" };
/** What a source's folders and sessions are called there. */
const UNITS: Record<MigrationSourceId, [string, string]> = { "old-ade": ["projects", "worktrees"], cmux: ["workspaces", "terminals"] };
const BEHIND: Record<MigrationSourceId, string> = { "old-ade": "Its open files and editor tabs, its settings and theme", cmux: "cmux's own settings" };

/** Closed: Welcome when it is due (the first start asks this first, then welcomes), else nothing. */
const after = () => {
  opening.set(null);
  screen.set(welcomeDue() ? "welcome" : null);
};

type Phase = "loading" | "ready" | "busy" | "failed" | "format";

export function Migrate() {
  const sources = signal<MigrationSource[]>([]);
  /** The first start found several: the segmented choice above the tree. */
  const picker = signal<MigrationSource[]>([]);
  const src = signal<MigrationSourceId>(opening() ?? "old-ade");
  const plan = signal<MigrationPlan | null>(null);
  const phase = signal<Phase>("loading");
  const why = signal("");
  /** The picked sessions' ids, and the folders picked on their own (a project with no worktree left). */
  const picked = signal<Set<string>>(new Set());
  const keep = signal<Set<string>>(new Set());

  const name = () => sources().find((s) => s.id === src())?.name ?? NAMES[src()] ?? src();
  const all = () => plan()?.folders ?? [];
  const ids = (f: PlannedFolder) => f.sessions.map((s) => s.id);
  const preview = () => {
    phase.set("loading");
    if (sources().find((s) => s.id === src())?.state === "format") return phase.set("format");
    migrationPreview(src()).then(
      (p) => {
        plan.set(p);
        if (p.state === "format") return phase.set("format");
        picked.set(new Set(p.folders.flatMap(ids)));
        keep.set(new Set(p.folders.filter((f) => f.name && !f.exists).map((f) => f.name!)));
        phase.set("ready");
      },
      (e) => {
        why.set(explain(e));
        phase.set("failed");
      },
    );
  };
  // The sources first: the first start picks among those that ask; one opened by name needs its state (a newer format).
  // A host without `migrationSources` (the app's own check opened this): the old ADE.
  migrationSources().then(
    (list) => {
      sources.set(list ?? []);
      if (!opening()) {
        const asking = sources().filter((s) => s.ask);
        if (asking.length) src.set(asking[0].id);
        if (asking.length > 1) picker.set(asking);
      }
      preview();
    },
    () => preview(),
  );
  loadLaunchers();

  const choose = (id: string) => {
    if (id === src() || phase() === "busy") return;
    src.set(id as MigrationSourceId);
    plan.set(null);
    preview();
  };
  const stateOf = (f: PlannedFolder): CheckState => {
    if (!f.sessions.length) return f.name && keep().has(f.name) ? "on" : "off";
    const n = f.sessions.filter((s) => picked().has(s.id)).length;
    return n === 0 ? "off" : n === f.sessions.length ? "on" : "some";
  };
  const setFolder = (f: PlannedFolder, on: boolean) => {
    const p = new Set(picked());
    for (const id of ids(f)) on ? p.add(id) : p.delete(id);
    picked.set(p);
    if (f.name) {
      const k = new Set(keep());
      on ? k.add(f.name) : k.delete(f.name);
      keep.set(k);
    }
  };
  const setSession = (id: string, on: boolean) => {
    const p = new Set(picked());
    on ? p.add(id) : p.delete(id);
    picked.set(p);
  };
  const nSessions = () => all().reduce((n, f) => n + f.sessions.filter((s) => picked().has(s.id)).length, 0);
  const nFolders = () => all().filter((f) => f.name && !f.exists && stateOf(f) !== "off").length;
  const total = () => all().reduce((n, f) => n + f.sessions.length, 0);
  const nothing = () => !all().length;

  const close = () => {
    if (phase() !== "busy") after();
  };
  const go = () => {
    if (phase() !== "ready" || nothing() || nSessions() + nFolders() === 0) return;
    phase.set("busy");
    const from = name();
    const folders = all().filter((f) => f.name && stateOf(f) !== "off").map((f) => f.name!);
    migrationImport(src(), all().flatMap(ids).filter((id) => picked().has(id)), folders).then(
      (a) => {
        phase.set("ready");
        // A workspace's split came as `[[tabs]]`: read them again, or the next tabs save writes over the new group.
        if (a.imported?.tabs) loadTabs();
        after();
        say(`✓ ${plural(a.imported?.sessions ?? 0, "session")} came from ${from}`);
      },
      (e) => {
        why.set(`Could not import: ${explain(e)}`);
        phase.set("failed");
      },
    );
  };
  // Records the no (`[migration] <id> = "skipped"`) for this source, or every one the first start offered.
  const never = () => {
    if (phase() === "busy") return;
    const ids = picker().length ? picker().map((s) => s.id) : [src()];
    Promise.all(ids.map((source) => migrationImport(source, [], [], true))).then(
      () => {
        after();
        say("Orrery won't ask again at start · Settings › Migrations imports at any time");
      },
      (e) => {
        why.set(`Could not record the no: ${explain(e)}`);
        phase.set("failed");
      },
    );
  };
  cleanup(keymap.bind({ enter: go }, { when: "notEditing" }));

  const launcher = (tool: string) => launchers().find((l) => l.id === tool);
  const title = (tool: string) => launcher(tool)?.title ?? tool;
  const icon = (tool: string) => {
    const l = launcher(tool);
    return l ? { glyph: l.glyph ?? tool.slice(0, 1).toUpperCase(), color: l.color ?? undefined } : { glyph: tool.slice(0, 1).toUpperCase() };
  };
  const shell = (s: PlannedSession) => !s.run;
  const what = (s: PlannedSession) =>
    s.note ?? (shell(s) ? (s.unrecorded ? "shell · no agent recorded" : "shell") : `${title(s.tool)} · ${(s.resumes ?? !!s.session) ? "continues its conversation" : "starts fresh"}`);
  const unrecorded = () => all().reduce((n, f) => n + f.sessions.filter((s) => s.unrecorded).length, 0);
  const mono = { fontFamily: ds.mono, fontSize: fs.badge, color: palette.d };
  const b = (n: number | string) => <Text style={{ fontWeight: "600", color: palette.ink }}>{String(n)}</Text>;

  const intro = () => {
    if (src() === "old-ade")
      return "Orrery ADE is on this computer. Each project becomes a folder of the same name; each of its worktrees a session in it, in that directory and branch, set to continue its agent's last conversation.";
    const at = plan()?.savedAt ? Date.parse(plan()!.savedAt!) : NaN;
    const saved = Number.isNaN(at) ? `${name()} saved its windows` : `${name()} last saved its windows ${ago(Math.max(0, (Date.now() - at) / 1000))}`;
    return `${saved}. Each workspace becomes a folder of the same name; each terminal a session in it, in its directory and branch, with the agent ${name()} recorded. Sessions arrive stopped: press ▶ to start one.`;
  };
  const behind = () => {
    const b = plan()?.behind?.length ? plan()!.behind!.join(", ") : BEHIND[src()];
    return `${b}. Nothing in ${name()} changes.`;
  };
  const format = () => {
    if (plan()?.problem) return plan()!.problem!;
    const s = sources().find((x) => x.id === src());
    const v = /\(version \d+\)/.exec(`${s?.hint ?? ""} ${s?.why ?? ""}`)?.[0];
    return `${name()} saved this in a newer format${v ? ` ${v}` : ""}: update Orrery, then Import… again. Nothing was imported; nothing in ${name()} changed.`;
  };

  const footer = () =>
    phase() === "format"
      ? [<View style={{ flexGrow: 1 }} />, <Button text="Not now" onPress={close} />, <Button text="Check for updates" kind="primary" onPress={() => openSettings("updates")} />]
      : [
          <Button text="Don't ask again" kind="ghost" disabled={phase() === "busy"} onPress={never} />,
          <View style={{ flexGrow: 1 }} />,
          <Button text="Not now" disabled={phase() === "busy"} onPress={close} />,
          <Button
            text={phase() === "busy" ? "Importing…" : `Import ${plural(nSessions(), "session")}`}
            kind="primary"
            disabled={phase() !== "ready" || nothing() || nSessions() + nFolders() === 0}
            onPress={go}
          />,
        ];

  return (
    <Modal title={picker().length ? "Coming from another app" : `Coming from ${name()}`} size="md" onClose={close} footer={footer()}>
      {phase() === "loading" ? <Muted>{`Looking for ${name()} on this computer…`}</Muted> : null}
      {phase() === "failed" ? (
        <View style={{ gap: 8 }}>
          <Notice kind="er" text={why()} />
          <View style={{ flexDirection: "row" }}>
            <Button text="Try again" onPress={preview} />
          </View>
        </View>
      ) : null}
      {phase() === "format" ? (
        <View style={{ gap: 8 }}>
          <Notice kind="er" text={format()} />
          <Muted style={{ fontSize: 12 }}>This Orrery reads version 1.</Muted>
        </View>
      ) : null}
      {(phase() === "ready" || phase() === "busy") && plan() && !plan()!.found ? (
        <Muted>{plan()!.problem ?? `${name()}'s data is not on this computer${plan()!.file ? ` (looked for ${plan()!.file})` : ""}: nothing to bring.`}</Muted>
      ) : null}
      {(phase() === "ready" || phase() === "busy") && plan()?.found ? (
        <View style={{ gap: 12 }}>
          <Text style={{ fontSize: 13, lineHeight: 19, color: palette.d2 }}>{intro()}</Text>
          {picker().length ? (
            <View style={{ flexDirection: "row" }}>
              <Seg label="Import from" text options={picker().map((s) => ({ value: s.id, label: s.name }))} value={src()} onChange={choose} />
            </View>
          ) : null}
          {unrecorded() ? (
            // Notice draws text only: Look again sits under it.
            <View style={{ gap: 6 }}>
              <Notice
                kind="at"
                text={`${plural(unrecorded(), "terminal")} ran an agent ${name()} did not record: they come as a shell in their directory. ${name()} records an agent's conversation only after cmux hooks setup: run it in ${name()}, use each agent once, then Look again.`}
              />
              <View style={{ flexDirection: "row" }}>
                <Button text="Look again" size="sm" onPress={preview} />
              </View>
            </View>
          ) : null}
          {/* .ss-migsum */}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 18, paddingVertical: 8, paddingHorizontal: 10, borderRadius: radius.sm, backgroundColor: palette.sel }}>
            <Text style={{ fontSize: 13, color: palette.d2 }}>
              {b(plan()!.projects)}
              {` ${UNITS[src()][0]} → `}
              {b(nFolders())}
              {" new folders"}
            </Text>
            <Text style={{ fontSize: 13, color: palette.d2 }}>
              {b(plan()!.worktrees)}
              {` ${UNITS[src()][1]} → `}
              {b(nSessions())}
              {" sessions"}
            </Text>
            {plan()!.agents.length ? <Text style={{ fontSize: 13, color: palette.d2 }}>{plan()!.agents.map(title).join(" · ")}</Text> : null}
          </View>
          {nothing() ? (
            <Notice kind="ok" text={`Everything from ${name()} is here already: nothing new to bring.`} />
          ) : (
            // .ss-miglist
            <View style={{ borderWidth: 1, borderColor: ds.hair, borderRadius: radius.sm, overflow: "hidden" }}>
              {all().map((f, i) => (
                <View>
                  {/* .ss-migp */}
                  <View style={{ height: 30, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, backgroundColor: palette.bar, borderTopWidth: i ? 1 : 0, borderColor: ds.hair }}>
                    <Check state={stateOf(f)} name={f.name ?? "home"} disabled={phase() === "busy"} onChange={(on) => setFolder(f, on)} />
                    <Icon name="folder" size={14} />
                    {f.group ? <Text style={{ ...mono, flexShrink: 0 }}>{`${f.group} /`}</Text> : null}
                    <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{f.name ?? "home"}</Text>
                    {f.name && f.exists ? <Badge text="adds to your folder" tint="d" /> : (f.panes ?? 1) > 1 ? <Badge text={`opens as a group of ${f.panes} panes`} tint="d" /> : null}
                    <View style={{ flexGrow: 1 }} />
                    <Text style={mono}>{plural(f.sessions.length, "session")}</Text>
                  </View>
                  {f.sessions.map((s) => (
                    // .ss-migw
                    <View style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 7, paddingLeft: 32, paddingRight: 10 }}>
                      <Check state={picked().has(s.id) ? "on" : "off"} name={s.name} disabled={phase() === "busy"} onChange={(on) => setSession(s.id, on)} />
                      {shell(s) ? <Icon name="terminal" size={14} /> : <LauncherIcon icon={icon(s.tool)} />}
                      <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: 200, fontSize: 13, color: palette.d2 }}>{s.name}</Text>
                      <Text style={{ ...mono, numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0 }}>{[s.dir, s.branch].filter(Boolean).join(" · ")}</Text>
                      <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: fs.badge, color: s.note ? palette.at : palette.d }}>{what(s)}</Text>
                    </View>
                  ))}
                </View>
              ))}
            </View>
          )}
          {plan()!.skipped.length ? (
            <View style={{ gap: 2 }}>
              <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d }}>{`Left behind (${plan()!.skipped.length})`}</Text>
              {plan()!.skipped.map((s) => (
                <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{`${s.name}: ${s.why}`}</Text>
              ))}
            </View>
          ) : null}
          <View style={{ gap: 4 }}>
            <Text style={{ fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d }}>WHAT STAYS BEHIND</Text>
            <Text style={{ fontSize: 12, lineHeight: 18, color: palette.d }}>{behind()}</Text>
          </View>
        </View>
      ) : null}
    </Modal>
  );
}
