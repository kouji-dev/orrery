// Coming from the old Orrery ADE (board: desktop `migration`): its projects become folders, its worktrees sessions
// with their agents. Asked once at the first start (the shared `checkMigration`); Settings and the palette open it too.
import { cleanup, signal, Text, View } from "nsh";
import { Button, Check, Icon, Modal, Muted, Notice, ds, keymap, palette, type CheckState } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { plural } from "app/migrate.js";
import { screen } from "app/state.js";
import { LauncherIcon, launchers, loadLaunchers } from "../bits.js";
import { migrationImport, migrationPreview, type MigrationPlan, type PlannedFolder } from "../sessions.js";
import { welcomeDue } from "./welcome.js";

/** Closed: Welcome when it is due (the first start asks this first, then welcomes), else nothing. */
const after = () => screen.set(welcomeDue() ? "welcome" : null);

type Phase = "loading" | "ready" | "busy" | "done" | "failed";

export function Migrate() {
  const plan = signal<MigrationPlan | null>(null);
  const phase = signal<Phase>("loading");
  const why = signal("");
  const result = signal("");
  /** The picked sessions' ids, and the folders picked on their own (a project with no worktree left). */
  const picked = signal<Set<string>>(new Set());
  const keep = signal<Set<string>>(new Set());

  const all = () => plan()?.folders ?? [];
  const ids = (f: PlannedFolder) => f.sessions.map((s) => s.id);
  const load = () => {
    phase.set("loading");
    migrationPreview().then(
      (p) => {
        plan.set(p);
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
  load();
  loadLaunchers();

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
  const nothing = () => !all().length;

  const close = () => {
    if (phase() !== "busy") after();
  };
  const go = () => {
    if (phase() !== "ready" || nothing()) return;
    phase.set("busy");
    const folders = all().filter((f) => f.name && stateOf(f) !== "off").map((f) => f.name!);
    migrationImport(all().flatMap(ids).filter((id) => picked().has(id)), folders).then(
      (a) => {
        result.set(`Imported ${plural(a.imported?.folders ?? 0, "folder")}, ${plural(a.imported?.sessions ?? 0, "session")}`);
        phase.set("done");
      },
      (e) => {
        why.set(`Could not import: ${explain(e)}`);
        phase.set("failed");
      },
    );
  };
  // Records the no (`[migration] old-ade = "skipped"`): the first start never asks again.
  const never = () => {
    if (phase() === "busy") return;
    call("migration", { op: "skip" }).then(
      after,
      (e) => {
        why.set(`Could not record the no: ${explain(e)}`);
        phase.set("failed");
      },
    );
  };
  cleanup(keymap.bind({ enter: () => (phase() === "done" ? close() : go()) }, { when: "notEditing" }));

  const title = (tool: string) => launchers().find((l) => l.id === tool)?.title ?? tool;
  const icon = (tool: string) => {
    const l = launchers().find((x) => x.id === tool);
    return l ? { glyph: l.glyph ?? tool.slice(0, 1).toUpperCase(), color: l.color ?? undefined } : { glyph: tool.slice(0, 1).toUpperCase() };
  };
  const mono = { fontFamily: ds.mono, fontSize: 11.5, color: palette.d };

  const footer = () =>
    phase() === "done"
      ? [<View style={{ flexGrow: 1 }} />, <Button text="Close" kind="primary" onPress={close} />]
      : [
          <Text style={{ flexGrow: 1, flexShrink: 1, fontSize: 12, color: palette.d }}>Nothing in Orrery ADE changes.</Text>,
          <Button text="Don't ask again" kind="ghost" disabled={phase() === "busy"} onPress={never} />,
          <Button text="Not now" disabled={phase() === "busy"} onPress={close} />,
          <Button text={phase() === "busy" ? "Importing…" : "Import"} kind="primary" disabled={phase() !== "ready" || nothing() || nSessions() + nFolders() === 0} onPress={go} />,
        ];

  return (
    <Modal title="Bring your projects from Orrery ADE" width={600} onClose={close} footer={footer()}>
      {phase() === "loading" ? <Muted>Looking for Orrery ADE on this computer…</Muted> : null}
      {phase() === "failed" ? (
        <View style={{ gap: 8 }}>
          <Notice kind="er" text={why()} />
          <View style={{ flexDirection: "row" }}>
            <Button text="Try again" onPress={load} />
          </View>
        </View>
      ) : null}
      {phase() === "done" ? (
        <View style={{ gap: 8 }}>
          <Notice kind="ok" text={result()} />
          <Muted>They are stopped: press one in the rail to start it. Continue picks up its agent's last conversation.</Muted>
        </View>
      ) : null}
      {(phase() === "ready" || phase() === "busy") && plan() && !plan()!.found ? (
        <Muted>{`Orrery ADE's data is not on this computer${plan()!.file ? ` (looked for ${plan()!.file})` : ""}: nothing to bring.`}</Muted>
      ) : null}
      {(phase() === "ready" || phase() === "busy") && plan()?.found ? (
        <View style={{ gap: 12 }}>
          <Text style={{ fontSize: 13, color: palette.d2 }}>
            Orrery ADE is on this computer. Each project becomes a folder of the same name; each of its worktrees a session in it, in that directory and branch, set to continue its agent's last conversation. Nothing starts until you press it.
          </Text>
          {/* .ss-migsum */}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 18, paddingVertical: 8, paddingHorizontal: 10, borderRadius: 6, backgroundColor: palette.sel }}>
            <Text style={{ fontSize: 13, color: palette.d2 }}>
              <Text style={{ fontWeight: "600", color: palette.ink }}>{String(plan()!.projects)}</Text>
              {" projects → "}
              <Text style={{ fontWeight: "600", color: palette.ink }}>{String(nFolders())}</Text>
              {" new folders"}
            </Text>
            <Text style={{ fontSize: 13, color: palette.d2 }}>
              <Text style={{ fontWeight: "600", color: palette.ink }}>{String(plan()!.worktrees)}</Text>
              {" worktrees → "}
              <Text style={{ fontWeight: "600", color: palette.ink }}>{String(nSessions())}</Text>
              {" sessions"}
            </Text>
            {plan()!.agents.length ? <Text style={{ fontSize: 13, color: palette.d2 }}>{plan()!.agents.map(title).join(" · ")}</Text> : null}
          </View>
          {nothing() ? (
            <Notice kind="ok" text="Everything from Orrery ADE is here already: nothing new to bring." />
          ) : (
            // .ss-miglist
            <View style={{ borderWidth: 1, borderColor: ds.hair, borderRadius: 6, overflow: "hidden" }}>
              {all().map((f, i) => (
                <View>
                  {/* .ss-migp */}
                  <View style={{ height: 30, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 10, backgroundColor: palette.bar, borderTopWidth: i ? 1 : 0, borderColor: ds.hair }}>
                    <Check state={stateOf(f)} name={f.name ?? "No folder"} disabled={phase() === "busy"} onChange={(on) => setFolder(f, on)} />
                    <Icon name="folder" size={14} />
                    <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{f.name ?? "No folder"}</Text>
                    {f.name && f.exists ? <Text style={{ fontSize: 12, color: palette.d }}>there already</Text> : null}
                    <View style={{ flexGrow: 1 }} />
                    <Text style={mono}>{`${plural(f.sessions.length, "worktree")} → ${plural(f.sessions.filter((s) => picked().has(s.id)).length, "session")}`}</Text>
                  </View>
                  {f.sessions.map((s) => (
                    // .ss-migw
                    <View style={{ height: 26, flexDirection: "row", alignItems: "center", gap: 7, paddingLeft: 10, paddingRight: 10 }}>
                      <Check state={picked().has(s.id) ? "on" : "off"} name={s.name} disabled={phase() === "busy"} onChange={(on) => setSession(s.id, on)} />
                      <LauncherIcon icon={icon(s.tool)} />
                      <Text style={{ numberOfLines: 1, flexShrink: 0, maxWidth: 200, fontSize: 13, color: palette.d2 }}>{s.name}</Text>
                      <Text style={{ ...mono, numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0 }}>{s.branch ?? s.dir ?? ""}</Text>
                      <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 11.5, color: s.note ? palette.at : palette.d }}>{s.note ?? (s.session ? "continue" : "new conversation")}</Text>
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
        </View>
      ) : null}
    </Modal>
  );
}
