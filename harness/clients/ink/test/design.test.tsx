/**
 * The design-driven fullscreen (decision 0007): the regions, their order and
 * the keys are the ratatui client's, drawn from `@orrery/cells`.
 *
 * Driven through `<App>` and a fake connection, and — for the keys a terminal
 * test cannot reach cheaply — through `Screen` itself.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@orrery/client";

import { App } from "../src/app.js";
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
    expect(s.consentAt).toBe(3);
    expect(s.key({ code: "char", ch: "e" })).toEqual([]);
    expect(Screen.text(s.draw(80, 30))).toContain("Bash: npm test");
    // Typing is swallowed: the bar is modal.
    expect(s.key({ code: "char", ch: "x" })).toEqual([]);
    expect(s.text).toBe("");
    expect(s.key({ code: "esc" })).toEqual([{ t: "consent", prompt: "p1", answer: "deny" }, { t: "cancel" }]);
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
