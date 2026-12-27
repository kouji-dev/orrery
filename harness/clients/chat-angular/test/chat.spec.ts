/**
 * `orrery-chat` against a fixture connection: the transcript's item kinds,
 * consent answered from the card and settled by the session, the working
 * line with the mark, the queue and its note, the input, and the rail.
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { type ChatConnection, type ChatState, FixtureConnection, OrreryChatComponent, chatHead, OrrerySessionRailComponent, refusalFix, refusalOf } from "../src/public-api";
import { Script, apiRefactor, apiRefactorAfter } from "./script";
import { MARK, frames, settle } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrreryChatComponent, OrrerySessionRailComponent],
  template: `
    <orrery-chat [connection]="connection()" address="cloud-orrery-1/api-refactor" machine="cloud-orrery-1" theme="graphite" (ready)="state.set($event)">
      <orrery-session-rail [state]="state()" [openIn]="['cloud-orrery-1 · tmux', 'this browser']" />
    </orrery-chat>
  `,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
  readonly state = signal<ChatState | null>(null);
}

async function mount(conn: ChatConnection) {
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.connection.set(conn);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const refresh = async () => {
    await settle();
    fixture.detectChanges();
  };
  return { fixture, el, refresh };
}

function kinds(el: HTMLElement): string[] {
  return [...el.querySelectorAll("orrery-transcript-item")].map((x) => x.getAttribute("data-kind")!);
}

afterEach(() => TestBed.resetTestingModule());

describe("orrery-chat", () => {
  it("draws the session as the design does: user, reasoning, tools, edits, assistant, consent", async () => {
    const conn = new FixtureConnection(apiRefactor(MARK).frames);
    const { el } = await mount(conn);
    // The plan is a task surface in the turn (the terminal draws it inline too); the rail summarises it.
    expect(kinds(el)).toEqual(["user", "reason", "surface", "tools", "edits", "asst", "tools", "consent"]);
    expect(el.querySelector('[data-kind="user"] .bubble')!.textContent).toContain("Split `api/routes.rs` by resource");
    expect(el.querySelector('[data-kind="reason"] .fold')!.textContent).toContain("Thought for 9s");
    expect(el.querySelector('[data-kind="tools"] .title')!.textContent).toBe("ran 2 tools");
    expect(el.querySelector('[data-kind="edits"] .title')!.textContent).toBe("edited 2 files");
    expect([...el.querySelectorAll('[data-kind="edits"] .fname')].map((x) => x.textContent)).toEqual(["api/routes/users.rs", "api/routes.rs"]);
    expect(el.querySelector('[data-kind="asst"] orrery-markdown')!.textContent).toContain("Split routes.rs into three modules");
    // The banner: the harness, where it runs, the model, the state.
    expect(el.querySelector(".banner .name")!.textContent).toBe("api-refactor");
    expect(el.querySelector(".banner .where")!.textContent).toContain("/work/orrery · agent/api-refactor");
    expect(el.querySelector(".banner .state")!.textContent).toBe("needs you");
    // An element the host put at the top level: the update notice.
    expect(el.querySelector('orrery-ui-node[data-el="update"]')!.textContent).toContain("orrery 0.25.0 available");
  });

  it("opens a fold on click and shows the diff with orr-diff (gutter, sign, syntax)", async () => {
    const { el, refresh } = await mount(new FixtureConnection(apiRefactor().frames));
    expect(el.querySelector(".diff")).toBeNull();
    (el.querySelector('[data-kind="edits"] .card-head') as HTMLButtonElement).click();
    await refresh();
    const diffs = [...el.querySelectorAll('[data-kind="edits"] orr-diff')];
    expect(diffs.map((d) => d.querySelector(".o-diff__file span")!.textContent!.trim())).toEqual(["api/routes/users.rs", "api/routes.rs"]);
    const add = [...el.querySelectorAll('[data-kind="edits"] .o-diff__line--add')];
    expect(add.some((r) => r.textContent!.includes("merge(users::routes())"))).toBe(true);
    expect(add[0]!.querySelector(".o-diff__sign")!.textContent).toBe("+");
    expect(el.querySelector('[data-kind="edits"] .o-diff__line--del')).not.toBeNull();
    // .rs is highlighted: the diff carries the syntax class and token spans
    expect(diffs[0]!.classList.contains("o-diff--syn")).toBe(true);
    expect(diffs[0]!.querySelector('[class^="tk-"]')).not.toBeNull();
  });

  it("answers consent from the card, waits, and shows it settled once the session says so", async () => {
    const start = apiRefactor();
    const conn = new FixtureConnection(start.frames);
    const { el, refresh } = await mount(conn);
    const card = el.querySelector("orrery-consent")!;
    expect(card.querySelector(".title")!.textContent).toBe("Allow bash?");
    expect(card.querySelector(".cmd .line")!.textContent).toBe("pnpm add -D supertest && pnpm install");
    const allow = [...card.querySelectorAll("button")].find((b) => b.textContent!.includes("Allow once"))!;
    allow.click();
    await refresh();
    expect(conn.sent).toContainEqual({ t: "answer", prompt: "prompt-1", answer: "allow-once" });
    // Not settled until the session says so: the card waits.
    expect(el.querySelector("orrery-consent")!.getAttribute("aria-busy")).toBe("true");
    conn.push({ seq: start.next, type: "CUSTOM", name: "orrery.consent.resolved", value: { prompt_id: "prompt-1", answer: "allow-once", by: "user" } } as Frame);
    conn.push(...apiRefactorAfter(start.next + 1, true));
    await refresh();
    expect(el.querySelector("orrery-consent")).toBeNull();
    const events = [...el.querySelectorAll('[data-kind="event"]')].map((x) => x.textContent!.trim());
    expect(events).toContain("Allowed once · by you · first answer wins");
    expect(events.at(-1)).toMatch(/^done · 41s · 4 tools/);
  });

  it("an answer from another screen settles the card here too", async () => {
    const conn = new FixtureConnection(frames("ui-consent").slice(0, 6));
    const { el, refresh } = await mount(conn);
    expect(el.querySelector("orrery-consent .queued")!.textContent).toBe("+1 queued");
    conn.push(frames("ui-consent")[6]!);
    await refresh();
    expect(el.querySelector("orrery-consent")!.getAttribute("data-prompt")).toBe("prompt-2");
    expect(el.querySelector('[data-kind="event"]')!.textContent).toContain("Always allowed · by you");
  });

  it("draws the working line with the host's mark while a turn runs", async () => {
    const s = new Script().anim(MARK);
    s.started("turn-1").ev({ type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" });
    const { el } = await mount(new FixtureConnection(s.frames));
    const working = el.querySelector('[data-kind="working"]')!;
    expect(working.textContent).toContain("working · thinking");
    const mark = working.querySelector("orrery-mark")!;
    expect(mark.getAttribute("data-state")).toBe("thinking");
    const img = mark.querySelector("img")!;
    expect(img.getAttribute("src")).toMatch(/^data:image\/svg\+xml/);
    // Stop is offered while it runs.
    expect([...el.querySelectorAll(".banner button")].some((b) => b.textContent!.includes("Stop"))).toBe(true);
  });

  it("draws the banner's mark in brand colours at rest, and in the host's state while it runs", async () => {
    const atRest = await mount(new FixtureConnection(new Script().anim(MARK).frames));
    expect(atRest.el.querySelector(".banner orrery-mark")!.getAttribute("data-state")).toBe("static");
    const s = new Script().anim(MARK);
    s.started("turn-1").ev({ type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" });
    const { el } = await mount(new FixtureConnection(s.frames));
    expect(el.querySelector(".banner orrery-mark")!.getAttribute("data-state")).toBe("thinking");
  });

  it("queues what is typed behind a run that does not take input, says so, and sends it after", async () => {
    const start = apiRefactor();
    const conn = new FixtureConnection(start.frames);
    const { el, refresh, fixture } = await mount(conn);
    expect(el.querySelector(".footer .note")!.textContent).toBe("queued messages run after this turn");
    const chat = fixture.debugElement.children[0]!.componentInstance as OrreryChatComponent;
    (chat as unknown as { onSend(t: string): void }).onSend("then update the docs");
    await refresh();
    expect(conn.sent.filter((x) => x.t === "submit")).toEqual([]);
    expect(el.querySelector(".queue")!.textContent).toContain("queued: then update the docs");
    expect(el.querySelector(".footer .note")!.textContent).toBe("1 queued · they run after this turn");
    conn.push({ seq: start.next, type: "CUSTOM", name: "orrery.consent.resolved", value: { prompt_id: "prompt-1", answer: "deny", by: "user" } } as Frame);
    conn.push(...apiRefactorAfter(start.next + 1, false));
    await refresh();
    expect(conn.sent).toContainEqual({ t: "submit", text: "then update the docs" });
    expect(el.querySelector(".queue")).toBeNull();
  });

  it("sends at once when nothing runs, and echoes it under the turn it starts", async () => {
    const conn = new FixtureConnection([]);
    const { el, refresh, fixture } = await mount(conn);
    expect(el.querySelector(".state-note")!.textContent).toContain("connecting to cloud-orrery-1/api-refactor");
    const chat = fixture.debugElement.children[0]!.componentInstance as unknown as { onSend(t: string): void };
    chat.onSend("hello");
    conn.push({ seq: 1, type: "RUN_STARTED", threadId: "s", runId: "t1" } as Frame);
    await refresh();
    expect(conn.sent).toEqual([{ t: "submit", text: "hello" }]);
    expect(el.querySelector('[data-kind="user"] .bubble')!.textContent).toBe("hello");
  });

  it("feeds the input from the host's node: placeholder and / commands", async () => {
    const { el } = await mount(new FixtureConnection(apiRefactor().frames));
    const ta = el.querySelector("kj-prompt-input textarea") as HTMLTextAreaElement;
    expect(ta.getAttribute("placeholder")).toBe("Message main…   / commands · @ files · Enter to send");
    expect(el.querySelector(".footer")!.textContent).toContain("41.2k tok · $0.38 · ctx 31%");
  });

  it("the rail shows the live changes, the agents, the context and where it is open — no plan", async () => {
    const { el } = await mount(new FixtureConnection(apiRefactor().frames));
    const rail = el.querySelector("orrery-session-rail")!;
    expect(rail.querySelector('[aria-label="Plan"]')).toBeNull();
    expect([...rail.querySelectorAll(".o-tree__row:not(.o-tree__dir)")].map((x) => x.getAttribute("data-path"))).toEqual(["api/routes/users.rs", "api/routes.rs"]);
    expect([...rail.querySelectorAll(".agent .aname")].map((x) => x.textContent)).toEqual(["main", "test-writer"]);
    expect(rail.querySelector('[aria-label="Context"] .count')!.textContent).toBe("31%");
    expect([...rail.querySelectorAll(".chip")].map((x) => x.textContent)).toEqual(["cloud-orrery-1 · tmux", "this browser"]);
  });

  it("says when the stream fails, in its words, and what to do", async () => {
    const failing: ChatConnection = {
      frames: () => ({
        async *[Symbol.asyncIterator]() {
          throw new Error("ws wss://relay: closed before the HelloAck (1006)");
        },
      }),
      submit: async () => null,
      cancel: async () => {},
      answer: async () => {},
      intent: async () => {},
      uiIntent: async () => {},
    };
    const { el } = await mount(failing);
    expect(el.querySelector(".failed")!.textContent).toContain("closed before the HelloAck (1006)");
    expect(el.querySelector(".failed .hint")!.textContent).toContain("reload to re-attach");
    expect(el.querySelector(".banner .state")!.textContent).toBe("disconnected");
  });

  it("names a refused handshake's reason and its fix, and a later send does not hide it", async () => {
    const reason = "the session `s-1` is still being created on this machine (cloning); attach again in a moment";
    const sent: string[] = [];
    const refused: ChatConnection = {
      frames: () => ({
        async *[Symbol.asyncIterator]() {
          throw new Error(`ws wss://relay/client/m-1/s-1: refused: ${reason}`);
        },
      }),
      submit: async (text) => {
        sent.push(text);
        throw new Error("ws wss://relay/client/m-1/s-1: not connected; call connect() first");
      },
      cancel: async () => {},
      answer: async () => {},
      intent: async () => {},
      uiIntent: async () => {},
    };
    const { fixture, el, refresh } = await mount(refused);
    const alert = el.querySelector("kj-alert.refused")!;
    expect(alert).not.toBeNull();
    expect(alert.textContent).toContain("cloud-orrery-1 refused this connection.");
    expect(alert.querySelector(".why")!.textContent).toBe(reason);
    expect(alert.querySelector(".hint")!.textContent).toContain("still starting");
    expect(el.querySelector(".failed")).toBeNull();
    expect(el.textContent).not.toContain("not connected");
    expect(el.querySelector(".banner .state")!.textContent).toBe("refused");

    const state = fixture.componentInstance.state()!;
    await state.send("hello");
    await refresh();
    expect(sent).toEqual([]);
    expect(state.refused()).toBe(reason);
    expect(el.querySelector("kj-alert.refused .why")!.textContent).toBe(reason);
    expect(el.textContent).not.toContain("not connected");
  });

  it("reads a refusal out of a transport error and names a fix per reason", () => {
    expect(refusalOf(new Error("ws ws://n/ws: refused: this node has no session `x`; `sessions.list` names them"))).toBe(
      "this node has no session `x`; `sessions.list` names them",
    );
    expect(refusalOf(new Error("ws ws://n/ws: closed before the HelloAck (1006)"))).toBeNull();
    expect(refusalOf("nope")).toBeNull();
    expect(refusalFix("this node has no session `x`; `sessions.list` (or `orrery node status`) names them")).toContain("does not hold that session");
    expect(refusalFix("the token has expired; sign in again with `orrery login`")).toContain("Sign in again");
    expect(refusalFix("this machine already runs 2 sessions (`node.max_sessions` = 2)")).toContain("at its limit");
    expect(refusalFix("the session `s` did not start on this machine: docker: not running")).toContain("Start the session again");
    expect(refusalFix("something new")).toContain("Fix what the reason names");
  });
});

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `
    <orrery-chat id="a" [connection]="a()" />
    <div [hidden]="bHidden()"><orrery-chat id="b" [connection]="b()" /></div>
    <button id="outside">elsewhere</button>
  `,
})
class TwoChats {
  readonly a = signal<ChatConnection | null>(null);
  readonly b = signal<ChatConnection | null>(null);
  readonly bHidden = signal(false);
}

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" [banner]="false" address="local/api-refactor" theme="graphite" (ready)="state.set($event)" />`,
})
class HostHeader {
  readonly connection = signal<ChatConnection | null>(null);
  readonly state = signal<ChatState | null>(null);
}

describe("orrery-chat [banner]=false (the host draws the header)", () => {
  async function mountHeadless(conn: ChatConnection) {
    const fixture = TestBed.createComponent(HostHeader);
    fixture.componentInstance.connection.set(conn);
    fixture.detectChanges();
    await settle();
    fixture.detectChanges();
    return { fixture, el: fixture.nativeElement as HTMLElement };
  }

  it("draws no banner; chatHead gives the host the same facts", async () => {
    const { fixture, el } = await mountHeadless(new FixtureConnection(apiRefactor(MARK).frames));
    expect(el.querySelector(".banner")).toBeNull();
    expect(kinds(el).length).toBeGreaterThan(0);
    const head = chatHead(fixture.componentInstance.state()!, "local/api-refactor");
    expect(head.title).toBe("api-refactor");
    expect(head.workspace).toContain("/work/orrery");
    expect(head.branch).toBe("agent/api-refactor");
    expect(head.stateLabel).toBe("needs you");
  });

  it("draws Agent mode (App-00): Stop in red ink left of Send in the composer bar while a turn runs", async () => {
    const s = new Script().anim(MARK);
    s.started("turn-1").ev({ type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" });
    const { fixture, el } = await mountHeadless(new FixtureConnection(s.frames));
    expect(el.querySelector(".banner")).toBeNull();
    expect(el.querySelector("orrery-chat")!.getAttribute("data-variant")).toBe("agent");
    const bar = [...el.querySelectorAll("kj-prompt-input.o-composer--thread .bar kj-button")];
    expect(bar.map((b) => b.textContent!.trim())).toEqual(["Stop", "Send"]);
    expect(bar[0]!.classList.contains("o-stop")).toBe(true);
    expect(chatHead(fixture.componentInstance.state()!).live).toBe(true);
  });
});

describe("orrery-chat Esc", () => {
  function esc(): void {
    (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  }

  async function two() {
    const a = new FixtureConnection(apiRefactor().frames);
    const b = new FixtureConnection(apiRefactor().frames);
    const fixture = TestBed.createComponent(TwoChats);
    fixture.componentInstance.a.set(a);
    fixture.componentInstance.b.set(b);
    document.body.appendChild(fixture.nativeElement as HTMLElement);
    fixture.detectChanges();
    await settle();
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const cancels = (c: FixtureConnection) => c.sent.filter((x) => x.t === "cancel").length;
    return { fixture, el, a, b, cancels };
  }

  it("stops only the chat whose composer or transcript holds the focus", async () => {
    const { el, a, b, cancels } = await two();
    el.querySelector<HTMLTextAreaElement>("#a textarea")!.focus();
    esc();
    expect([cancels(a), cancels(b)]).toEqual([1, 0]);
    el.querySelector<HTMLElement>("#b .thread")!.focus();
    esc();
    expect([cancels(a), cancels(b)]).toEqual([1, 1]);
  });

  it("does nothing when the focus is elsewhere in the host app", async () => {
    const { el, a, b, cancels } = await two();
    el.querySelector<HTMLButtonElement>("#outside")!.focus();
    esc();
    (document.activeElement as HTMLElement).blur();
    esc();
    expect([cancels(a), cancels(b)]).toEqual([0, 0]);
  });

  it("never stops a hidden chat, even one that kept the focus", async () => {
    const { fixture, el, b, cancels } = await two();
    el.querySelector<HTMLTextAreaElement>("#b textarea")!.focus();
    fixture.componentInstance.bHidden.set(true);
    fixture.detectChanges();
    esc();
    expect(cancels(b)).toBe(0);
  });
});

describe("orrery-chat consent keys", () => {
  function press(key: string, target: Element | null = document.activeElement): void {
    (target ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  }

  /** The half second in which a card that appeared leaves the keys alone. */
  const quiet = () => new Promise((r) => setTimeout(r, 520));

  async function two(a: FixtureConnection, b: FixtureConnection) {
    const fixture = TestBed.createComponent(TwoChats);
    fixture.componentInstance.a.set(a);
    fixture.componentInstance.b.set(b);
    document.body.appendChild(fixture.nativeElement as HTMLElement);
    fixture.detectChanges();
    await settle();
    fixture.detectChanges();
    const el = fixture.nativeElement as HTMLElement;
    const refresh = async () => {
      await settle();
      fixture.detectChanges();
      await settle();
      await quiet();
    };
    await quiet();
    const answers = (c: FixtureConnection) => c.sent.filter((x) => x.t === "answer");
    return { fixture, el, refresh, answers };
  }

  it("answers only the prompt of the chat that holds the focus, never from elsewhere", async () => {
    const a = new FixtureConnection(apiRefactor().frames);
    const b = new FixtureConnection(apiRefactor().frames);
    const { el, refresh, answers } = await two(a, b);
    // Focus elsewhere in the host app, or nowhere: Y answers neither chat.
    el.querySelector<HTMLButtonElement>("#outside")!.focus();
    press("y");
    (document.activeElement as HTMLElement).blur();
    press("y");
    // Typing in a composer stays typing.
    el.querySelector<HTMLTextAreaElement>("#a textarea")!.focus();
    press("y");
    expect([answers(a).length, answers(b).length]).toEqual([0, 0]);
    // In b's transcript: b's prompt, not a's.
    el.querySelector<HTMLElement>("#b .thread")!.focus();
    await refresh();
    press("n");
    await refresh();
    expect(answers(a)).toEqual([]);
    expect(answers(b)).toEqual([{ t: "answer", prompt: "prompt-1", answer: "deny" }]);
  });

  it("never answers a hidden chat's prompt, even one that kept the focus", async () => {
    const a = new FixtureConnection(apiRefactor().frames);
    const b = new FixtureConnection(apiRefactor().frames);
    const { fixture, el, answers } = await two(a, b);
    el.querySelector<HTMLElement>("#b orrery-consent")!.focus();
    fixture.componentInstance.bHidden.set(true);
    fixture.detectChanges();
    press("y");
    expect(answers(b)).toEqual([]);
  });

  it("moves the focus to a prompt that appears in the focused chat, then back when it settles", async () => {
    const f = frames("ui-consent");
    const a = new FixtureConnection(f.slice(0, 4));
    const b = new FixtureConnection(f.slice(0, 4));
    const { el, refresh, answers } = await two(a, b);
    const ta = el.querySelector<HTMLTextAreaElement>("#a textarea")!;
    ta.focus();
    a.push(f[4]!, f[5]!);
    b.push(f[4]!, f[5]!);
    await refresh();
    // a's card has the focus; b's prompt left the page focus alone.
    expect(document.activeElement).toBe(el.querySelector("#a orrery-consent"));
    press("a");
    await refresh();
    expect(answers(a)).toEqual([{ t: "answer", prompt: "prompt-1", answer: "allow-always" }]);
    expect(answers(b)).toEqual([]);
    // Settled: the queued prompt is next and takes the focus in turn.
    a.push(f[6]!);
    await refresh();
    expect(el.querySelector("#a orrery-consent")!.getAttribute("data-prompt")).toBe("prompt-2");
    expect(document.activeElement).toBe(el.querySelector("#a orrery-consent"));
    // The last one goes: the focus is back in the composer.
    a.push(f[7]!, f[8]!);
    await refresh();
    expect(el.querySelector("#a orrery-consent")).toBeNull();
    expect(document.activeElement).toBe(ta);
  });

  it("never takes the focus from a message being typed, and gives it back to one that begins", async () => {
    const f = frames("ui-consent");
    for (const [typed, holder] of [["and", "textarea"], ["", "orrery-consent"]] as const) {
      const a = new FixtureConnection(f.slice(0, 4));
      const { fixture, el, refresh, answers } = await two(a, new FixtureConnection(f.slice(0, 4)));
      const ta = el.querySelector<HTMLTextAreaElement>("#a textarea")!;
      ta.focus();
      ta.value = typed;
      a.push(f[4]!, f[5]!);
      await refresh();
      expect(document.activeElement).toBe(el.querySelector(`#a ${holder}`));
      press("t");
      expect(document.activeElement).toBe(ta);
      press("a");
      expect(answers(a)).toEqual([]);
      // Sent: the box is empty, and after a moment the card has the focus.
      ta.value = "";
      await refresh();
      expect(document.activeElement).toBe(el.querySelector("#a orrery-consent"));
      fixture.destroy();
    }
  });
});

describe("orrery-chat empty state (platform decision 0012 §7)", () => {
  const doc = (model?: string) => ({
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
      banner: { type: "banner", name: "Orrery", version: "0.1.0", logo: "orrery", workspace: "~/app", trusted: true, ...(model ? { model } : {}) },
      thread: { type: "thread", children: [] },
      input: { type: "input", placeholder: "Type a message", mode: "prompt", commands: [] },
      footer: { type: "footer", children: [] },
    },
  });

  it("a session that names no model says there is no provider, and the way out", async () => {
    const { el } = await mount(new FixtureConnection(new Script().ui(doc() as never).frames));
    const note = el.querySelector(".empty.no-provider");
    expect(note?.querySelector(".e-title")?.textContent).toBe("No provider yet");
    expect(note?.querySelector(".e-sub")?.textContent).toBe("Type /providers to add one, or set one in Cloud.");
  });

  it("a model on the person's own login shows sub, and the group whose login it is", async () => {
    const d = doc("localco · small-1");
    (d.nodes as Record<string, unknown>)["models"] = {
      type: "element",
      el: "models",
      props: { groups: [{ provider: "claude-code", status: "your Claude Code login · experimental", models: [{ id: "sonnet", price: "sub" }] }], selected: 0 },
    };
    d.nodes.thread.children = ["models"] as never;
    const { el } = await mount(new FixtureConnection(new Script().ui(d as never).frames));
    expect(el.querySelector(".mhead")?.textContent).toContain("your Claude Code login · experimental");
    expect(el.querySelector(".mprice")?.textContent).toBe("sub");
  });

  it("no provider also names the Claude Code route, as experimental", async () => {
    const { el } = await mount(new FixtureConnection(new Script().ui(doc() as never).frames));
    const hint = el.querySelector(".empty.no-provider .e-hint");
    expect(hint?.textContent).toBe("Already use Claude Code? orrery install claude-code (experimental)");
  });

  it("the welcome draws its hint, the command as code", async () => {
    const d = doc("localco · small-1");
    (d.nodes as Record<string, unknown>)["welcome"] = {
      type: "element",
      el: "firstrun",
      props: {
        suggestions: [],
        warn: "No provider yet. /providers to sign in before your first prompt.",
        hint: [["Already use Claude Code? ", "d"], ["orrery install claude-code", ""], [" (experimental)", "d"]],
      },
    };
    d.nodes.thread.children = ["welcome"] as never;
    const { el } = await mount(new FixtureConnection(new Script().ui(d as never).frames));
    expect(el.querySelector(".w-hint")?.textContent).toBe("Already use Claude Code? orrery install claude-code (experimental)");
    expect(el.querySelector(".w-hint code")?.textContent).toBe("orrery install claude-code");
  });

  it("a login the person runs themselves shows the command, the wait and the label", async () => {
    const d = doc("localco · small-1");
    (d.nodes as Record<string, unknown>)["signin"] = {
      type: "element",
      el: "oauth",
      props: {
        title: "Sign in through Claude Code",
        step: "experimental",
        command: "claude auth login",
        lead: ["Orrery uses your own Claude Code login. It never sees or stores it."],
        note: "waiting for Claude Code · not logged in yet",
      },
    };
    d.nodes.thread.children = ["signin"] as never;
    const { el } = await mount(new FixtureConnection(new Script().ui(d as never).frames));
    const card = el.querySelector(".signin");
    expect(card?.querySelector(".signin-command")?.textContent).toBe("claude auth login");
    expect(card?.querySelector(".signin-step")?.textContent?.trim()).toBe("experimental");
    expect(card?.querySelector("[role=status]")?.textContent).toContain("not logged in yet");
  });

  it("the first-run welcome draws its suggestions; one picked goes into the composer, not sent", async () => {
    const d = doc("localco · small-1");
    (d.nodes as Record<string, unknown>)["welcome"] = { type: "element", el: "firstrun", props: { suggestions: ["Run the tests and fix what fails"], state: "ready" } };
    d.nodes.thread.children = ["welcome"] as never;
    const conn = new FixtureConnection(new Script().ui(d as never).frames);
    const { el, refresh } = await mount(conn);
    expect(el.querySelector("[data-el=firstrun] .w-title")?.textContent).toBe("What should the agent do?");
    expect(el.querySelector(".tier2")).toBeNull();
    (el.querySelector(".sug") as HTMLButtonElement).click();
    await refresh();
    expect((el.querySelector("textarea") as HTMLTextAreaElement).value).toBe("Run the tests and fix what fails");
  });

  it("text an extension staged goes in the composer once per seq; the person sends it (decision 0124 §7)", async () => {
    const d = doc("localco · small-1");
    (d.nodes.input as Record<string, unknown>)["staged"] = { text: "Review PR #12.", by: "ext:pr-board", seq: 1 };
    const conn = new FixtureConnection(new Script().ui(d as never).frames);
    const { el, refresh } = await mount(conn);
    const ta = () => el.querySelector("textarea") as HTMLTextAreaElement;
    expect(ta().value).toBe("Review PR #12.");
    expect(conn.sent.filter((s) => s.t === "submit")).toEqual([]);
    ta().value = "my own words";
    ta().dispatchEvent(new Event("input", { bubbles: true }));
    conn.push({ seq: 2, type: "STATE_DELTA", delta: [{ op: "replace", path: "/ui/nodes/input/placeholder", value: "Type" }] } as never);
    await refresh();
    expect(ta().value).toBe("my own words");
    // Not emptied while a question waits: the next letter would answer it.
    conn.push({ seq: 3, type: "RUN_STARTED", threadId: "s", runId: "r" } as never);
    conn.push({ seq: 4, type: "CUSTOM", name: "orrery.consent.request", value: { prompt: { id: "p1", subject: "ext:builtin", capabilities: [], reason: "npm test" }, deadline_ms: 60000 } } as never);
    conn.push({ seq: 5, type: "STATE_DELTA", delta: [{ op: "replace", path: "/ui/nodes/input/staged", value: { text: " ", by: "ext:pr-board", seq: 2 } }] } as never);
    await refresh();
    expect(el.querySelector("orrery-consent")).not.toBeNull();
    expect(ta().value).toBe("my own words");
  });

  it("a session with a model keeps the plain empty state", async () => {
    const { el } = await mount(new FixtureConnection(new Script().ui(doc("localco · small-1") as never).frames));
    expect(el.querySelector(".no-provider")).toBeNull();
    expect(el.querySelector(".thread")!.textContent).toContain("Nothing here yet");
  });
});
