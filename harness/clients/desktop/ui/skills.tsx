// Orrery's skill in the agent CLIs (decision 0189; boards `design/desktop/desktop.dc.html#skill-first-start` and
// `#settings-skill-agents`). The host writes (`orrery.skills`, `src/skills.rs`); this draws the first-start dialog and
// Settings › Skill's rows, and keeps what the host last said.
//
// The first start asks only when `skills.install` is unset and an agent is found. Install writes at once; Not now, Esc
// and × install nothing and write `skills.install = "off"`, so the next start does not ask. When Welcome shows, it asks
// the same question in its own screen (`answerSkill`) and this dialog does not follow it. The kit has no radio:
// each option is a Check, its mark filled when picked (still read without colour).
import { cleanup, signal, Text, View } from "nsh";
import { Button, Check, Modal, Muted, ds, palette, fs } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { say, screen } from "app/state.js";
import { escCloses } from "./bits.js";
import { overlay } from "./shell.js";

export type SkillState = "not-installed" | "installed" | "update-available" | "changed" | "damaged";
/** One agent found, as the host lists it. */
export interface SkillAgent {
  id: string;
  /** With its account's name, when the row is an account's. */
  title: string;
  /** The account whose folder this is; none: the usual one. */
  account?: string;
  state: SkillState;
  /** Where the skill goes, `~`-relative. */
  place?: string | null;
  /** What is wrong and the fix, when `damaged`. */
  problem?: string | null;
}
/** `orrery.skills`'s answer to every op. */
export interface Skills {
  key: "all" | "off" | string[] | null;
  keyError?: string | null;
  agents: SkillAgent[];
  failed: { id: string; title: string; why: string }[];
  kept: string[];
}

/** What the host last said (Settings reads it; the dialog lists its agents). */
export const skills = signal<Skills | null>(null);
/** Each agent once, for the first start's question: its accounts go with it. */
export const skillAgents = () => (skills()?.agents ?? []).filter((a) => !a.account);

/** Runs `op` (`status`, `install`, `update`, `remove`, `off`) for `ids` (none: every agent found), in the folder of `account` alone (null: the usual one) when it is given; what failed or was kept is said. */
export function skillsOp(op: string, ids?: string[], account?: string | null): Promise<Skills | null> {
  return call<Skills>("skills", { op, ...(ids ? { ids } : {}), ...(account !== undefined ? { account } : {}) }).then((s) => {
    if (!s) return null;
    skills.set(s);
    for (const f of s.failed ?? []) say(`✗ ${f.title}: ${f.why}`);
    for (const k of s.kept ?? []) say(`! ${k}`);
    if (s.keyError) say(`✗ skills.install: ${s.keyError}`);
    return s;
  });
}

const due = signal(false);
let checked = false;
/** Once a run: the dialog is due when nobody was asked yet and an agent is here. A host with no `orrery.skills` asks nothing. */
function checkFirstStart() {
  if (checked) return;
  checked = true;
  call<Skills>("skills", { op: "status" }).then(
    (s) => {
      if (!s) return;
      skills.set(s);
      due.set(s.key == null && !s.keyError && s.agents.length > 0);
    },
    () => undefined,
  );
}

/** Whether the first start's question is still open: Welcome asks it in its own screen (UX A29). */
export const skillDue = () => due();
/**
 * Welcome's answer to the same question, the same keys written: `off` is Not now (`skills.install = "off"`); else the
 * skill is installed for `ids` (none: every agent found). The dialog is not shown after it.
 */
export function answerSkill(ids: "off" | string[] | undefined): void {
  due.set(false);
  if (ids === "off") return void skillsOp("off").then(undefined, (e) => say(`✗ Not saved (${explain(e)}): Orrery asks again at the next start.`));
  void skillsOp("install", ids).then(
    (s) => {
      const done = (s?.agents ?? []).filter((a) => a.state === "installed").map((a) => a.title);
      if (!s?.failed.length && done.length) say(`✓ Orrery's skill installed for ${done.join(", ")}`);
    },
    (e) => say(`✗ Not installed: ${explain(e)}. Settings › Skill installs it at any time.`),
  );
}

/** Mounted once by the shell: the first-start dialog, while no screen is open. */
export function SkillsFirstStart() {
  checkFirstStart();
  return <>{due() && !screen() ? <FirstStart /> : null}</>;
}

/** The field label over the options (`.o-set-row__label`). */
const Label = (p: { text: string }) => <Text style={{ fontWeight: "500", color: palette.ink, marginBottom: 6 }}>{p.text}</Text>;

function FirstStart() {
  cleanup(overlay());
  const found = skillAgents;
  const some = signal(false);
  const ticked = signal<string[]>(found().map((a) => a.id));
  const busy = signal(false);
  let closed = false;
  const notNow = () => {
    if (busy() || closed) return;
    closed = true;
    due.set(false);
    skillsOp("off").then(undefined, (e) => say(`✗ Not saved (${explain(e)}): Orrery asks again at the next start.`));
  };
  cleanup(escCloses(notNow));
  const install = () => {
    if (busy() || (some() && !ticked().length)) return;
    busy.set(true);
    skillsOp("install", some() ? ticked() : undefined).then(
      (s) => {
        closed = true;
        due.set(false);
        const done = (s?.agents ?? []).filter((a) => a.state === "installed").map((a) => a.title);
        if (!s?.failed.length && done.length) say(`✓ Orrery's skill installed for ${done.join(", ")}`);
      },
      (e) => {
        busy.set(false);
        say(`✗ Not installed: ${explain(e)}. Settings › Skill installs it at any time.`);
      },
    );
  };
  const tick = (id: string, on: boolean) => ticked.set(on ? [...ticked().filter((t) => t !== id), id] : ticked().filter((t) => t !== id));
  const label = () => (busy() ? "Installing…" : some() ? `Install for ${ticked().length}` : "Install");
  return (
    <Modal
      title="Install Orrery's skill"
      size="sm"
      onClose={notNow}
      footer={
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Button text="Not now" kind="ghost" disabled={busy()} onPress={notNow} />
          <Button text={label()} kind="primary" disabled={busy() || (some() && !ticked().length)} onPress={install} />
        </View>
      }
    >
      <View style={{ gap: 2 }}>
        <Label text="Install it for" />
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Check checked={!some()} label="All agents found" onChange={() => some.set(false)} />
          <Muted style={{ fontSize: 12, fontFamily: ds.mono }}>{String(found().length)}</Muted>
        </View>
        <Check checked={some()} label="Only the ones I tick" onChange={() => some.set(true)} />
        {some()
          ? found().map((a) => (
              <View style={{ paddingLeft: 30 }}>
                <Check checked={ticked().includes(a.id)} label={a.title} onChange={(on) => tick(a.id, on)} />
              </View>
            ))
          : null}
      </View>
    </Modal>
  );
}

const WORD: Record<SkillState, string> = {
  "not-installed": "Not installed",
  installed: "Installed",
  "update-available": "Update available",
  changed: "Changed by you, kept",
  damaged: "Markers damaged",
};
/** The row's state: a dot and its word (`.p64-st`); the dot filled when something is there, so it reads without colour. */
export function SkillStatus(p: { state: SkillState }) {
  const tint = () => (p.state === "installed" ? palette.ok : p.state === "update-available" || p.state === "changed" ? palette.at : p.state === "damaged" ? palette.er : undefined);
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 6, minWidth: 128 }}>
      <View style={{ width: 8, height: 8, borderRadius: 4, borderWidth: 1.5, borderColor: tint() ?? palette.dd, backgroundColor: tint() ?? "transparent" }} />
      <Text style={{ fontSize: fs.meta, color: palette.d2 }}>{WORD[p.state]}</Text>
    </View>
  );
}

/** A row's hint: where it goes, and for a changed or damaged one what is wrong and the fix. */
export function skillHint(a: SkillAgent): string {
  if (a.state === "damaged") return a.problem ?? "Its instructions file's Orrery markers are damaged: fix them, then try again.";
  if (a.state === "changed") return `${a.place ?? ""}: you changed the skill, so Orrery keeps it. Delete it, then Install, for Orrery's text.`;
  return a.place ?? "";
}
