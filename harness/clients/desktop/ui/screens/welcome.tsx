// Welcome: the first run's screen, before New agent. What Orrery is, the agent CLIs found here, and the starter
// views offered by name, each installed only when the person ticks it and allows it (the consent Add-ons asks), and,
// when it is still open, the first start's question about Orrery's skill (`skills.tsx`), so it is one screen.
import { signal, Text, View } from "nsh";
import { AgentIcon, Badge, Button, Check, Chip, Loading, Modal, Muted, Notice, ds, palette, radius } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { AGENT, WORKSPACE, asksLines, loadExtensions, type Row } from "app/extensions.js";
import { type Launcher } from "app/panels.js";
import { say, screen } from "app/state.js";
import { InstallSteps, installing, stepLabel } from "./addons.js";
import { Grants } from "./addons-run.js";
import { offeredRows } from "./welcome-offer.js";
import { answerSkill, skillDue, skills } from "../skills.js";

/** The starter views, in the order offered. */
const STARTERS = ["files", "changes", "search", "review", "worktrees", "git-graph", "pull-requests", "backlog"];
const NAMES: Record<string, string> = { files: "Files", changes: "Changes", search: "Search", review: "Review", worktrees: "Worktrees", "git-graph": "Git graph", "pull-requests": "Pull requests", backlog: "Backlog" };

/** Whether the first run's Welcome is due: null while asking. */
export const welcomeDue = signal<boolean | null>(null);

/**
 * Due when `[welcome] seen` is not true, no saved agent exists and the node holds no agent (the caller shows it in
 * place of the first run's Start, which the shell opens only then).
 */
export function checkWelcome() {
  // Seen or skipped in this run: asked no more, whatever the file says by the time the host answers.
  if (seenNow) return;
  Promise.all([call<any>("about").catch(() => null), call<{ savedAgents?: unknown[] }>("saved").catch(() => null)]).then(([about, saved]) =>
    welcomeDue.set(!seenNow && about?.welcome?.seen !== true && !(saved?.savedAgents ?? []).length),
  );
}

/** Seen: `[welcome] seen = true`; a host that does not take the key yet keeps the answer for this run only. */
let seenNow = false;
function markSeen() {
  seenNow = true;
  welcomeDue.set(false);
  call("setting", { key: ["welcome", "seen"], value: "true" }).catch(() => undefined);
}

type Status = { state: "working" } | { state: "done" } | { state: "failed"; why: string };

export function Welcome() {
  const launchers = signal<Launcher[] | null>(null);
  const lookFailed = signal<string | null>(null);
  call<Launcher[]>("launchers").then((l) => launchers.set(l ?? []), (e) => lookFailed.set(explain(e)));
  const rows = signal<Row[] | null>(null);
  const failed = signal<string | null>(null);
  const load = () => loadExtensions(rows, failed);
  load();
  const picked = signal<string[]>([]);
  const status = signal<Record<string, Status>>({});
  const consent = signal(false);
  const busy = () => Object.values(status()).some((s) => s.state === "working");

  /** A starter's row from the list (or what is installed); when the list is out of reach, its name alone. */
  const starters = () => STARTERS.map((id) => ({ id, row: (rows() ?? []).find((r) => r.id === id) }));
  const chosen = () => starters().filter((s) => picked().includes(s.id) && s.row && !s.row.installed);
  const toggle = (id: string, on: boolean) => picked.update((l) => (on ? [...l, id] : l.filter((x) => x !== id)));

  // Limits: none to offer, or the host's reply has no list: the section is not drawn (Views to add says why when the list is out of reach).
  // Limits: a view listed under Views to add is shown there only; one install that fails keeps its error on its row and Continue still goes on.
  // Limits: read once when Welcome opens; at 40 columns the title and description cut to one and two lines, the consent lines wrap.
  const offered = signal<Row[]>([]);
  call<any>("extensions").then((reply) => offered.set(offeredRows(reply, STARTERS)), () => offered.set([]));
  /** Every ticked row, both sections: one consent asks for them all, then each installs in turn. */
  const pickedRows = (): Row[] => [...chosen().map((s) => s.row!), ...offered().filter((r) => picked().includes(r.id))];

  // Orrery's skill (decision 0189 §6), asked here rather than in a dialog after Welcome (UX A29): the same choices and
  // keys. Start an agent answers it; Skip and × are its Not now.
  const skillPick = signal<"all" | "some" | "off">("all");
  const skillTicked = signal<string[]>((skills()?.agents ?? []).map((a) => a.id));
  const skillAgents = () => skills()?.agents ?? [];
  const finish = (start = false) => {
    if (busy()) return;
    if (skillDue()) answerSkill(!start || skillPick() === "off" || (skillPick() === "some" && !skillTicked().length) ? "off" : skillPick() === "some" ? skillTicked() : undefined);
    markSeen();
    screen.set("start");
  };
  // `[feedback] errors` (decision 0182: on unless set false), as Settings › About writes it: a failed write puts the tick back.
  const reports = signal(true);
  call<any>("about").then((a) => reports.set(a?.feedback?.errors ?? true), () => undefined);
  const tickReports = (on: boolean) => {
    reports.set(on);
    call("setting", { key: ["feedback", "errors"], value: String(on) }).catch((e) => (reports.set(!on), say(`✗ Error reports: ${explain(e)}. Change it in Settings › About.`)));
  };
  const tickSkill =(id: string, on: boolean) => skillTicked.set(on ? [...skillTicked().filter((t) => t !== id), id] : skillTicked().filter((t) => t !== id));
  // One after the other, as Add-ons installs: a failure is said on its own line and the rest go on.
  const install = async () => {
    consent.set(false);
    const list = pickedRows();
    for (const { id } of list) {
      status.update((s) => ({ ...s, [id]: { state: "working" } }));
      try {
        await installing(id);
        status.update((s) => ({ ...s, [id]: { state: "done" } }));
      } catch (e) {
        status.update((s) => ({ ...s, [id]: { state: "failed", why: `${explain(e)}. Tick it to try again, or install it later from Add-ons.` } }));
      }
    }
    picked.set(picked().filter((id) => status()[id]?.state === "failed"));
    const ok = list.filter(({ id }) => status()[id]?.state === "done").length;
    if (ok) say(`✓ ${ok} view${ok === 1 ? "" : "s"} installed.`);
    load();
  };

  const found = () => (launchers() ?? []).filter((l) => l.found);
  const missing = () => (launchers() ?? []).filter((l) => !l.found);
  const label = (t: string) => <Text style={{ fontSize: 12, fontWeight: "500", color: palette.d }}>{t}</Text>;

  return (
    <>
      <Modal
        title="Welcome to Orrery"
        size="md"
        onClose={() => (consent() ? undefined : finish())}
        footer={[
          <Button text="Skip" kind="ghost" disabled={busy()} onPress={() => finish()} />,
          <Button text={busy() ? "Installing…" : pickedRows().length ? `Install selected (${pickedRows().length})` : "Install selected"} disabled={busy() || !pickedRows().length} onPress={() => consent.set(true)} />,
          <Button text="Start an agent" kind="primary" disabled={busy()} onPress={() => finish(true)} />,
        ]}
      >
        <View style={{ gap: 2 }}>
          <Text style={{ color: palette.ink }}>Orrery runs your agent CLIs in tabs, on this computer or another one.</Text>
          <Muted>Views beside them show files, changes, a diff and more: each is an extension you choose.</Muted>
        </View>

        <View style={{ gap: 6 }}>
          {label("Agent CLIs on this computer")}
          {lookFailed() ? <Notice kind="er" text={`Could not look for agent CLIs: ${lookFailed()}. New agent looks again.`} /> : null}
          {launchers() === null && !lookFailed() ? <Muted>Looking for agent CLIs…</Muted> : null}
          {launchers() !== null && !found().length ? <Notice kind="at" text="No agent CLI found on this computer. Install one below, or run any command from New agent." /> : null}
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 6 }}>
            <Each of={found()}>
              {(l: () => Launcher) => (
                <View style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 6, paddingHorizontal: 9, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar }}>
                  <AgentIcon brand={l().id} label={l().title} glyph={l().glyph ?? l().title.slice(0, 1).toUpperCase()} color={l().color ?? undefined} size={16} />
                  <Text style={{ numberOfLines: 1, fontSize: 13, color: palette.ink }}>{l().title}</Text>
                  <Text style={{ fontSize: 12, color: palette.ok }}>✓</Text>
                </View>
              )}
            </Each>
          </View>
          <Each of={missing()}>
            {(l: () => Launcher) => (
              <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>
                <Text style={{ color: palette.d2 }}>{l().title}</Text>
                {`  not installed${l().install ? ` · ${l().install}` : ""}`}
              </Text>
            )}
          </Each>
        </View>

        {skillDue() ? (
          <View style={{ gap: 2 }}>
            {label("Orrery's skill for your agents")}
            <Muted style={{ fontSize: 12, marginBottom: 4 }}>So your agents can use Orrery's commands. Nothing else is changed.</Muted>
            <Check checked={skillPick() === "all"} label={`All agents found (${skillAgents().length})`} onChange={() => skillPick.set("all")} />
            <Check
              checked={skillPick() === "some"}
              label="Only the ones I tick"
              onChange={() => {
                // Every agent ticked at first, as the dialog does (the list may have come after Welcome opened).
                if (!skillTicked().length) skillTicked.set(skillAgents().map((x) => x.id));
                skillPick.set("some");
              }}
            />
            {skillPick() === "some"
              ? skillAgents().map((a) => (
                  <View style={{ paddingLeft: 30 }}>
                    <Check checked={skillTicked().includes(a.id)} label={a.title} onChange={(on) => tickSkill(a.id, on)} />
                  </View>
                ))
              : null}
            <Check checked={skillPick() === "off"} label="Not now" onChange={() => skillPick.set("off")} />
          </View>
        ) : null}

        <View style={{ gap: 2 }}>
          <Check checked={reports()} label="Send error reports" onChange={tickReports} />
          <Muted style={{ fontSize: 12, paddingLeft: 30 }}>Orrery's own warnings and errors, with its version and your system. Keys, tokens and your home folder are masked first.</Muted>
        </View>

        <View style={{ gap: 6 }}>
          {label("Views to add")}
          {failed() ? <Notice kind="er" text={`Could not reach the extensions list: ${failed()}. Skip, and add views later from Add-ons.`} /> : null}
          {rows() === null && !failed() ? <Loading text="Loading the list…" /> : null}
          <View style={{ borderWidth: 1, borderColor: ds.hair, borderRadius: 8 }}>
            <Each of={starters()}>
              {(s: () => { id: string; row?: Row }, i: () => number) => {
                const st = () => status()[s().id];
                const done = () => !!s().row?.installed || st()?.state === "done";
                return (
                  <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 10, paddingHorizontal: 12, paddingVertical: 8, borderTopWidth: i() ? 1 : 0, borderColor: ds.hair }}>
                    <View style={{ paddingTop: 1 }}>
                      <Check checked={done() || picked().includes(s().id)} disabled={done() || !s().row || busy()} onChange={(on) => toggle(s().id, on)} />
                    </View>
                    <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
                      <Text style={{ numberOfLines: 1, fontWeight: "600", color: palette.ink }}>{s().row?.title || NAMES[s().id]}</Text>
                      <Text style={{ numberOfLines: 2, fontSize: 12, color: palette.d }}>{s().row?.description || (rows() === null && !failed() ? "…" : "Not in the list right now.")}</Text>
                      {st()?.state === "working" ? <InstallSteps id={s().id} /> : null}
                      {st()?.state === "failed" ? <Text style={{ numberOfLines: 3, fontSize: 12, color: palette.er }}>{`✗ ${(st() as { why: string }).why}`}</Text> : null}
                    </View>
                    {st()?.state === "working" ? <Muted style={{ fontSize: 12 }}>{`⠋ ${stepLabel(s().id)}`}</Muted> : done() ? <Badge text="✓ installed" tint="ok" /> : null}
                  </View>
                );
              }}
            </Each>
          </View>
        </View>

        {offered().length ? (
          <View style={{ gap: 6 }}>
            {label("Views that need your OK")}
            <View style={{ borderWidth: 1, borderColor: ds.hair, borderRadius: 8 }}>
              <Each of={offered()}>
                {(o: () => Row, i: () => number) => {
                  const st = () => status()[o().id];
                  const done = () => st()?.state === "done";
                  return (
                    <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 10, paddingHorizontal: 12, paddingVertical: 8, borderTopWidth: i() ? 1 : 0, borderColor: ds.hair }}>
                      <View style={{ paddingTop: 1 }}>
                        <Check checked={done() || picked().includes(o().id)} disabled={done() || busy()} onChange={(on) => toggle(o().id, on)} />
                      </View>
                      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
                        <Text style={{ numberOfLines: 1, fontWeight: "600", color: palette.ink }}>{`${o().title} ${o().version}`}</Text>
                        <Text style={{ numberOfLines: 2, fontSize: 12, color: palette.d }}>{o().description}</Text>
                        <Grants r={o()} />
                        {st()?.state === "working" ? <InstallSteps id={o().id} /> : null}
                        {st()?.state === "failed" ? <Text style={{ numberOfLines: 3, fontSize: 12, color: palette.er }}>{`✗ ${(st() as { why: string }).why}`}</Text> : null}
                      </View>
                      {st()?.state === "working" ? <Muted style={{ fontSize: 12 }}>{`⠋ ${stepLabel(o().id)}`}</Muted> : done() ? <Badge text="✓ installed" tint="ok" /> : null}
                    </View>
                  );
                }}
              </Each>
            </View>
          </View>
        ) : null}
      </Modal>
      {consent() ? <Consent rows={pickedRows()} cancel={() => consent.set(false)} allow={install} /> : null}
    </>
  );
}

/** Add-ons' consent for the views ticked: each one's groups and every line of its `[requires]`, asked once for all. */
function Consent(p: { rows: Row[]; cancel: () => void; allow: () => void }) {
  return (
    <Modal
      title={p.rows.length === 1 ? `Install ${p.rows[0].title} ${p.rows[0].version}` : `Install ${p.rows.length} views`}
      size="md"
      onClose={p.cancel}
      footer={[<Button text="Cancel" onPress={p.cancel} />, <Button text="Allow and install" kind="primary" onPress={p.allow} />]}
    >
      {p.rows.map((r) => {
        const lines = asksLines(r.requires);
        return (
          <View style={{ gap: 6 }}>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
              <Text style={{ fontWeight: "600", color: palette.ink }}>{`${r.title} ${r.version}`}</Text>
              {r.workspace ? <Chip text="Workspace" on /> : null}
              {r.agent ? <Chip text="Orrery agent" on /> : null}
            </View>
            {r.workspace ? <Muted style={{ fontSize: 12 }}>{WORKSPACE}</Muted> : null}
            {r.agent ? <Muted style={{ fontSize: 12 }}>{AGENT}</Muted> : null}
            {lines.length ? (
              lines.map(([verb, what]) => (
                <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
                  <Badge text={verb} tint="at" panel />
                  <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{what}</Text>
                </View>
              ))
            ) : (
              <Muted style={{ fontSize: 12 }}>what its orrery.toml asks for, listed again by the install</Muted>
            )}
          </View>
        );
      })}
      <Muted>Each can use only what it asks for here.</Muted>
    </Modal>
  );
}
