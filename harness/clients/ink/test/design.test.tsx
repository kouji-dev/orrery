/**
 * The design-driven fullscreen (decision 0007): the regions, their order and
 * the keys are the ratatui client's, drawn from `@getorrery/cells`.
 *
 * Driven through `<App>` and a fake connection, and — for the keys a terminal
 * test cannot reach cheaply — through `Screen` itself.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore, conformance } from "@getorrery/client/node";

import { App } from "../src/app.js";
import { styleOf } from "../src/paint.js";
import { Screen } from "../src/screen.js";
import { FakeConnection, settle } from "./fake.js";

const UP = "\u001B[A";
const DOWN = "\u001B[B";
const ENTER = "\r";
const ESC = "\u001B";
const CTRL_C = "\u0003";

type Nodes = Record<string, Record<string, unknown>>;

function numbered(list: object[]): Frame[] {
  return list.map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
}

/** A fullscreen document; `extra` adds or replaces nodes. */
function screen(extra: Nodes = {}, dock = false): object {
  const nodes: Nodes = {
    root: {
      type: "layout",
      mode: "fullscreen",
      children: dock ? ["banner", "thread", "dock", "input", "footer"] : ["banner", "thread", "input", "footer"],
    },
    banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
    thread: { type: "thread" },
    input: {
      type: "input",
      placeholder: "Say something",
      mode: "prompt",
      commands: [
        { name: "/model", summary: "pick a model" },
        { name: "/mcp", summary: "servers" },
        { name: "/help", summary: "every command" },
      ],
    },
    footer: { type: "footer", children: ["status"] },
    status: { type: "status", state: "idle", title: "ready" },
    ...extra,
  };
  if (dock) nodes.dock = { type: "dock", ...(nodes.dock ?? {}) };
  return { type: "STATE_SNAPSHOT", snapshot: { ui: { root: "root", nodes } } };
}

const answer = [
  { type: "RUN_STARTED", threadId: "s", runId: "t1" },
  { type: "TEXT_MESSAGE_START", messageId: "m1", role: "assistant" },
  { type: "TEXT_MESSAGE_CONTENT", messageId: "m1", delta: "the answer" },
  { type: "TEXT_MESSAGE_END", messageId: "m1" },
  { type: "RUN_FINISHED", threadId: "s", runId: "t1" },
];

function consent(id: string, reason: string): object[] {
  return [
    { type: "RUN_STARTED", threadId: "s", runId: `run-${id}` },
    {
      type: "CUSTOM",
      name: "orrery.consent.request",
      value: { prompt: { id, subject: { ext: "builtin" }, capabilities: [], reason }, deadline_ms: 30000 },
    },
  ];
}

async function mount(frames: object[], width = 80, height = 40, onLeave?: (s: string) => void) {
  const connection = new FakeConnection(numbered(frames));
  const ui = render(<App connection={connection} session="s" width={width} height={height} onLeave={onLeave} />);
  await settle(10 + frames.length * 2);
  return {
    connection,
    ui,
    frame: () => ui.lastFrame() ?? "",
    async key(k: string, ticks = 4) {
      ui.stdin.write(k);
      await settle(ticks);
    },
    async done() {
      connection.close();
      await settle(4);
      ui.unmount();
      await settle(2);
      ui.cleanup();
    },
  };
}

/** A `Screen` over a store that has seen `frames`. */
function screenOf(frames: object[]): Screen {
  const store = new SurfaceStore();
  for (const f of numbered(frames)) store.apply(f);
  const s = new Screen(store, "graphite");
  s.sync();
  return s;
}

describe("the design's screen", () => {
  it("stacks banner → thread → dock → consent → input → footer", async () => {
    const t = await mount(
      [
        screen({ note: { type: "surface", surface: { kind: { t: "text", value: "docked note" } } }, dock: { children: ["note"] } }, true),
        ...answer,
        ...consent("p1", "Bash: npm test"),
      ],
      80,
      50,
    );
    const lines = t.frame().split("\n");
    const at = (text: string): number => lines.findIndex((l) => l.includes(text));
    const order = [
      at("harness v0.1.0 · ink"),
      at("● the answer"),
      at("docked note"),
      at("Allow Bash?"),
      at("answer the consent bar above"),
      at("y allow · a always"),
    ];
    for (const i of order) expect(i, t.frame()).toBeGreaterThanOrEqual(0);
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    // The footer is the last row, and every row fits.
    expect(at("y allow · a always")).toBe(lines.length - 1);
    expect(lines).toHaveLength(50);
    for (const l of lines) expect([...l].length).toBeLessThanOrEqual(80);
    await t.done();
  });

  it("moves the slash popup's cursor, and Enter runs the command under it", async () => {
    const t = await mount([screen()]);
    await t.key("/m");
    expect(t.frame()).toContain("commands");
    // Alphabetical: /mcp before /model.
    expect(t.frame()).toContain("❯ /mcp");
    await t.key(DOWN);
    expect(t.frame()).toContain("❯ /model");
    await t.key(UP);
    await t.key(UP);
    expect(t.frame()).toContain("❯ /model");
    await t.key(ENTER);
    expect(t.connection.of("command").map((c) => c.args)).toEqual([["model", undefined]]);
    await t.done();
  });

  it("opens the key sheet on `?`, filters it, and closes it on esc", async () => {
    const t = await mount([screen()]);
    await t.key("?");
    let out = t.frame();
    expect(out).toContain("keys");
    expect(out).toContain("ctrl+o");
    expect(out).toContain("type filter · esc close");
    await t.key("scr");
    out = t.frame();
    expect(out).toContain("filter › scr");
    expect(out).toContain("pgup/pgdn");
    expect(out).not.toContain("ctrl+o");
    await t.key(ESC);
    out = t.frame();
    expect(out).not.toContain("filter ›");
    expect(out).toContain("? keys");
    // Nothing typed reached the input.
    expect(t.connection.calls.filter((c) => c.what !== "attach")).toEqual([]);
    await t.done();
  });

  it("previews a theme under the cursor and keeps it on Enter", async () => {
    const t = await mount([screen()]);
    await t.key("/theme");
    await t.key(ENTER);
    let out = t.frame();
    expect(out).toContain("❯ graphite");
    expect(out).toContain("preview");
    expect(out).toContain("↑↓ preview · enter keep · esc restore");
    await t.key(DOWN);
    expect(t.frame()).toContain("❯ paper");
    await t.key(ENTER);
    out = t.frame();
    expect(out).toContain("theme set to paper");
    expect(out).not.toContain("❯ paper");
    // The palette is this client's: nothing reaches the host.
    expect(t.connection.of("command")).toEqual([]);
    await t.done();
  });

  // Decisions 0015/0016: a theme extension registers `/theme`, so the host
  // runs it; `<App>`'s watch on `theme.current` hands values to the screen.
  it("lets a theme extension own /theme and follows its state", () => {
    const store = new SurfaceStore();
    const frames = numbered([
      screen(),
      {
        type: "STATE_DELTA",
        delta: [
          { op: "add", path: "/ui/nodes/input/commands/-", value: { name: "/theme", summary: "Say the theme" } },
        ],
      },
    ]);
    store.apply(frames[0]!);
    const s = new Screen(store, "graphite");
    s.sync();
    expect(s.extTheme()).toBeNull();
    store.apply(frames[1]!);
    s.sync();
    s.setExtTheme("light");
    expect(s.extTheme()).toBe("light");
    for (const ch of "/theme toggle") s.key({ code: "char", ch });
    expect(s.key({ code: "enter" })).toEqual([{ t: "command", name: "theme", args: "toggle" }]);
    expect(s.overlay).toBeNull();
    s.setExtTheme("dark");
    expect(s.extTheme()).toBe("dark");
  });

  // Decision 0017: `light` is paper, `dark` graphite; mono stays mono; a
  // palette the person named at start keeps the extension's first value out.
  it("switches graphite and paper with the theme extension", () => {
    const s = screenOf([screen()]);
    s.setExtTheme("light");
    expect(s.kind).toBe("paper");
    s.setExtTheme("dark");
    expect(s.kind).toBe("graphite");

    const store = new SurfaceStore();
    for (const f of numbered([screen()])) store.apply(f);
    const mono = new Screen(store, "mono");
    mono.setExtTheme("light");
    expect(mono.kind).toBe("mono");
    const ansi = new Screen(store, "ansi-16");
    ansi.setExtTheme("light");
    expect(ansi.kind).toBe("ansi-16");

    const named = new Screen(store, "paper");
    named.themeNamed = true;
    named.setExtTheme("dark");
    expect(named.kind).toBe("paper");
    named.setExtTheme("light");
    named.setExtTheme("dark");
    expect(named.kind).toBe("graphite");
  });

  // Decision 0021: an attached agent's result is drawn inside the call that
  // waited for it, folded — as ratatui draws it.
  it("draws an attached agent's result folded in its call", async () => {
    const { readFileSync } = await import("node:fs");
    const fixture = readFileSync(new URL("../../conformance/ui-agent-result.jsonl", import.meta.url), "utf8");
    const events = fixture
      .split(/\r?\n/)
      .filter((l) => l.startsWith('{"ev"'))
      .map((l) => (JSON.parse(l) as { ev: object }).ev);
    const s = screenOf([screen(), ...events]);
    const text = Screen.text(s.draw(80, 30));
    expect(text).toContain("▸ code-reviewer · done · 12s");
    expect(text).toContain("Two findings.");
    expect(text).not.toContain("the error is swallowed");
    expect(text).toContain("+2 lines · ctrl+o");
  });

  // Decision 0025: an attached agent is one block from spawn to end — the
  // host's `running` block under the agent's id is replaced in place as its
  // step changes, then by its result, folded into the call; a block published
  // again in a later turn changes where it was drawn. As ratatui draws it.
  it("draws an attached agent as one block from spawn to end", async () => {
    const { readFileSync } = await import("node:fs");
    const fixture = readFileSync(new URL("../../conformance/ui-agent-block.jsonl", import.meta.url), "utf8");
    const events = fixture
      .split(/\r?\n/)
      .filter((l) => l.startsWith('{"ev"'))
      .map((l) => (JSON.parse(l) as { ev: { seq: number } }).ev);
    const upto = (n: number) => Screen.text(screenOf([screen(), ...events.filter((e) => e.seq <= n)]).draw(80, 30));
    const blocks = (text: string) => text.split("\n").filter((l) => l.includes("code-reviewer ·")).length;

    let text = upto(5);
    expect(text).toContain("● code-reviewer · running");
    expect(text).toContain("review the diff");
    text = upto(6);
    expect(text).toContain("running read");
    expect(blocks(text)).toBe(1);
    text = upto(8);
    expect(text).toContain("▸ code-reviewer · done · 12s");
    expect(text).not.toContain("· running");
    expect(blocks(text)).toBe(1);
    text = upto(14);
    expect(text).toContain("■ code-reviewer · stopped · 4s");
    expect(text).not.toContain("review the tests");
    expect(blocks(text)).toBe(2);
  });

  // Decision 0024: every call is one folded line with no output; ctrl+o opens
  // the last expandable item (the bash call, after the reasoning and the read),
  // and a click opens the one clicked — as ratatui does.
  it("folds tool calls to one line; ctrl+o opens the last, a click opens one", () => {
    const call = (id: string, name: string, args: string, out: string): object[] => [
      { type: "TOOL_CALL_START", toolCallId: id, toolCallName: name },
      { type: "TOOL_CALL_ARGS", toolCallId: id, delta: args },
      { type: "TOOL_CALL_END", toolCallId: id },
      {
        type: "TOOL_CALL_RESULT",
        messageId: `${id}:result`,
        toolCallId: id,
        content: out,
        outcome: { t: "ok", surface: { status: "done", kind: { t: "text", value: out } } },
      },
    ];
    const s = screenOf([
      screen(),
      { type: "RUN_STARTED", threadId: "s", runId: "tools-1" },
      { type: "REASONING_START", messageId: "r1", timestamp: 1000 },
      { type: "REASONING_MESSAGE_START", messageId: "r1", role: "assistant" },
      { type: "REASONING_MESSAGE_CONTENT", messageId: "r1", delta: "secret plan of the model" },
      { type: "REASONING_MESSAGE_END", messageId: "r1" },
      { type: "REASONING_END", messageId: "r1", timestamp: 2000 },
      ...call("call-a", "builtin.read", '{"path":"notes.txt"}', "alpha-output\n"),
      ...call("call-b", "builtin.bash", '{"command":"git status"}', "beta-output\n"),
      { type: "RUN_FINISHED", threadId: "s", runId: "tools-1" },
    ]);
    let text = Screen.text(s.draw(80, 30));
    expect(text).toContain("read notes.txt");
    expect(text).toContain("bash git status");
    expect(text).not.toContain("alpha-output");
    expect(text).not.toContain("beta-output");
    s.key({ code: "char", ch: "o", ctrl: true });
    text = Screen.text(s.draw(80, 30));
    expect(text).toContain("beta-output");
    expect(text).not.toContain("alpha-output");
    expect(text).not.toContain("secret plan");
    s.key({ code: "char", ch: "o", ctrl: true });
    const rows = s.draw(80, 30);
    expect(Screen.text(rows)).not.toContain("beta-output");
    const row = Screen.text(rows).split("\n").findIndex((l) => l.includes("read notes.txt"));
    expect(s.click(4, row)).toBe(true);
    text = Screen.text(s.draw(80, 30));
    expect(text).toContain("alpha-output");
    expect(text).not.toContain("beta-output");
  });

  // Decision 0020's multi-word commands: typed whole, `/agents` runs
  // `/agents`, not the `/agents create` the host happened to list first.
  it("runs a command typed whole before the longer ones it leads", () => {
    const s = screenOf([
      screen({
        input: {
          type: "input",
          placeholder: "Say something",
          mode: "prompt",
          commands: [
            { name: "/agents create", summary: "write one" },
            { name: "/agents", summary: "list them" },
          ],
        },
      }),
    ]);
    for (const ch of "/agents") s.key({ code: "char", ch });
    expect(s.key({ code: "enter" })).toEqual([{ t: "command", name: "agents" }]);
  });

  // The popup lists every command alphabetically and scrolls past the sixth.
  it("scrolls the slash popup to every command, in alphabetical order", () => {
    const extra = ["/zeta", "/alpha", "/kappa", "/delta", "/omega", "/beta", "/gamma"];
    const s = screenOf([
      screen(),
      {
        type: "STATE_DELTA",
        delta: extra.map((name) => ({ op: "add", path: "/ui/nodes/input/commands/-", value: { name, summary: "x" } })),
      },
    ]);
    s.key({ code: "char", ch: "/" });
    expect(Screen.text(s.draw(80, 40))).toContain("❯ /alpha");
    // The doc's three and the seven above, with this client's /cost and /theme.
    const names = ["/alpha", "/beta", "/cost", "/delta", "/gamma", "/help", "/kappa", "/mcp", "/model", "/omega", "/theme", "/zeta"];
    for (let i = 1; i < names.length; i++) s.key({ code: "down" });
    const out = Screen.text(s.draw(80, 40));
    expect(out).toContain("❯ /zeta");
    expect(out).not.toContain("/alpha");
    expect(s.key({ code: "enter" })).toEqual([{ t: "command", name: "zeta" }]);
  });

  it("restores the theme it opened on, on esc", () => {
    const s = screenOf([screen()]);
    s.openThemePicker();
    s.key({ code: "down" });
    s.key({ code: "down" });
    expect(s.kind).toBe("ansi-16");
    s.key({ code: "esc" });
    expect(s.kind).toBe("graphite");
    expect(s.overlay).toBeNull();
  });

  it("arms ctrl+c on an empty input, and quits on the second", async () => {
    let left: string | null = null;
    const t = await mount([screen(), ...answer], 80, 30, (s) => {
      left = s;
    });
    await t.key(CTRL_C);
    expect(t.frame()).toContain("press ctrl+c again to quit");
    expect(left).toBeNull();
    await t.key(CTRL_C);
    expect(left).toContain("session ended");
    expect(left).toContain("turns");
    await t.done();
  });

  // Decision 0019: the exit names the session and the command that resumes
  // it, and a cost under a cent keeps its digits.
  it("ends with the cost and the command that resumes the session", () => {
    const s = screenOf([
      screen({
        banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m", session: "0192abcd" },
        footer: { type: "footer", children: ["status"], tokens: 823, micro_usd: 834 },
      }),
      ...answer,
    ]);
    const text = Screen.text(s.exitSummary(80));
    expect(text).toContain("$0.0008 · 823 tokens");
    expect(text).toContain("orrery --resume 0192abcd");
  });

  it("quits on a second ctrl+c while a run goes, or with text typed", () => {
    const run = screenOf([screen(), { type: "RUN_STARTED", threadId: "s", runId: "r1" }]);
    expect(run.key({ code: "char", ch: "c", ctrl: true })).not.toContainEqual({ t: "exit" });
    expect(run.key({ code: "char", ch: "c", ctrl: true })).toEqual([{ t: "cancel" }, { t: "exit" }]);

    const typed = screenOf([screen()]);
    typed.key({ code: "char", ch: "h" });
    typed.key({ code: "char", ch: "i" });
    expect(typed.key({ code: "char", ch: "c", ctrl: true })).not.toContainEqual({ t: "exit" });
    expect(typed.text).toBe("");
    expect(typed.key({ code: "char", ch: "c", ctrl: true })).toEqual([{ t: "exit" }]);
  });

  it("disarms ctrl+c on any other key", () => {
    const s = screenOf([screen()]);
    expect(s.key({ code: "char", ch: "c", ctrl: true })).toEqual([]);
    expect(s.armedAt).not.toBeNull();
    s.key({ code: "char", ch: "x" });
    expect(s.armedAt).toBeNull();
    s.key({ code: "backspace" });
    expect(s.key({ code: "char", ch: "c", ctrl: true })).toEqual([]);
    expect(s.key({ code: "char", ch: "c", ctrl: true })).toEqual([{ t: "exit" }]);
  });

  // Decision 0028: quitting is not cancelling. ^D leaves, busy or asked;
  // the host closes what runs, and `--continue` carries it on.
  it("ctrl+d leaves without cancelling, busy or asked", async () => {
    const busy = screenOf([screen(), { type: "RUN_STARTED", threadId: "s", runId: "t1" }]);
    expect(busy.key({ code: "char", ch: "d", ctrl: true })).toEqual([{ t: "exit" }]);
    const asked = screenOf([screen(), ...consent("p1", "Bash: npm test")]);
    expect(asked.key({ code: "char", ch: "d", ctrl: true })).toEqual([{ t: "exit" }]);
    const t = await mount([screen(), { type: "RUN_STARTED", threadId: "s", runId: "t1" }]);
    await t.key("\u0004");
    expect(t.connection.calls.filter((c) => c.what === "cancel")).toEqual([]);
    await t.done();
  });
});

describe("the consent bar's keys (element L1·7)", () => {
  it("y allows once, from the terminal", async () => {
    const t = await mount([screen(), ...consent("p1", "Bash: npm test")]);
    const out = t.frame();
    expect(out).toContain("Allow Bash?");
    expect(out).toContain("npm test");
    expect(out).toContain("❯ y allow once");
    await t.key("y");
    expect(t.connection.of("answer").map((c) => c.args)).toEqual([["p1", "allow-once"]]);
    await t.done();
  });

  it("a always, n deny; ←→ move and Enter takes the one under the cursor; e explains", () => {
    const s = screenOf([screen(), ...consent("p1", "Bash: npm test")]);
    expect(s.key({ code: "char", ch: "a" })).toEqual([{ t: "consent", prompt: "p1", answer: "allow-always" }]);
    expect(s.key({ code: "char", ch: "n" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny" }]);
    s.key({ code: "right" });
    s.key({ code: "right" });
    expect(s.consentAt).toBe(2);
    expect(s.key({ code: "enter" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny" }]);
    s.key({ code: "left" });
    expect(s.consentAt).toBe(4);
    expect(s.key({ code: "char", ch: "e" })).toEqual([]);
    expect(Screen.text(s.draw(80, 30))).toContain("Bash: npm test");
    // Typing is swallowed: the bar is modal.
    expect(s.key({ code: "char", ch: "x" })).toEqual([]);
    expect(s.text).toBe("");
    expect(s.key({ code: "esc" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny" }, { t: "cancel" }]);
  });
});

describe("the fourth answer and the countdown (plan 37)", () => {
  it("d denies always, and the cursor reaches it", () => {
    const s = screenOf([screen(), ...consent("p1", "Bash: npm test")]);
    expect(s.key({ code: "char", ch: "d" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny-always" }]);
    for (let i = 0; i < 3; i++) s.key({ code: "right" });
    expect(s.key({ code: "enter" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny-always" }]);
  });

  it("shows the seconds left in the bar", () => {
    const s = screenOf([screen(), ...consent("p1", "Bash: npm test")]);
    expect(Screen.text(s.draw(100, 30))).toMatch(/\d+ s left/);
  });

  it("says denied and how long when the deadline settled it", () => {
    const s = screenOf([
      screen(),
      ...consent("p1", "Bash: npm test"),
      {
        seq: 90,
        type: "CUSTOM",
        name: "orrery.consent.resolved",
        value: { prompt: { id: "p1" }, prompt_id: "p1", answer: "deny", by: "fallback" },
      },
    ]);
    s.sync();
    expect(s.toasts.map(([text]) => text).join(" ")).toContain("denied — no answer in");
    expect(s.prompt()).toBeNull();
  });
});

describe("elements a person chooses in (decision 0007)", () => {
  const trust = {
    trust: { type: "element", el: "trust", props: { path: "~/w", options: ["Trust", "Once", "Leave"] } },
    dock: { children: ["trust"] },
  };

  it("moves the trust prompt's cursor in the dock and answers `choose` with its index", async () => {
    const t = await mount([screen(trust, true)]);
    expect(t.frame()).toContain("❯ 1. Trust");
    await t.key(DOWN);
    expect(t.frame()).toContain("❯ 2. Once");
    await t.key(ENTER);
    expect(t.connection.of("uiIntent").map((c) => c.args)).toEqual([["trust", "choose", 1]]);
    await t.done();
  });

  it("picks by digit", () => {
    const s = screenOf([screen(trust, true)]);
    expect(s.key({ code: "char", ch: "3" })).toEqual([{ t: "ui", node: "trust", action: "choose", value: 2 }]);
    expect(s.key({ code: "char", ch: "9" })).toEqual([]);
  });

  it("answers the models overlay with the model's index", async () => {
    const models = {
      models: {
        type: "element",
        el: "models",
        props: {
          groups: [
            { provider: "ollama", status: "local", models: [{ id: "qwen3:4b", note: "in use" }, { id: "llama3" }] },
            { provider: "gemini", status: "api key", models: [{ id: "gemini-2.5" }] },
          ],
        },
      },
      overlay: { type: "overlay", children: ["models"] },
    };
    const t = await mount([screen(models)]);
    let out = t.frame();
    expect(out).toContain("Models");
    expect(out).toContain("❯ qwen3:4b");
    expect(out).toContain("in use");
    await t.key(DOWN);
    await t.key(DOWN);
    out = t.frame();
    expect(out).toContain("❯ gemini-2.5");
    await t.key(ENTER);
    expect(t.connection.of("uiIntent").map((c) => c.args)).toEqual([["models", "choose", 2]]);
    await t.done();
  });

  it("leaves an element in the thread a record unless the host waits for an answer", () => {
    const record = { mcp: { type: "element", el: "mcp", props: { servers: [{ name: "fs" }] } }, thread: { type: "thread", children: ["mcp"] } };
    expect(screenOf([screen(record)]).activeNode()).toBeNull();
    const asked = { ...record, input: { type: "input", placeholder: "", mode: "answer", commands: [] } };
    expect(screenOf([screen(asked)]).activeNode()?.[0]).toBe("mcp");
  });
});

describe("a selected message", () => {
  it("shift+↑ selects the newest prompt; c copies it and says so", () => {
    const s = screenOf([screen()]);
    s.key({ code: "char", ch: "hi" });
    expect(s.key({ code: "enter" })).toEqual([{ t: "submit", text: "hi" }]);
    for (const f of numbered([screen(), ...answer]).slice(1)) s.store.apply({ ...f, seq: f.seq + 100 } as Frame);
    s.sync();
    s.key({ code: "up", shift: true });
    expect(s.selectedTurn).toBe(0);
    expect(Screen.text(s.draw(80, 30))).toContain("c copy · r retry · e edit");
    expect(s.key({ code: "char", ch: "c" })).toEqual([{ t: "copy", text: "the answer" }]);
    expect(s.selectedTurn).toBeNull();
    expect(Screen.text(s.draw(80, 30))).toContain("copied 1 line");
  });
});

describe("the welcome and the tool row", () => {
  it("1-9 on an empty input put the welcome's suggestion in it", () => {
    const welcome = {
      welcome: { type: "element", el: "firstrun", props: { suggestions: ["explain this repo", "find a bug"] } },
      thread: { type: "thread", children: ["welcome"] },
    };
    const s = screenOf([screen(welcome)]);
    expect(s.key({ code: "char", ch: "2" })).toEqual([]);
    expect(s.text).toBe("find a bug");
    // Not once something is typed: a digit is text then.
    s.key({ code: "char", ch: "1" });
    expect(s.text).toBe("find a bug1");
  });

  it("times a tool call on this client's clock", () => {
    let now = 1_000;
    const store = new SurfaceStore();
    const s = new Screen(store, "graphite", () => now);
    const call = [
      { type: "RUN_STARTED", threadId: "s", runId: "t1" },
      { type: "TOOL_CALL_START", toolCallId: "c1", toolCallName: "Read" },
      { type: "TOOL_CALL_ARGS", toolCallId: "c1", delta: '{"path":"src/a.ts"}' },
    ];
    for (const f of numbered([screen(), ...call])) store.apply(f);
    s.sync();
    now += 400;
    s.sync();
    expect(Screen.text(s.draw(80, 30))).toMatch(/● Read src\/a\.ts\s+0\.4s/);
    store.apply({ type: "TOOL_CALL_RESULT", toolCallId: "c1", messageId: "r1", content: "ok", seq: 5 } as unknown as Frame);
    s.sync();
    now += 5_000;
    expect(Screen.text(s.draw(80, 30))).toMatch(/● Read src\/a\.ts\s+0\.4s/);
  });
});

describe("the overlays ratatui opens (palette, cost, history)", () => {
  it("ctrl+k lists commands and settings, filters, and runs the one under the cursor", () => {
    const s = screenOf([screen()]);
    s.key({ code: "char", ch: "k", ctrl: true });
    let out = Screen.text(s.draw(80, 30));
    expect(out).toContain("ctrl+k");
    // Alphabetical: /cost first.
    expect(out).toContain("❯ /cost");
    expect(out).toContain("/model");
    expect(out).toContain("ui.theme");
    expect(out).toContain("type filter · ↑↓ move · enter run · esc close");
    s.key({ code: "char", ch: "h" });
    s.key({ code: "char", ch: "e" });
    out = Screen.text(s.draw(80, 30));
    expect(out).toContain("❯ /help");
    expect(out).not.toContain("  /model  ");
    expect(s.key({ code: "enter" })).toEqual([{ t: "command", name: "help" }]);
    expect(s.overlay).toBeNull();
  });

  it("/cost opens the cost overlay; esc closes it", () => {
    const s = screenOf([screen()]);
    s.key({ code: "char", ch: "/cost" });
    expect(s.key({ code: "enter" })).toEqual([]);
    expect(Screen.text(s.draw(80, 30))).toMatch(/╭─ cost .* esc ─╮/);
    s.key({ code: "esc" });
    expect(s.overlay).toBeNull();
  });

  it("ctrl+r searches what was sent, in the input", () => {
    const s = screenOf([screen()]);
    for (const line of ["fix the build", "write tests"]) {
      s.key({ code: "char", ch: line });
      s.key({ code: "enter" });
    }
    s.key({ code: "char", ch: "r", ctrl: true });
    s.key({ code: "char", ch: "fix" });
    const out = Screen.text(s.draw(80, 30));
    expect(out).toContain("history › fix the build");
    expect(out).toContain("1 of 1");
    s.key({ code: "enter" });
    expect(s.text).toBe("fix the build");
  });

  it("shift+tab says the harness has one permission mode", () => {
    const s = screenOf([screen()]);
    s.key({ code: "tab", shift: true });
    expect(Screen.text(s.draw(80, 30))).toContain("permission modes: only default is wired");
  });

  it("draws a short thread from the top, the banner first", () => {
    const s = screenOf([screen()]);
    const rows = Screen.text(s.draw(80, 30)).split("\n");
    // The logo's first row, then the name beside it.
    expect(rows[1]).toContain("orrery");
    expect(rows).toHaveLength(30);
  });

  it("reads Esc and a ctrl chord that arrive in one read as two keys", async () => {
    const t = await mount([screen()]);
    await t.key("?");
    expect(t.frame()).toContain("? or esc");
    await t.key("\u001B\u000B");
    const out = t.frame();
    expect(out).not.toContain("? or esc");
    expect(out).toContain("search commands, settings, sessions");
    await t.done();
  });
});

describe("the background tasks (decision 0027)", () => {
  const rows = [
    { id: "t1", kind: "agent", label: "sub-1 · count the crates in the workspace", state: "running", age: "12s" },
    { id: "t2", kind: "process", label: "pnpm dev", state: "running", age: "3m", port: 5173 },
    { id: "t3", kind: "agent", label: "sub-2 · read the tests", state: "done", age: "40s" },
  ];
  const open = (items: object[] = rows, running = 2): Nodes => ({
    footer: { type: "footer", children: ["status"], tasks: running },
    tasks: { type: "element", el: "tasks", props: { items, cursor: null } },
    dock: { children: ["tasks"] },
  });
  const close = { t: "ui", node: "tasks", action: "close", value: null };

  it("counts running tasks in the footer, hidden at none, kept at 40 columns", () => {
    const counted = (n: number, w: number) =>
      Screen.text(screenOf([screen({ footer: { type: "footer", children: ["status"], tasks: n } }, true)]).draw(w, 20));
    expect(counted(2, 80).split("\n").at(-1)).toContain("2 background tasks");
    expect(counted(1, 40)).toContain("1bg");
    expect(counted(0, 80)).not.toContain(" task");
  });

  it("moves, stops the selected running row with x, and closes on esc or enter", () => {
    const s = screenOf([screen(open(), true)]);
    const text = Screen.text(s.draw(80, 24)).split("\n");
    const head = text.findIndex((l) => l.includes("Tasks 3"));
    expect(head).toBeGreaterThanOrEqual(0);
    expect(text[head + 1]?.startsWith("❯ ")).toBe(true);
    expect(text[head + 2]).toContain(":5173");
    expect(text.join("\n")).toContain("x stop");
    expect(s.takesTyping()).toBe(false);
    expect(s.key({ code: "char", ch: "a" })).toEqual([]);
    expect(s.text).toBe("");
    expect(s.key({ code: "down" })).toEqual([]);
    expect(Screen.text(s.draw(80, 24)).split("\n")[head + 2]?.startsWith("❯ ")).toBe(true);
    expect(s.key({ code: "char", ch: "x" })).toEqual([{ t: "command", name: "tasks", args: "stop t2" }]);
    s.key({ code: "down" });
    expect(s.key({ code: "char", ch: "x" })).toEqual([]);
    expect(s.key({ code: "esc" })).toEqual([close]);
  });

  it("asks for a row's view on enter: the agent for an agent, the task for a process (decision 0031 §3)", () => {
    const items = [
      { id: "t1", kind: "agent", agent: "sub-1", label: "sub-1 · count the crates", state: "running", age: "12s" },
      { id: "t2", kind: "process", label: "pnpm dev", state: "running", age: "3m" },
    ];
    const s = screenOf([screen(open(items), true)]);
    expect(Screen.text(s.draw(80, 24))).toContain("enter view");
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "tasks", action: "view.switch", value: { agent: "sub-1", task: "t1" } }]);
    s.key({ code: "down" });
    expect(s.key({ code: "enter" })).toEqual([{ t: "ui", node: "tasks", action: "view.switch", value: { task: "t2" } }]);
  });

  it("stops a running row on a click on its ✕, and nothing elsewhere", () => {
    const s = screenOf([screen(open(), true)]);
    const text = Screen.text(s.draw(80, 24)).split("\n");
    const head = text.findIndex((l) => l.includes("Tasks 3"));
    const col = Array.from(text[head + 1]!).indexOf("✕");
    expect(col).toBeGreaterThan(0);
    expect(s.clickAt(col, head + 1)).toEqual([{ t: "command", name: "tasks", args: "stop t1" }]);
    expect(s.clickAt(4, head + 1)).toEqual([]);
    expect(s.clickAt(col, head + 3)).toEqual([]);
  });

  it("cuts labels at 40 columns and says states in words without colour", () => {
    const narrow = Screen.text(screenOf([screen(open(), true)]).draw(40, 24)).split("\n");
    const head = narrow.findIndex((l) => l.includes("Tasks 3"));
    expect(narrow[head + 1]).toContain("…");
    expect(narrow[head + 1]?.trimEnd().endsWith("✕")).toBe(true);
    expect(narrow[head + 2]).toContain("proc");
    const store = new SurfaceStore();
    for (const f of numbered([screen(open(), true)])) store.apply(f);
    const mono = new Screen(store, "mono");
    mono.sync();
    const text = Screen.text(mono.draw(80, 24));
    expect(text).toContain("[running]");
    expect(text).toContain("[done]");
  });

  it("sends /tasks at once while a run works, never queued", () => {
    const s = screenOf([screen(), { type: "RUN_STARTED", threadId: "s", runId: "r" }]);
    s.text = "/tasks";
    expect(s.key({ code: "enter" })).toEqual([{ t: "command", name: "tasks" }]);
    expect(s.queued).toEqual([]);
  });

  it("says no tasks running when empty, and esc closes it", async () => {
    const t = await mount([screen(open([], 0), true)]);
    expect(t.frame()).toContain("no tasks running");
    await t.key(ESC);
    expect(t.connection.of("uiIntent").map((c) => c.args)).toEqual([["tasks", "close", null]]);
    expect(t.connection.of("cancel")).toEqual([]);
    await t.done();
  });
});

describe("the task indicator (decision 0031 §1–§3)", () => {
  const counted = (agents: number, tasks: number): Nodes => ({ footer: { type: "footer", children: ["status"], tasks, agents } });
  const open = { t: "ui", node: "tasks", action: "open", value: null };
  /** A screen with one line already sent, so there is history to walk. */
  const sent = (agents = 2, tasks = 1, kind?: "mono") => {
    const store = new SurfaceStore();
    for (const f of numbered([screen(counted(agents, tasks), true)])) store.apply(f);
    const s = new Screen(store, kind ?? "graphite");
    s.sync();
    s.text = "hello";
    s.key({ code: "enter" });
    return s;
  };

  it("counts agents and background tasks by kind, short at 40 columns", () => {
    expect(Screen.text(sent().draw(100, 20))).toContain("2 agents · 1 background task");
    expect(Screen.text(sent().draw(40, 20))).toContain("2a · 1bg");
    const one = Screen.text(sent(1, 0).draw(100, 20));
    expect(one).toContain("1 agent ");
    expect(one).not.toContain("background");
  });

  it("↓ reaches it only from the newest history, ↑ gives the keys back", () => {
    const s = sent();
    expect(s.key({ code: "up" })).toEqual([]);
    expect(s.text).toBe("hello");
    expect(s.key({ code: "down" })).toEqual([]);
    expect(s.text).toBe("");
    expect(Screen.text(s.draw(100, 20))).not.toContain("enter tasks");
    expect(s.key({ code: "down" })).toEqual([]);
    const rows = s.draw(100, 20);
    expect(Screen.text(rows)).toContain("enter tasks");
    expect(rows.some((l) => l.some((g) => g.k === "t" && g.text.startsWith("2 agents") && g.cls === "inv"))).toBe(true);
    expect(s.key({ code: "up" })).toEqual([]);
    expect(Screen.text(s.draw(100, 20))).not.toContain("enter tasks");
    s.key({ code: "char", ch: "a" });
    expect(s.text).toBe("a");
    s.key({ code: "down" });
    expect(Screen.text(s.draw(100, 20))).toContain("enter tasks");
    s.key({ code: "char", ch: "b" });
    expect(s.text).toBe("ab");
  });

  it("↓ does nothing when nothing runs", () => {
    const s = sent(0, 0);
    expect(s.key({ code: "down" })).toEqual([]);
    expect(Screen.text(s.draw(100, 20))).not.toContain("enter tasks");
  });

  it("opens the list on enter or a click", () => {
    const s = sent();
    s.key({ code: "down" });
    expect(s.key({ code: "enter" })).toEqual([open]);
    const c = sent();
    const text = Screen.text(c.draw(100, 20)).split("\n");
    const row = text.findIndex((l) => l.includes("2 agents"));
    const col = Array.from(text[row]!).join("").indexOf("2 agents");
    expect(c.clickAt(col + 3, row)).toEqual([open]);
  });

  it("draws the ui-task-indicator conformance scenario in the fullscreen screen", () => {
    const scenario = conformance.loadAll().find((x) => x.name === "ui-task-indicator");
    expect(scenario).toBeDefined();
    const s = new Screen(conformance.replay(scenario!), "graphite");
    s.sync();
    const text = Screen.text(s.draw(60, 14));
    expect(text).toContain("Tasks 3");
    expect(text).toContain("code-reviewer-1");
    expect(text).toContain("enter view");
    expect(text.split("\n").at(-1)).toContain("1a · 1bg");
  });

  it("marks focus with › without colour", () => {
    const s = sent(2, 1, "mono");
    s.key({ code: "down" });
    expect(Screen.text(s.draw(100, 20))).toContain("› 2 agents · 1 background task");
  });
});

describe("a view per agent (decision 0031 §4)", () => {
  const finder = {
    kind: "agent",
    id: "dir-finder-1",
    name: "dir-finder-1",
    state: "running",
    age: "3m",
    turns: 8,
    items: [
      { t: "brief", text: "find the top 3 folders" },
      { t: "tool", name: "builtin.bash", arg: "dir /s", state: "ok" },
      { t: "tool", name: "builtin.glob", arg: "**/*", state: "running" },
      { t: "text", text: "Counting the sizes now." },
    ],
  };
  const log = {
    kind: "process",
    id: "t3",
    name: "pnpm dev",
    state: "running",
    age: "2m",
    port: 5173,
    items: [
      { t: "log", text: "ready in 300ms" },
      { t: "log", text: "GET / 200" },
    ],
  };
  const switchTo = (agent: string) => ({ t: "ui", node: "tasks", action: "view.switch", value: { agent } });
  /** A screen on a view: main's thread has a turn, the host's `agentview` covers it, the input is labelled for it, the switcher offers three views; `agents` run. */
  const viewing = (agents = 1, kind?: "mono", process = false) => {
    const store = new SurfaceStore();
    const views = process ? ["main", "dir-finder-1", "t3"] : ["main", "dir-finder-1", "code-reviewer-1"];
    const input = process
      ? { type: "input", placeholder: "t3's log is read-only · ↓ to switch views", mode: "disabled", commands: [], label: "log" }
      : { type: "input", placeholder: "Message dir-finder-1 · it steers the agent", mode: "prompt", commands: [], label: "to dir-finder-1", hint: "enter sends to dir-finder-1 · ↓ views" };
    const doc = screen(
      {
        root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "overlay", "dock", "input", "footer"] },
        overlay: { type: "overlay", children: ["agent-view"] },
        "agent-view": { type: "element", el: "agentview", props: process ? log : finder },
        footer: { type: "footer", children: ["status"], agents, views, view: process ? "t3" : "dir-finder-1" },
        input,
      },
      true,
    );
    const frames = numbered([
      doc,
      { type: "RUN_STARTED", threadId: "s", runId: "r1" },
      { type: "TEXT_MESSAGE_START", messageId: "m1", role: "assistant" },
      { type: "TEXT_MESSAGE_CONTENT", messageId: "m1", delta: "main's own answer" },
      { type: "TEXT_MESSAGE_END", messageId: "m1" },
      { type: "RUN_FINISHED", threadId: "s", runId: "r1" },
    ]);
    for (const f of frames) store.apply(f);
    const s = new Screen(store, kind ?? "graphite");
    s.sync();
    return s;
  };

  it("covers the thread under its pinned header, labels the input, names the view", () => {
    const s = viewing();
    const rows = Screen.text(s.draw(100, 24)).split("\n");
    const all = rows.join("\n");
    expect(rows[0]!.startsWith("dir-finder-1 · running · 3m · 8 turns")).toBe(true);
    expect(rows[1]!.startsWith("───")).toBe(true);
    expect(all).toContain("> find the top 3 folders");
    expect(all).toContain("dir /s");
    expect(all).toContain("Counting the sizes now.");
    expect(all).not.toContain("main's own answer");
    expect(all).toContain("to dir-finder-1");
    expect(all).toContain("views main · dir-finder-1 · code-reviewer-1");
    s.text = "only count src";
    expect(s.key({ code: "enter" })).toEqual([{ t: "submit", text: "only count src" }]);
    const mono = Screen.text(viewing(1, "mono").draw(40, 24)).split("\n");
    expect(mono[0]!.startsWith("dir-finder-1 · running")).toBe(true);
    expect(mono.join("\n")).toContain("views main · ›dir-find · code-rev");
    for (const r of mono) expect([...r].length).toBeLessThanOrEqual(40);
  });

  it("↓ reaches the switcher past the indicator; ←→ move, enter switches, ↑ goes back", () => {
    const s = viewing();
    expect(s.key({ code: "down" })).toEqual([]);
    expect(Screen.text(s.draw(100, 24))).toContain("↓ views");
    expect(s.key({ code: "down" })).toEqual([]);
    expect(Screen.text(s.draw(100, 24))).toContain("←→ move · enter switch");
    expect(s.key({ code: "left" })).toEqual([]);
    expect(s.key({ code: "enter" })).toEqual([switchTo("main")]);
    const idle = viewing(0);
    idle.key({ code: "down" });
    idle.key({ code: "right" });
    expect(idle.key({ code: "enter" })).toEqual([switchTo("code-reviewer-1")]);
    const back = viewing(0);
    back.key({ code: "down" });
    expect(back.key({ code: "up" })).toEqual([]);
    back.key({ code: "char", ch: "a" });
    expect(back.text).toBe("a");
    const mono = viewing(0, "mono");
    mono.key({ code: "down" });
    mono.key({ code: "right" });
    expect(Screen.text(mono.draw(100, 24))).toContain("›dir-finder-1 · [code-reviewer-1]");
  });

  it("draws each view in its state (decision 0033 §2): done green, failed red, stopped dim, the open one inverse; the header the same", () => {
    const states = (s: Screen, seq: number) => {
      s.store.apply({
        seq,
        type: "STATE_DELTA",
        delta: [
          { op: "add", path: "/ui/nodes/footer/views", value: ["main", "dir-finder-1", "run-2", "bad-3", "halt-4"] },
          { op: "add", path: "/ui/nodes/footer/view_states", value: { "dir-finder-1": "done", "run-2": "running", "bad-3": "failed", "halt-4": "stopped" } },
          { op: "replace", path: "/ui/nodes/agent-view/props/state", value: "done" },
        ],
      } as never);
      s.sync();
    };
    const s = viewing();
    states(s, 100);
    const rows = s.draw(100, 24);
    const bar = rows.find((l) => l.some((g) => g.k === "t" && g.text === "views "))!;
    const cls = (text: string) => bar.flatMap((g) => (g.k === "t" && g.text === text ? [g.cls] : []))[0];
    expect(["dir-finder-1", "run-2", "bad-3", "halt-4"].map(cls)).toEqual(["inv ok", "i", "er", "dd"]);
    expect(styleOf("graphite", "inv ok").backgroundColor).toBe(styleOf("graphite", "ok").color);
    const head = rows[0]!.flatMap((g) => (g.k === "t" && g.text === "done" ? [g.cls] : []));
    expect(head).toEqual(["ok"]);
    const mono = viewing(1, "mono");
    states(mono, 100);
    const text = Screen.text(mono.draw(100, 24));
    expect(text).toContain("views main · ›dir-finder-1 ✓ · run-2 · bad-3 ✗ · halt-4 ■");
    expect(text.split("\n")[0]!.startsWith("dir-finder-1 · done ✓")).toBe(true);
    for (const r of Screen.text(mono.draw(40, 24)).split("\n")) expect([...r].length).toBeLessThanOrEqual(40);
    // Left for main: the host drops the finished agent, and so does the switcher.
    mono.store.apply({
      seq: 101,
      type: "STATE_DELTA",
      delta: [
        { op: "add", path: "/ui/nodes/footer/views", value: ["main", "run-2"] },
        { op: "add", path: "/ui/nodes/footer/view_states", value: { "run-2": "running" } },
        { op: "remove", path: "/ui/nodes/footer/view" },
      ],
    } as never);
    mono.sync();
    const left = Screen.text(mono.draw(100, 24));
    expect(left).toContain("views ›main · run-2");
    expect(left).not.toContain("dir-finder-1 ✓");
  });

  it("draws the ui-view-switcher-states conformance scenario in the fullscreen screen", () => {
    const scenario = conformance.loadAll().find((x) => x.name === "ui-view-switcher-states");
    expect(scenario).toBeDefined();
    const s = new Screen(conformance.replay(scenario!), "mono");
    s.sync();
    const text = Screen.text(s.draw(80, 20));
    expect(text.split("\n")[0]!.startsWith("sub-3 · stopped ■")).toBe(true);
    expect(text).toContain("views main · ›sub-3 ■");
    expect(text).not.toContain("sub-1");
    expect(text).not.toContain("sub-2");
  });

  it("of a process is its log, and ↓ still reaches the switcher", () => {
    const s = viewing(0, undefined, true);
    const text = Screen.text(s.draw(100, 24));
    expect(text.split("\n")[0]!.startsWith("pnpm dev · running · 2m · :5173 · log")).toBe(true);
    expect(text).toContain("ready in 300ms");
    s.key({ code: "down" });
    s.key({ code: "left" });
    s.key({ code: "left" });
    expect(s.key({ code: "enter" })).toEqual([switchTo("main")]);
  });

  it("draws the ui-agent-view conformance scenario in the fullscreen screen", () => {
    const scenario = conformance.loadAll().find((x) => x.name === "ui-agent-view");
    expect(scenario).toBeDefined();
    const s = new Screen(conformance.replay(scenario!), "graphite");
    s.sync();
    const text = Screen.text(s.draw(80, 20));
    expect(text.split("\n")[0]).toContain("dir-finder-1 · done");
    expect(text).toContain("The top 3 folders are src, docs and tests.");
    expect(text).toContain("views main · dir-finder-1");
    expect(text).not.toContain("main asked for it");
  });
});

describe("typing in an agent's view (decision 0031 §4)", () => {
  it("is sent at once while a run works, never queued behind main's", () => {
    const store = new SurfaceStore();
    const doc = screen(
      {
        root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "overlay", "dock", "input", "footer"] },
        overlay: { type: "overlay", children: ["agent-view"] },
        "agent-view": { type: "element", el: "agentview", props: { kind: "agent", name: "finder-1", state: "running", items: [] } },
        footer: { type: "footer", children: ["status"], agents: 1, views: ["main", "finder-1"], view: "finder-1" },
      },
      true,
    );
    for (const f of numbered([doc, { type: "RUN_STARTED", threadId: "s", runId: "attached" }])) store.apply(f);
    const s = new Screen(store, "graphite");
    s.sync();
    s.text = "only count src";
    expect(s.key({ code: "enter" })).toEqual([{ t: "submit", text: "only count src" }]);
  });
});
