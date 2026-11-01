/**
 * The chat's three looks on one session: Agent mode (App-00: head lines, one row per tool call, the
 * edits card with file chips, the flat consent card, the composer bar), the Cloud session
 * (CloudApp-00: the lg input and Send) and the phone (PhoneApp-00: `/` Commands, "Steer the agent…",
 * the working bar). Plus what every look shares: the per-message actions and "open changes →".
 */

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Frame } from "@getorrery/client";

import { type ChatReview, type ChatState, type ChatVariant, FixtureConnection, type MessageAction, OrreryChatComponent, changedFiles } from "../src/public-api";
import { MARK, settle } from "./fixtures";
import { apiRefactor } from "./script";

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `
    <orrery-chat
      [connection]="connection()"
      [variant]="variant()"
      [changesView]="changesView()"
      alsoIn="narut-desktop"
      address="cloud-orrery-1/api-refactor"
      (ready)="state.set($event)"
      (openChanges)="opened.push($event)"
      (messageAction)="actions.push($event)"
      (commandsRequest)="commands.push($event)"
      [review]="review()"
      (reviewEdit)="log.push(['edit', $event])"
      (reviewRemove)="log.push(['remove', $event])"
      (reviewNote)="log.push(['note', $event])"
      (reviewSend)="log.push(['send', $event])"
      (reviewDiscard)="log.push(['discard', null])"
    />
  `,
})
class Host {
  readonly connection = signal<FixtureConnection | null>(null);
  readonly variant = signal<ChatVariant | null>(null);
  readonly changesView = signal(false);
  readonly review = signal<ChatReview | null>(null);
  readonly log: [string, unknown][] = [];
  readonly state = signal<ChatState | null>(null);
  readonly opened: (string | null)[] = [];
  readonly actions: MessageAction[] = [];
  readonly commands: { commands: { name: string; summary: string }[]; pick: (name: string) => void }[] = [];
}

async function mount(variant: ChatVariant, opts: { changesView?: boolean; frames?: Frame[] } = {}) {
  const conn = new FixtureConnection(opts.frames ?? apiRefactor(MARK).frames);
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.connection.set(conn);
  fixture.componentInstance.variant.set(variant);
  fixture.componentInstance.changesView.set(opts.changesView ?? false);
  document.body.appendChild(fixture.nativeElement as HTMLElement);
  fixture.detectChanges();
  await settle();
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const refresh = async () => {
    await settle();
    fixture.detectChanges();
  };
  return { fixture, el, conn, host: fixture.componentInstance, refresh };
}

afterEach(() => {
  TestBed.resetTestingModule();
  document.body.innerHTML = "";
});

describe("orrery-chat variant=agent (App-00)", () => {
  it("draws a head line per message, a 19 px row per tool call, the edits card with chips, the flat consent", async () => {
    const { el } = await mount("agent");
    // user: the `you` chip, its actions (Copy, Edit and resend), the bubble on panel-2
    const user = el.querySelector('[data-kind="user"]')!;
    // the person's turn sits on the right: their avatar beside a bubble as wide as its text
    expect(user.querySelector(".o-turn--user .o-turn__avatar")!.getAttribute("aria-label")).toBe("You");
    expect(user.querySelector(".o-turn__main .o-bubble--user")).not.toBeNull();
    expect([...user.querySelectorAll(".o-who__act")].map((b) => b.getAttribute("aria-label"))).toEqual(["Copy", "Edit and resend"]);
    expect(user.querySelector(".o-bubble--user")).not.toBeNull();
    // agent: Copy and Retry
    expect([...el.querySelectorAll('[data-kind="asst"] .o-who__act')].map((b) => b.getAttribute("aria-label"))).toEqual(["Copy", "Retry"]);
    // tools: no card, one .o-tool--row per call with dot, name, arg, meta, chevron
    expect(el.querySelector('[data-kind="tools"] .card')).toBeNull();
    const rows = [...el.querySelectorAll('[data-kind="tools"] .o-tool--row')];
    expect(rows.length).toBeGreaterThanOrEqual(2);
    expect(rows[0]!.querySelector(".o-tool__dot")).not.toBeNull();
    expect(rows[0]!.querySelector(".o-tool__chev")).not.toBeNull();
    // edits: the 31 px head, + / − stat, "open changes →", a chip per file (basename, +a −d), show all N
    const edits = el.querySelector('[data-kind="edits"] .o-edits')!;
    expect(edits.querySelector(".o-edits__title")!.textContent).toBe("edited 2 files");
    expect(edits.querySelector(".o-edits__stat")!.textContent).toMatch(/^\+\d+ −\d+$/);
    expect(edits.querySelector(".o-edits__open")!.textContent).toBe("open changes →");
    const chips = [...edits.querySelectorAll(".o-filechip:not(.o-filechip--more)")];
    expect(chips.map((c) => c.getAttribute("title"))).toEqual(["api/routes/users.rs", "api/routes.rs"]);
    expect(chips[0]!.textContent).toMatch(/^users\.rs\+\d+/);
    expect(edits.querySelector(".o-filechip--more")!.textContent).toBe("show all 2");
    // consent: flat, "Always allow", no key hints
    const consent = el.querySelector("orrery-consent")!;
    expect(consent.classList.contains("o-consent--flat")).toBe(true);
    expect([...consent.querySelectorAll("kj-button")].map((b) => b.textContent!.trim())).toEqual(["Allow once", "Always allow", "Deny"]);
    expect(consent.querySelector("kbd")).toBeNull();
    expect(consent.querySelector(".o-consent__cmd")!.textContent).toMatch(/^\$ /);
  });

  it("the composer: textarea over the bar — agent chip, model (runs /model), tok · $ · ctx, Stop, Send", async () => {
    const { el, conn, refresh } = await mount("agent");
    const comp = el.querySelector("kj-prompt-input.o-composer--thread")!;
    const chips = [...comp.querySelectorAll(".o-composer__chip")];
    expect(chips[0]!.getAttribute("title")).toBe("the agent behind this session");
    // the Orrery mark and the agent's name: no Claude badge, never a session id
    expect(chips[0]!.querySelector("orrery-mark")).not.toBeNull();
    expect(chips[0]!.textContent).not.toMatch(/[0-9a-f]{8}-[0-9a-f]{4}-/);
    expect(chips[0]!.textContent).not.toContain("✳");
    expect(chips[1]!.tagName).toBe("BUTTON");
    expect(chips[1]!.getAttribute("title")).toBe("Model for the next turn");
    expect(chips[1]!.textContent).toContain("claude · sonnet-4.6");
    expect(comp.querySelector(".o-composer__meta")!.textContent).toBe("41.2k tok·$0.38·ctx 31%");
    expect([...comp.querySelectorAll(".bar kj-button")].map((b) => b.textContent!.trim())).toEqual(["Stop", "Send"]);
    // The model chip types /model: the host's picker opens (the session is live, so it queues).
    (chips[1] as HTMLButtonElement).click();
    await refresh();
    const sent = conn.sent.filter((x) => x.t === "submit");
    const queued = [...el.querySelectorAll(".queue li")].map((l) => l.textContent);
    expect(sent.length > 0 ? sent.some((x) => x.t === "submit" && x.text === "/model") : queued.some((q) => q!.includes("/model"))).toBe(true);
  });

  it("Attach a file: the picker, removable chips, the size limit, files sent as AG-UI parts and shown on the message", async () => {
    const { el, conn, refresh, fixture } = await mount("agent", { frames: [] });
    const bar = el.querySelector("kj-prompt-input.o-composer--thread .bar")!;
    const attach = bar.firstElementChild as HTMLButtonElement;
    expect(attach.getAttribute("title")).toBe("Attach a file");
    expect(attach.querySelector("svg path")!.getAttribute("d")).toBe("M9 15l6-6M10 7l1-1a4 4 0 016 6l-1 1M14 17l-1 1a4 4 0 01-6-6l1-1");
    const picked = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
    attach.click();
    expect(picked).toHaveBeenCalledTimes(1);
    expect((picked.mock.contexts[0] as HTMLInputElement).type).toBe("file");
    picked.mockRestore();

    const chat = fixture.debugElement.children[0]!.componentInstance as OrreryChatComponent;
    await chat.attachFiles([new File(["# hi"], "notes.md", { type: "text/markdown" }), new File([new Uint8Array(2048)], "shot.png", { type: "image/png" })]);
    await refresh();
    const chips = () => [...el.querySelectorAll(".o-attachments:not(.o-attachments--sent) .o-filechip")];
    expect(chips().map((c) => c.firstChild!.textContent)).toEqual(["notes.md", "shot.png"]);
    expect(chips().map((c) => c.querySelector(".o-filechip__stat")!.textContent)).toEqual(["4 B", "2 KB"]);
    (chips()[1]!.querySelector(".o-filechip__x") as HTMLButtonElement).click();
    await refresh();
    expect(chips().length).toBe(1);

    // Over the limit: not added, and the composer says why in place.
    await chat.attachFiles([new File([new Uint8Array(6 * 1024 * 1024)], "big.bin")]);
    await refresh();
    expect(el.querySelector(".o-attach-error")!.textContent).toBe("big.bin is 6.0 MB: files up to 5.0 MB can be attached");
    expect(chips().length).toBe(1);

    // Files alone are a message: Send is enabled, and they go as content parts.
    const send = [...bar.querySelectorAll("kj-button")].find((b) => b.textContent!.trim() === "Send")!;
    (send.querySelector("button") as HTMLButtonElement).click();
    conn.push({ seq: 1, type: "RUN_STARTED", threadId: "s", runId: "t1" } as Frame);
    await refresh();
    expect(conn.sent).toEqual([
      {
        t: "submit",
        text: "",
        parts: [{ type: "document", source: { type: "data", value: btoa("# hi"), mimeType: "text/markdown" }, metadata: { filename: "notes.md" } }],
      },
    ]);
    expect(chips().length).toBe(0);
    expect(el.querySelector(".o-attach-error")).toBeNull();
    expect([...el.querySelectorAll('[data-kind="user"] .o-attachments--sent .o-filechip')].map((c) => c.textContent)).toEqual(["notes.md"]);
  });

  it("an edits card folds its orr-diff open in the thread, or asks the host's changes view", async () => {
    const plain = await mount("agent");
    (plain.el.querySelector(".o-edits__head") as HTMLButtonElement).click();
    await plain.refresh();
    expect(plain.el.querySelectorAll(".o-edits__diff orr-diff").length).toBe(2);
    expect(plain.host.opened).toEqual([]);
    TestBed.resetTestingModule();

    const view = await mount("agent", { changesView: true });
    (view.el.querySelector(".o-edits__head") as HTMLButtonElement).click();
    (view.el.querySelectorAll(".o-filechip")[1] as HTMLButtonElement).click();
    (view.el.querySelector(".o-filechip--more") as HTMLButtonElement).click();
    await view.refresh();
    expect(view.host.opened).toEqual([null, "api/routes.rs", null]);
    expect(view.el.querySelector(".o-edits__diff")).toBeNull();
  });
});

describe("per-message actions", () => {
  it("Copy copies, Edit and resend puts the text back in the composer, Retry sends the turn's message again", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const { el, host, conn, refresh } = await mount("session");
    const userText = el.querySelector('[data-kind="user"] .bubble')!.textContent!;
    const act = (kind: string, label: string) => el.querySelector<HTMLButtonElement>(`[data-kind="${kind}"] .o-who__act[aria-label="${label}"]`)!;
    act("user", "Copy").click();
    expect(writeText).toHaveBeenCalledWith(userText);
    act("user", "Edit and resend").click();
    await refresh();
    expect(el.querySelector<HTMLTextAreaElement>(".dockwrap textarea")!.value).toBe(userText);
    act("asst", "Retry").click();
    await refresh();
    const resent = conn.sent.some((x) => x.t === "submit" && x.text === userText) || [...el.querySelectorAll(".queue li")].some((l) => l.textContent!.includes(userText));
    expect(resent).toBe(true);
    expect(host.actions.map((a) => a.action)).toEqual(["copy", "edit", "retry"]);
    expect(host.actions.every((a) => a.turn.length > 0 && a.text === userText)).toBe(true);
  });
});

describe("orrery-chat variant=session (CloudApp-00)", () => {
  it("draws the lg input with a Send button, the footer line, the consent card with keys", async () => {
    const { el } = await mount("session");
    const comp = el.querySelector("kj-prompt-input.o-composer--row")!;
    expect([...comp.querySelectorAll("kj-button")].map((b) => b.textContent!.trim())).toEqual(["Send"]);
    expect(el.querySelector(".footer")!.textContent).toContain("41.2k tok · $0.38 · ctx 31%");
    const consent = el.querySelector("orrery-consent")!;
    expect(consent.classList.contains("o-consent--flat")).toBe(false);
    expect([...consent.querySelectorAll("kj-button")].map((b) => b.textContent!.trim())).toEqual(["Allow once", "Always allow", "Deny"]);
  });
});

describe("Attach a file in every look", () => {
  it("the Cloud session and the phone offer it too", async () => {
    for (const look of ["session", "phone"] as const) {
      const { el } = await mount(look, { frames: [] });
      expect(el.querySelector('kj-prompt-input button.o-composer__attach[title="Attach a file"]')).not.toBeNull();
      TestBed.resetTestingModule();
      document.body.innerHTML = "";
    }
  });
});

describe("orrery-chat variant=phone (PhoneApp-00)", () => {
  it("draws `/` Commands, the tap input, Send, the working bar with Stop and the meta line", async () => {
    const { el, conn, refresh } = await mount("phone");
    const comp = el.querySelector("kj-prompt-input.o-composer--tap")!;
    expect(comp.querySelector(".o-composer__lead")!.textContent!.trim()).toBe("/");
    expect(comp.querySelector(".o-composer__send")!.getAttribute("aria-label") ?? comp.querySelector(".o-composer__send button")!.getAttribute("aria-label")).toBe("Send");
    const bar = el.querySelector(".o-workbar")!;
    expect(bar.textContent).toContain("The agent is working");
    expect(bar.querySelector("kj-button")!.textContent!.trim()).toBe("Stop");
    expect(el.querySelector(".o-composer__foot")!.textContent).toBe("ctx 31%41.2k tok$0.38also in narut-desktop");
    expect(el.querySelector(".footer")).toBeNull();
    // the consent card keeps "Always" on the phone
    expect([...el.querySelectorAll("orrery-consent kj-button")].map((b) => b.textContent!.trim())).toContain("Always");
    (bar.querySelector("kj-button button") as HTMLButtonElement | null)?.click();
    await refresh();
    expect(conn.sent.some((x) => x.t === "cancel")).toBe(true);
  });

  it("the phone says Steer the agent… (the host's generic placeholder gives way)", async () => {
    const { el } = await mount("phone");
    expect(el.querySelector(".dockwrap textarea")!.getAttribute("placeholder")).toBe("Steer the agent…");
  });

  it("with no input node the phone still says Steer the agent…", async () => {
    const { el } = await mount("phone", { frames: [{ seq: 1, type: "RUN_STARTED", threadId: "s", runId: "t1" } as Frame] });
    expect(el.querySelector(".dockwrap textarea")!.getAttribute("placeholder")).toBe("Steer the agent…");
    expect(el.querySelector(".o-workbar")).not.toBeNull();
  });

  it("the `/` button asks the host for the commands sheet; a pick goes into the composer", async () => {
    const { el, host, refresh } = await mount("phone");
    (el.querySelector(".o-composer__lead button") as HTMLButtonElement).click();
    await refresh();
    expect(host.commands).toHaveLength(1);
    expect(host.commands[0]!.commands[0]).toEqual({ name: "/model", summary: "pick a model" });
    host.commands[0]!.pick("/model");
    await refresh();
    expect(el.querySelector<HTMLTextAreaElement>(".dockwrap textarea")!.value).toBe("/model ");
  });
});

describe("changedFiles", () => {
  it("lists the session's changed files with their diff lines, for the changes view", async () => {
    const { host } = await mount("session");
    const files = changedFiles(host.state()!.state());
    expect(files.map((f) => f.path)).toEqual(["api/routes/users.rs", "api/routes.rs"]);
    expect(files[0]!.lines[0]!.t).toBe("hunk");
    expect(files[0]!.lines.some((l) => l.t === "add" && typeof l.b === "number")).toBe(true);
    expect(files.every((f) => f.status === "A" || f.status === "M")).toBe(true);
    expect(host.state()!.changes().map((f) => f.path)).toEqual(files.map((f) => f.path));
  });
});

describe("orrery-chat review card (App-00 rv.has)", () => {
  const queue: ChatReview = {
    agent: "claude",
    note: "",
    files: [
      { path: "src/a.ts", rows: [{ id: "r1", line: "L12", text: "rename this" }, { id: "r2", line: "L20-24", text: "extract" }] },
      { path: "src/b.ts", rows: [{ id: "r3", line: "L3", text: "why?" }] },
    ],
  };

  it("draws nothing without a queue, and nothing for an empty one", async () => {
    const { el, host, refresh } = await mount("agent");
    expect(el.querySelector("orrery-review-card section")).toBeNull();
    host.review.set({ agent: "claude", note: "", files: [{ path: "src/a.ts", rows: [] }] });
    await refresh();
    expect(el.querySelector("orrery-review-card section")).toBeNull();
  });

  it("shows the queue above the composer: title, a row per comment, the note, Send review to <agent>, Discard", async () => {
    const { el, host, refresh } = await mount("agent");
    host.review.set(queue);
    await refresh();
    const card = el.querySelector("orrery-review-card section")!;
    expect(card.querySelector(".title")!.textContent).toBe("Review · 3 comments in 2 files");
    expect(card.querySelector(".sub")!.textContent).toBe("sent as one turn");
    expect([...card.querySelectorAll(".file")].map((f) => f.textContent!.trim())).toEqual(["src/a.ts", "src/b.ts"]);
    expect([...card.querySelectorAll(".ln")].map((l) => l.textContent)).toEqual(["L12", "L20-24", "L3"]);
    expect([...card.querySelectorAll<HTMLInputElement>(".row .field")].map((i) => i.value)).toEqual(["rename this", "extract", "why?"]);
    expect(card.querySelector<HTMLInputElement>(".note")!.placeholder).toBe("overall note (optional)");
    expect([...card.querySelectorAll(".acts kj-button")].map((b) => b.textContent!.trim())).toEqual(["Send review to claude", "Discard"]);
    // above the composer, in the dock
    const dock = el.querySelector(".dockwrap")!;
    expect(dock.contains(card)).toBe(true);
    expect(card.compareDocumentPosition(dock.querySelector(".input")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("edit, remove, note, send (with the note as typed) and discard reach the host", async () => {
    const { el, host, refresh } = await mount("agent");
    host.review.set({ ...queue, files: [queue.files[0]!] });
    await refresh();
    const card = el.querySelector("orrery-review-card section")!;
    const first = card.querySelector<HTMLInputElement>(".row .field")!;
    first.value = "rename it";
    first.dispatchEvent(new Event("change", { bubbles: true }));
    card.querySelectorAll<HTMLButtonElement>(".rm")[1]!.click();
    const note = card.querySelector<HTMLInputElement>(".note")!;
    note.value = "mind the tests";
    note.dispatchEvent(new Event("change", { bubbles: true }));
    card.querySelectorAll<HTMLElement>(".acts kj-button")[0]!.click();
    card.querySelectorAll<HTMLElement>(".acts kj-button")[1]!.click();
    expect(host.log).toEqual([
      ["edit", { id: "r1", text: "rename it" }],
      ["remove", "r2"],
      ["note", "mind the tests"],
      ["send", "mind the tests"],
      ["discard", null],
    ]);
  });
});
