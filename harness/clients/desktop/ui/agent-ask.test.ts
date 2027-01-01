// Settings › Your agent under node, no dependency: `node --test harness/clients/desktop/ui/agent-ask.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { answering, cannot, choices, consent, goes, now, problemOf, tierAgent, turnOff, turnOn, type Agent, type Status } from "./agent-ask.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const claude: Agent = { id: "claude", title: "Claude Code", canAsk: true, installed: true, ready: "yes", sendsTo: "Anthropic", command: "claude", models: ["haiku", "opus"], efforts: ["low", "high"], tiers: { simple: { model: "haiku", effort: "low" } } };
const codex: Agent = { id: "codex", title: "Codex", canAsk: false, why: "Its extension declares no way to ask it.", installed: true };
const mine: Agent = { id: "mine", title: "Mine", canAsk: true, installed: true, ready: "yes", checked: false, sendsTo: "Example" };
const status = (over: Partial<Status> = {}, agent: Partial<Agent> = {}): Status => ({ on: true, agent: "claude", tiers: {}, candidates: [{ ...claude, ...agent }, codex], ...over });
const said = (s: Status, file: string | null = null) => {
  const n = now(s, file);
  return [n.kind, [n.lead, n.text].filter(Boolean).join(" ")];
};

test("the_status_says_each_state", () => {
  eq(said(status()), ["ready", "Claude Code · signed in"], "ready");
  eq(said(status({}, { ready: undefined })), ["checking", "Claude Code · Checking…"], "not asked yet");
  eq(said(status({}, { ready: "silent" })), ["silent", "Claude Code did not answer when asked if it is signed in."], "no answer is not signed out");
  eq(said(status({}, { ready: "no" })), ["out", "Claude Code is signed out. Start it in a terminal and sign in:"], "signed out");
  eq(now(status({}, { ready: "no" }), null).command, "claude", "with what to start");
  eq(said(status({ paused: { until: "2026-12-30T14:41:00+01:00", said: "You’ve hit your limit" } })), ["paused", "Stopped asking after 3 failures. It said: You’ve hit your limit"], "paused");
  eq([status({ on: false, agent: null }), status({ on: false })].map((s) => now(s, null).kind), ["off", "off"], "without a yes it is off, and turned off");
  eq([now(status({}, { installed: false }), null).kind, now({ ...status(), candidates: [] }, null).kind], ["none", "none"], "nobody to ask");
  eq(said({ ...status({}, { installed: false }), candidates: [{ ...claude, installed: false }, mine] }), ["gone", "Claude Code cannot answer. It is not on this computer."], "never another in its place");
  const two = { ...status({}, { installed: false }), candidates: [{ ...claude, installed: false }, mine], problems: { simple: "gone", intelligent: "gone" } };
  eq([problemOf(two, "simple"), problemOf(two, "intelligent")], [undefined, undefined], "said once, in the box");
  eq(problemOf({ ...two, tiers: { simple: { agent: "mine" } } }, "intelligent"), "gone", "the box is of another agent: said at its work");
  eq(said(status({ agent: "codex" })), ["gone", "Codex cannot answer. Its extension declares no way to ask it."], "nor one that cannot be asked");
  eq(cannot(status({ agent: "codex" })), null, "and it is said once");
  eq([said(status(), "config-ade.toml is not read"), said(status({ trouble: "`lines` is soon", on: false }))].map((x) => x[0]), ["trouble", "trouble"], "a file that does not read, and a slip in the table");
});

test("the_agent_of_simple_work_is_the_one_that_answers", () => {
  const s = { ...status({ agent: null, tiers: { simple: { agent: "mine" } } }), candidates: [claude, codex, mine] };
  eq([answering(s), answering(status()), said(s)], ["mine", "claude", ["ready", "Mine · signed in"]], "its own first");
  eq(said({ ...s, tiers: { intelligent: { agent: "mine" } } })[0], "ready", "hard work alone has one: the switch is on");
  eq(turnOn(s, "claude", "finish").map(([k, v]) => `${k.slice(2).join(".")}=${v}`), ["lines=finish", "simple.agent=", "agent=claude", "on=true"], "a yes to one sends nothing to another");
});

test("who_pays_is_said", () => {
  eq(goes(claude), "Text goes to Anthropic, on your own sign-in.", "the plan");
  eq(goes({ ...claude, key: "ANTHROPIC_API_KEY" }), "Text goes to Anthropic, on the API key in ANTHROPIC_API_KEY. The key is billed, not your plan.", "the key");
  eq(goes({ ...claude, setBy: "ANTHROPIC_BASE_URL" }), "Text goes to the service set by ANTHROPIC_BASE_URL.", "elsewhere: no company is named");
  const pays = (c: Agent) => consent(c).lines[3].text;
  eq([pays(claude), pays({ ...claude, key: "ANTHROPIC_API_KEY" })], ["It uses your own plan. Settings, Cost shows how much.", "The API key in ANTHROPIC_API_KEY pays for it, not your plan. Settings, Cost shows how much."], "the dialog says the same");
});

test("the_first_yes_names_the_company_and_the_text", () => {
  const c = consent(claude, "Codex");
  eq([c.title, c.yes, c.lines[1].text], ["Let Claude Code describe folders and sessions?", "Use Claude Code", "They go to Anthropic, those of a Codex session too."], "who");
  eq([consent(claude).lines.length, consent(mine).lines.at(-1)!.text], [4, "It says it answers without tools. Orrery cannot check that."], "a third party's word is said to be one");
  eq(turnOn(status(), "claude", "never").map(([k, v]) => `${k.join(".")}=${v}`), ["new-session.ask.lines=never", "new-session.ask.agent=claude", "new-session.ask.on=true"], "when it writes, then the agent, the switch last");
  eq(turnOff(), [[["new-session", "ask", "on"], "false"]], "off keeps the agent");
});

test("a_tier_offers_what_its_agent_knows", () => {
  eq(choices(status({ agent: undefined }), "simple").agent.options[0].label, "none yet", "never a blank box");
  const t = choices(status(), "simple");
  eq([t.agent.value, t.model.value, t.model.options.map((o) => o.label)], ["claude", "", ["default (haiku)", "haiku", "opus"]], "the launcher's proposal stands until one is picked");
  eq(choices(status(), "intelligent").effort.options[0].label, "default", "nothing proposed");
  eq(choices(status({ tiers: { simple: { model: "gone" } } }), "simple").model.options.at(-1), { value: "gone", label: "gone (not here)" }, "a written one it does not know stays in sight");
  const two = { ...status({ tiers: { simple: { model: "haiku" } } }), candidates: [claude, codex, mine] };
  eq(choices(two, "simple").agent.options.map((o) => o.value), ["claude", "mine"], "only those that can be asked");
  eq(tierAgent(two, "simple", "mine").map(([k, v]) => `${k.slice(2).join(".")}=${v}`), ["simple.model=", "simple.agent=mine"], "another agent: its models first");
  eq(tierAgent(two, "intelligent", "claude"), [[["new-session", "ask", "intelligent", "agent"], ""]], "the one everything uses is the key left out");
  eq([cannot(two), cannot({ ...two, candidates: [codex, { ...codex, title: "Cursor" }] }), cannot({ ...two, candidates: [claude] })], ["Codex cannot answer without tools yet.", "Codex and Cursor cannot answer without tools yet.", null], "the others are named");
});
