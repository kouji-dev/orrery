// Settings › Your agent (decision 0213): what the page and the first yes say about `orrery.ask.status`
// (`app/src/agent_ask.rs`), and the keys a press writes. No nsh here, so node tests it as it is.

export type TierId = "simple" | "intelligent";
export interface Tier {
  agent?: string;
  model?: string;
  effort?: string;
}
/** A launcher of the person's or of Orrery's own extensions. */
export interface Agent {
  id: string;
  title: string;
  canAsk: boolean;
  /** Why it cannot be asked. */
  why?: string;
  /** Left out on one that cannot be asked. */
  installed?: boolean;
  /** Is it signed in; `silent`: it did not answer. Left out: not asked. */
  ready?: "yes" | "no" | "silent";
  /** The company its text goes to. */
  sendsTo?: string;
  /** The variable that sends the text elsewhere, or the one whose key pays: one of them at most. */
  setBy?: string;
  key?: string;
  /** What starts it in a terminal. */
  command?: string;
  install?: string | null;
  /** False: a third party's, whose word on tools nobody checked. */
  checked?: boolean;
  models?: string[];
  efforts?: string[];
  /** What it proposes for each kind of work. */
  tiers?: Partial<Record<TierId, Tier>>;
}
export interface Status {
  /** False until an agent is named: the yes. */
  on: boolean;
  agent?: string | null;
  lines?: string;
  tiers?: Partial<Record<TierId, Tier>>;
  problems?: Partial<Record<TierId, string>>;
  candidates: Agent[];
  paused?: { until: string; said: string };
  trouble?: string;
}
export type Write = [key: string[], value: string];

const TABLE = ["new-session", "ask"];
export const TIERS: { id: TierId; label: string }[] = [
  { id: "simple", label: "Simple work" },
  { id: "intelligent", label: "Hard work" },
];
export const WHEN = [
  { value: "finish", label: "When an agent finishes or asks" },
  { value: "start", label: "When a session starts" },
  { value: "never", label: "Only when I ask" },
];

/** Who writes the lines: the agent of simple work, else the one everything uses. */
export const answering = (s: Status): string | undefined => s.tiers?.simple?.agent ?? s.agent ?? undefined;
/** Whom the status box speaks of: only hard work has an agent, and it stands for the switch, which is on. */
const boxed = (s: Status) => answering(s) ?? s.tiers?.intelligent?.agent;
export const askable = (s: Status) => s.candidates.filter((c) => c.canAsk);
/** Those a person can pick: a missing one is offered nowhere. */
export const pickable = (s: Status) => askable(s).filter((c) => c.installed !== false);

/** Whose account the text goes on, and to whom. */
export function goes(c: Agent): string {
  if (c.setBy) return `Text goes to the service set by ${c.setBy}.`;
  const to = c.sendsTo ?? `where ${c.title} sends it`;
  return c.key ? `Text goes to ${to}, on the API key in ${c.key}. The key is billed, not your plan.` : `Text goes to ${to}, on your own sign-in.`;
}

export interface Now {
  kind: "trouble" | "none" | "off" | "gone" | "checking" | "silent" | "out" | "paused" | "ready";
  /** The lead, in the ink; then the rest of the line. */
  lead?: string;
  text: string;
  small: string;
  /** A line to copy into a terminal. */
  command?: string;
}
/** The status box. `fileTrouble`: the footer's line, while config-ade.toml does not read. */
export function now(s: Status, fileTrouble: string | null): Now {
  if (fileTrouble) return { kind: "trouble", text: fileTrouble, small: "Nothing here can change until the file reads." };
  if (s.trouble) return { kind: "trouble", text: s.trouble, small: "Fix that line of config-ade.toml, or remove it: until then nothing here can change." };
  if (!pickable(s).length) return { kind: "none", lead: "No agent can answer yet.", text: "", small: "Descriptions of folders and sessions stay off." };
  const id = boxed(s);
  if (!s.on || !id) return { kind: "off", text: "Nothing is asked.", small: "" };
  const c = s.candidates.find((a) => a.id === id);
  if (!c || !c.canAsk || c.installed === false)
    return { kind: "gone", lead: `${c?.title ?? id} cannot answer.`, text: c?.installed === false ? "It is not on this computer." : (c?.why ?? "No extension here starts it."), small: "Nothing is asked, and never another agent in its place. To pick one, turn this off and on again." };
  if (s.paused) return { kind: "paused", lead: "Stopped asking after 3 failures.", text: `It said: ${s.paused.said}`, small: `Orrery asks again at ${s.paused.until.slice(11, 16)}. ${goes(c)}` };
  if (!c.ready) return { kind: "checking", lead: c.title, text: "· Checking…", small: goes(c) };
  if (c.ready === "silent") return { kind: "silent", lead: c.title, text: "did not answer when asked if it is signed in.", small: `Orrery asks again the next time this page opens. ${goes(c)}` };
  if (c.ready === "no") return { kind: "out", lead: `${c.title} is signed out.`, text: "Start it in a terminal and sign in:", small: `Until then nothing is asked. ${goes(c)}`, command: c.command ?? c.id };
  return { kind: "ready", lead: c.title, text: "· signed in", small: goes(c) };
}

/** The agent the status box says cannot answer: it is said nowhere else. */
const saidGone = (s: Status) => (now(s, null).kind === "gone" ? boxed(s) : undefined);
/** Why a kind of work has no answer. */
export const problemOf = (s: Status, id: TierId): string | undefined => (saidGone(s) && (s.tiers?.[id]?.agent ?? s.agent) === saidGone(s) ? undefined : s.problems?.[id]);

/** `Codex, Gemini CLI and Cursor cannot answer without tools yet.`; null: every agent can. */
export function cannot(s: Status): string | null {
  const names = s.candidates.filter((c) => !c.canAsk && c.id !== saidGone(s)).map((c) => c.title);
  if (!names.length) return null;
  const last = names.pop()!;
  return `${names.length ? `${names.join(", ")} and ` : ""}${last} cannot answer without tools yet.`;
}

/** A tier's three choices: what is picked, and what each list offers. `""` is the key left out. */
export function choices(s: Status, id: TierId) {
  const tier = s.tiers?.[id] ?? {};
  const agent = tier.agent ?? s.agent ?? "";
  const c = s.candidates.find((a) => a.id === agent);
  const agents = pickable(s).map((a) => ({ value: a.id, label: a.title }));
  const list = (k: "model" | "effort", known: string[] = []) => {
    const proposed = c?.tiers?.[id]?.[k];
    const own = tier[k];
    const opts = [{ value: "", label: proposed ? `default (${proposed})` : "default" }, ...known.map((v) => ({ value: v, label: v }))];
    return own && !known.includes(own) ? [...opts, { value: own, label: `${own} (not here)` }] : opts;
  };
  return {
    agent: { value: agent, options: agent && !agents.some((a) => a.value === agent) ? [...agents, { value: agent, label: `${c?.title ?? agent} (not here)` }] : agent ? agents : [{ value: "", label: "none yet" }, ...agents] },
    model: { value: tier.model ?? "", options: list("model", c?.models) },
    effort: { value: tier.effort ?? "", options: list("effort", c?.efforts) },
  };
}

/** A tier's agent: the one everything uses is the key left out. Another agent knows other models, so those go first. */
export const tierAgent = (s: Status, id: TierId, agent: string): Write[] => [
  ...(["model", "effort"] as const).filter((k) => s.tiers?.[id]?.[k]).map((k): Write => [[...TABLE, id, k], ""]),
  [[...TABLE, id, "agent"], agent === s.agent ? "" : agent],
];
export const tierValue = (id: TierId, k: "model" | "effort", v: string): Write[] => [[[...TABLE, id, k], v]];
export const linesWhen = (v: string): Write[] => [[[...TABLE, "lines"], v]];
export const turnOff = (): Write[] => [[[...TABLE, "on"], "false"]];
/**
 * The yes, for `agent` alone: another one simple work had would get the text in its place. The switch last: with it first,
 * one picked before would be asked in between. `when` it writes first of all: no other moment is taken meanwhile.
 */
export const turnOn = (s: Status, agent: string, when: string): Write[] => [
  ...linesWhen(when),
  ...(answering(s) !== agent && s.tiers?.simple?.agent ? tierAgent({ ...s, agent }, "simple", agent) : []),
  [[...TABLE, "agent"], agent],
  [[...TABLE, "on"], "true"],
];

export interface Consent {
  title: string;
  lines: { icon: string; text: string }[];
  yes: string;
}
/** What the first yes says before anything is sent. `other`: another agent on this computer, by name. */
export function consent(c: Agent, other?: string): Consent {
  const whose = other ? `those of a ${other} session too` : "those of another agent's session too";
  return {
    title: `Let ${c.title} describe folders and sessions?`,
    lines: [
      { icon: "chat", text: "It gets the first prompt and the last answer of a session. For a folder: the start of its readme, and the first prompts of up to 5 sessions. Keys in them are masked." },
      { icon: "cloud", text: `They go to ${c.setBy ? `the service set by ${c.setBy}` : (c.sendsTo ?? `where ${c.title} sends them`)}, ${whose}.` },
      { icon: "server", text: "The text of a session on another machine leaves that machine." },
      { icon: "key", text: `${c.key ? `The API key in ${c.key} pays for it, not your plan.` : c.setBy ? "That service bills it, not your plan." : "It uses your own plan."} Settings, Cost shows how much.` },
      ...(c.checked === false ? [{ icon: "alert", text: "It says it answers without tools. Orrery cannot check that." }] : []),
    ],
    yes: `Use ${c.title}`,
  };
}
