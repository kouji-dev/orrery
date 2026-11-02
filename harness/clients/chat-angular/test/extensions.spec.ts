/**
 * `/extensions` in the chat (decision 0101 §3): every state of the shared
 * props fixture (`conformance/design/props/extensions.json`, the one ratatui
 * and Ink snapshot) is drawn, and the keys and clicks send the intents the
 * host reads (`filter`, `search`, `retry`, `view`, `choose`, `act`, `close`),
 * decision 0107: the search box on top, the focus, the marks, the batch.
 */

import { readFileSync } from "node:fs";
import { join } from "node:path";

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { UiDoc } from "@getorrery/protocol";

import { type ChatConnection, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { Script } from "./script";
import { FIXTURES, MARK, settle } from "./fixtures";

const fixture = JSON.parse(readFileSync(join(FIXTURES, "design", "props", "extensions.json"), "utf8")) as {
  base: Record<string, unknown>;
  states: Record<string, Record<string, unknown>>;
};
const state = (name: string) => ({ ...fixture.base, ...fixture.states[name] });

function screen(props: object): UiDoc {
  return {
    root: "root",
    nodes: {
      root: { type: "layout", mode: "fullscreen", children: ["thread", "overlay", "input", "footer"] },
      thread: { type: "thread", children: [] },
      overlay: { type: "overlay", children: ["extensions"] },
      extensions: { type: "element", el: "extensions", props },
      input: { type: "input", mode: "answer", placeholder: "", hint: "tab filter · / search · enter details · esc close" },
      footer: { type: "footer", model: null },
    },
  } as unknown as UiDoc;
}

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

const attached: HTMLElement[] = [];

async function mount(props: object) {
  const conn = new FixtureConnection(new Script().anim(MARK).ui(screen(props)).frames);
  const f = TestBed.createComponent(Host);
  document.body.appendChild(f.nativeElement as HTMLElement);
  attached.push(f.nativeElement as HTMLElement);
  f.componentInstance.connection.set(conn);
  f.detectChanges();
  await settle();
  f.detectChanges();
  const el = (f.nativeElement as HTMLElement).querySelector<HTMLElement>("orrery-extensions")!;
  expect(el, "the extensions element is drawn").not.toBeNull();
  return { conn, el, fixture: f };
}
const mountWith = (name: string) => mount(state(name));

afterEach(() => {
  for (const h of attached.splice(0)) h.remove();
  TestBed.resetTestingModule();
});

const text = (el: Element) => (el.textContent ?? "").replace(/\s+/g, " ");
const names = (el: Element) => [...el.querySelectorAll(".row .name")].map((n) => n.textContent!.trim());
const ui = (action: string, value: unknown) => ({ t: "ui", node: "extensions", action, value });
const rowOf = (el: Element, id: string) => el.querySelector<HTMLElement>(`.row[data-id="${id}"]`)!;
const tabs = (el: Element) => [...el.querySelectorAll<HTMLElement>("kj-tab [role=tab]")];
const press = (target: Element, key: string, shiftKey = false) =>
  target.dispatchEvent(new KeyboardEvent("keydown", { key, shiftKey, bubbles: true, cancelable: true }));

describe("every state of the fixture draws", () => {
  it("covers each state the fixture has", () => {
    // A state added to the fixture must be drawn here too.
    expect(Object.keys(fixture.states).sort()).toEqual(
      ["default", "details", "disabled", "empty", "error", "filter installed", "filter updates", "focused", "loading", "nothing installed", "offline", "offline nothing cached", "processes", "provider missing", "search", "search focused", "filters focused", "marked", "batch"].sort(),
    );
  });

  it("default: the rows with their marks in glyphs and words, filters, roles and totals", async () => {
    const { el } = await mount(state("default"));
    expect(names(el)).toEqual(["ci-watch", "mail", "anthropic", "git", "ratatui", "session-sqlite", "jira", "buildgraph", "changelog", "ollama"]);
    const marks = [...el.querySelectorAll(".row .mk")];
    expect(marks.map((m) => m.textContent)).toEqual(["↑", "↑", "●", "●", "●", "●", "○", "○", "○", "○"]);
    expect(marks.map((m) => m.getAttribute("aria-label"))).toEqual([
      "update available",
      "update available, unloaded",
      "installed",
      "installed",
      "installed",
      "installed",
      "not installed",
      "not installed",
      "not installed",
      "not installed",
    ]);
    expect(el.querySelector(".row .up")!.textContent).toContain("↑ 1.3.0");
    expect(el.querySelector(".row .sub")!.textContent).toBe("ui, tools · by acme · CI runs in a pane, and tools to read them.");
    expect(el.querySelector(".row .ver")!.textContent).toBe("(1.2.0)");
    // The search box is always there, empty, under the filters and above the rows.
    expect(el.querySelector<HTMLInputElement>(".search input")!.value).toBe("");
    expect(el.querySelector(".bar")!.compareDocumentPosition(el.querySelector(".search")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(el.querySelector(".search")!.compareDocumentPosition(el.querySelector(".rows")!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect([...el.querySelectorAll("kj-tab")].map((t) => text(t).trim())).toEqual(["All 10", "Installed 6", "Updates 2"]);
    expect(text(el.querySelector(".roles")!)).toContain("session store session-sqlite");
    expect(text(el)).toContain("10 listed · 6 installed · 2 updates · 1 unloaded");
    expect(el.querySelector('.row[aria-selected="true"] .name')!.textContent).toBe("ci-watch");
  });

  it("focused: the cursor's row is selected", async () => {
    const { el } = await mount(state("focused"));
    expect(el.querySelector('.row[aria-selected="true"] .name')!.textContent).toBe("git");
  });

  it("disabled: an unloaded row is dimmed and says so", async () => {
    const { el } = await mount(state("disabled"));
    const row = el.querySelectorAll(".row")[1]!;
    expect(row.classList).toContain("dim");
    expect(row.getAttribute("aria-selected")).toBe("true");
    expect(row.querySelector(".ver")!.textContent).toBe("(0.4.0 · unloaded)");
  });

  it("loading: a spinner, the installed rows, and — for what the list does not know", async () => {
    const { el } = await mount(state("loading"));
    expect(el.querySelector("kj-spinner")).not.toBeNull();
    expect(text(el)).toContain("fetching the list from orrery-releases");
    expect([...el.querySelectorAll("kj-tab")].map((t) => text(t).trim())).toEqual(["All —", "Installed 6", "Updates —"]);
    expect(names(el)).toHaveLength(6);
  });

  it("error: the copy's age, the reason, and Retry sends retry", async () => {
    const { el, conn } = await mount(state("error"));
    expect(text(el)).toContain("The list failed: HTTP 503 · showing the copy from 2h ago");
    expect(text(el.querySelector(".head")!)).toContain("list from 2h ago");
    el.querySelector<HTMLElement>("kj-alert kj-button")!.click();
    expect(conn.sent).toContainEqual(ui("retry", null));
  });

  it("offline: the copy from before, no retry", async () => {
    const { el } = await mount(state("offline"));
    expect(text(el)).toContain("offline · showing the list from 2h ago · installing and updating need the network");
    expect(el.querySelector("kj-alert")).toBeNull();
  });

  it("offline nothing cached: no list, the fix, and r retries", async () => {
    const { el, conn } = await mount(state("offline nothing cached"));
    expect(text(el)).toContain("No list: offline, and no copy cached yet.");
    expect(text(el)).toContain("orrery install <source> needs no list");
    expect(text(el.querySelector(".head")!)).toContain("offline");
    press(el.querySelector(".row")!, "r");
    expect(conn.sent).toContainEqual(ui("retry", null));
  });

  it("empty: what to do when the search matches nothing", async () => {
    const { el } = await mount(state("empty"));
    expect(names(el)).toEqual([]);
    expect(text(el)).toContain('Nothing matches "kubernetes" in names, descriptions, authors, tags or kinds.');
    expect(text(el)).toContain("Esc clears the search.");
    expect(text(el.querySelector(".search")!)).toContain("0 of 10");
  });

  it("search: the field holds the query and each key sends the whole query", async () => {
    const { el, conn } = await mount(state("search"));
    const box = el.querySelector<HTMLInputElement>(".search input")!;
    expect(box.value).toBe("mcp");
    expect(names(el)).toEqual(["jira"]);
    expect(text(el.querySelector(".search")!)).toContain("1 of 10");
    box.value = "mcp-x";
    box.dispatchEvent(new Event("input", { bubbles: true }));
    expect(conn.sent).toContainEqual(ui("search", "mcp-x"));
    // Typed keys are the query's, never the list's.
    press(box, "p");
    expect(conn.sent).not.toContainEqual(ui("view", null));
  });

  it("filter installed and filter updates: the filter is on and its rows are shown", async () => {
    const inst = await mount(state("filter installed"));
    expect(inst.el.querySelector('kj-tab [aria-selected="true"]')?.textContent).toContain("Installed");
    expect(names(inst.el)).toHaveLength(6);
    TestBed.resetTestingModule();
    const up = await mount(state("filter updates"));
    expect(names(up.el)).toEqual(["ci-watch", "mail"]);
    expect(text(up.el)).toContain("2 updates · built-ins update with Orrery (/update)");
  });

  it("search focused and filters focused: the keys start where the host says", async () => {
    const s = await mount(state("search focused"));
    expect(document.activeElement).toBe(s.el.querySelector(".search input"));
    expect(s.el.getAttribute("data-focus")).toBe("search");
    TestBed.resetTestingModule();
    const f = await mount(state("filters focused"));
    expect(document.activeElement).toBe(tabs(f.el)[0]);
    expect(f.el.getAttribute("data-focus")).toBe("filters");
  });

  it("marked: the marked rows are checked and the footer counts them", async () => {
    const { el } = await mount(state("marked"));
    const checked = [...el.querySelectorAll<HTMLElement>(".row")].filter((r) => r.dataset["marked"] === "true").map((r) => r.dataset["id"]);
    expect(checked).toEqual(["jira", "buildgraph"]);
    expect(text(el.querySelector(".acts")!)).toContain("2 selected · Esc clears");
  });

  it("batch: a line per extension with its step, the fix on a failure, the summary", async () => {
    const { el } = await mount(state("batch"));
    const items = [...el.querySelectorAll<HTMLElement>(".batch li")];
    expect(items.map((li) => li.dataset["state"])).toEqual(["done", "failed", "running"]);
    expect(text(items[0]!).replace(/ /g, "")).toContain("✓jira·installed");
    expect(text(items[1]!).replace(/ /g, "")).toContain("✗buildgraph·verify");
    expect(text(items[1]!)).toContain("The checksum differs from the list: r retries the list, then i again.");
    expect(items[2]!.querySelector("kj-spinner")).not.toBeNull();
    expect(text(el.querySelector(".summary")!)).toBe("1 installed · 1 failed · 1 running");
  });

  it("an empty Updates filter says every extension is current", async () => {
    const { el } = await mount({ ...state("filter updates"), rows: [] });
    expect(text(el)).toContain("No updates: every installed extension is on its listed version.");
  });

  it("provider missing: the role is marked and the fix is said", async () => {
    const { el } = await mount(state("provider missing"));
    expect(text(el.querySelector(".roles .err")!)).toContain("provider none");
    expect(text(el)).toContain("No provider is installed: Orrery cannot answer until one is.");
  });

  it("nothing installed: where extensions go and how to add one", async () => {
    const { el } = await mount(state("nothing installed"));
    expect(text(el)).toContain("No extensions in ~/.orrery/extensions or .orrery/extensions");
    expect(text(el)).toContain("orrery install <source>");
    expect(el.querySelector(".roles")).toBeNull();
  });

  it("details: each fact, the dim ones dim, and Back sends close", async () => {
    const { el, conn } = await mount(state("details"));
    expect(el.getAttribute("data-view")).toBe("detail");
    expect(el.querySelector(".title")!.textContent).toBe("jira");
    expect([...el.querySelectorAll(".facts dt")].map((d) => d.textContent)).toEqual(["version", "kinds", "about", "source", "repository"]);
    expect(el.querySelectorAll(".facts dd")[4]!.classList).toContain("muted");
    expect(el.querySelector(".fix")).toBeNull();
    el.querySelector<HTMLElement>(".head kj-button")!.click();
    expect(conn.sent).toContainEqual(ui("close", null));
  });

  it("a failed row's details name the command that shows why", async () => {
    const d = state("details");
    const { el } = await mount({ ...d, detail: { ...(d["detail"] as object), failed: true } });
    expect(text(el.querySelector(".fix")!)).toContain("orrery ext show jira");
  });

  it("processes: one row per process; a click asks for its details, p goes back", async () => {
    const { el, conn } = await mount(state("processes"));
    expect(el.getAttribute("data-view")).toBe("processes");
    const rows = [...el.querySelectorAll<HTMLElement>(".procs .row")];
    expect(rows.map((r) => [...r.children].map((c) => c.textContent))).toEqual([
      ["100", "kernel", "31.0 MB", "0.4%", "12m05s", "session-sqlite"],
      ["4120", "python", "18.0 MB", "0.0%", "12m01s", "ci-watch"],
    ]);
    expect(text(el)).toContain("6 extensions · 5 running · 49.0 MB");
    rows[1]!.click();
    press(rows[0]!, "p");
    expect(conn.sent).toEqual([ui("choose", 1), ui("view", null)]);
  });

  it("escapes what the host sends: markup in a row is text", async () => {
    const { el } = await mount({ ...state("default"), rows: [{ id: "<img src=x onerror=alert(1)>", installed: false, subtitle: "<b>x</b>" }] });
    expect(el.querySelector("img, .sub b")).toBeNull();
    expect(names(el)).toEqual(["<img src=x onerror=alert(1)>"]);
  });
});

describe("the list's keys and clicks", () => {
  it("opens with the cursor's row focused; Tab, p, Enter and Esc send their intents", async () => {
    const { conn } = await mount(state("default"));
    const row = document.activeElement as HTMLElement;
    expect(row.querySelector(".name")?.textContent).toBe("ci-watch");
    press(row, "Tab");
    press(row, "p");
    row.click(); // Enter on a focused button is its click
    press(row, "Escape");
    expect(conn.sent).toEqual([ui("filter", "installed"), ui("view", null), ui("choose", 0), ui("close", null)]);
  });

  it("Shift+Tab and r without a failed list are left alone", async () => {
    const { el, conn } = await mount(state("default"));
    const row = el.querySelector(".row")!;
    expect(press(row, "Tab", true)).toBe(true);
    press(row, "r");
    expect(conn.sent).toEqual([]);
  });

  it("↑↓ and j k move between rows; ↑ on the first row goes to the search box, ↑ again to the filters, ↓ back", async () => {
    const { el } = await mount(state("default"));
    const name = () => document.activeElement?.querySelector(".name")?.textContent;
    press(document.activeElement!, "ArrowDown");
    expect(name()).toBe("mail");
    press(document.activeElement!, "j");
    expect(name()).toBe("anthropic");
    press(document.activeElement!, "k");
    press(document.activeElement!, "ArrowUp");
    expect(name()).toBe("ci-watch");
    press(document.activeElement!, "ArrowUp");
    expect(document.activeElement).toBe(el.querySelector(".search input"));
    press(document.activeElement!, "ArrowUp");
    expect(document.activeElement).toBe(tabs(el)[0]);
    press(document.activeElement!, "ArrowDown");
    expect(document.activeElement).toBe(el.querySelector(".search input"));
    press(document.activeElement!, "ArrowDown");
    expect(name()).toBe("ci-watch");
    // Down from the last row wraps to the first.
    rowOf(el, "ollama").focus();
    press(document.activeElement!, "ArrowDown");
    expect(name()).toBe("ci-watch");
  });

  it("on the filters ←→ and Tab switch by name and wrap; Enter goes to the list", async () => {
    const { el, conn } = await mount(state("filters focused"));
    press(document.activeElement!, "ArrowRight");
    expect(document.activeElement).toBe(tabs(el)[1]);
    press(document.activeElement!, "Tab");
    press(document.activeElement!, "Tab");
    press(document.activeElement!, "ArrowLeft");
    // One intent per key: the tab selects itself on focus, the roving keys are swallowed.
    expect(conn.sent.map((m) => (m as { value: unknown }).value)).toEqual(["installed", "updates", "all", "updates"]);
    press(document.activeElement!, "Enter");
    expect(document.activeElement?.classList).toContain("row");
  });

  it("on the list ←→ switch the filter without leaving it", async () => {
    const { conn } = await mount(state("default"));
    const row = document.activeElement!;
    press(row, "ArrowRight");
    press(row, "ArrowLeft");
    expect(conn.sent).toEqual([ui("filter", "installed"), ui("filter", "updates")]);
    expect(document.activeElement).toBe(row);
  });

  it("the search box: typing is its own; Esc empties then leaves; ↑ filters, ↓ the list; no / shortcut", async () => {
    const { el, conn } = await mount(state("search"));
    const box = el.querySelector<HTMLInputElement>(".search input")!;
    press(document.activeElement!, "/");
    expect(conn.sent).toEqual([]);
    box.focus();
    press(box, "r");
    press(box, "j");
    press(box, " ");
    press(box, "i");
    press(box, "/");
    press(box, "ArrowLeft");
    expect(conn.sent).toEqual([]);
    // Esc with a query empties it and stays; with none it leaves for the list.
    press(box, "Escape");
    expect(conn.sent).toEqual([ui("search", "")]);
    expect(box.value).toBe("");
    expect(document.activeElement).toBe(box);
    press(box, "ArrowUp");
    expect(document.activeElement).toBe(tabs(el)[0]);
    press(document.activeElement!, "ArrowDown");
    expect(document.activeElement).toBe(box);
    press(box, "ArrowDown");
    expect(document.activeElement?.classList).toContain("row");
  });

  it("Esc in an empty search box leaves for the list", async () => {
    const { el } = await mount(state("search focused"));
    const box = el.querySelector<HTMLInputElement>(".search input")!;
    press(box, "Escape");
    expect(document.activeElement?.classList).toContain("row");
  });

  it("tolerates null for every optional field the host may send", async () => {
    const nulls = { query: null, cursor: null, focus: null, marked: null, batch: { items: [{ id: "git", step: null, state: null, fix: null }], summary: null }, list: null, counts: null, roles: null, detail: null, procs: null, totals: null };
    const rows = [{ id: "git", name: null, version: null, kinds: null, author: null, description: null, update: null, installed: null, loaded: null, builtin: null, failed: null, subtitle: null }];
    const { el } = await mount({ ...nulls, rows });
    expect(names(el)).toEqual(["git"]);
    expect(el.querySelectorAll(".batch li")).toHaveLength(1);
    expect(el.querySelector(".summary")).toBeNull();
  });

  it("Space marks the focused row; i acts on the marks, else the row; Esc clears the marks before it closes", async () => {
    const { el, conn, fixture: f } = await mountWith("default");
    const git = rowOf(el, "git");
    git.focus();
    press(git, " ");
    f.detectChanges();
    const ck = (id: string) => rowOf(el, id).dataset["marked"];
    expect([ck("git"), ck("mail")]).toEqual(["true", "false"]);
    press(git, "Escape");
    f.detectChanges();
    expect(conn.sent).toEqual([]);
    expect(ck("git")).toBe("false");
    // Two marks, then an act: they are spent.
    press(git, " ");
    press(git, "ArrowDown");
    press(document.activeElement!, " ");
    press(document.activeElement!, "i");
    f.detectChanges();
    expect(conn.sent).toEqual([ui("act", { do: "install", ids: ["git", "ratatui"] })]);
    expect(ck("git")).toBe("false");
    // No marks: the focused row.
    rowOf(el, "mail").focus();
    press(document.activeElement!, "u");
    press(document.activeElement!, "x");
    press(document.activeElement!, "l");
    expect(conn.sent.slice(1)).toEqual([
      ui("act", { do: "update", ids: ["mail"] }),
      ui("act", { do: "remove", ids: ["mail"] }),
      ui("act", { do: "load", ids: ["mail"] }),
    ]);
  });

  it("the buttons act as the keys do", async () => {
    const { el, conn } = await mount(state("marked"));
    const btn = (w: string) => [...el.querySelectorAll<HTMLElement>(".acts kj-button")].find((b) => text(b).includes(w))!;
    btn("Install").click();
    expect(conn.sent).toEqual([ui("act", { do: "install", ids: ["jira", "buildgraph"] })]);
  });

  it("a click on the checkbox marks the row and does not open it", async () => {
    const { el, conn, fixture: f } = await mountWith("default");
    rowOf(el, "git").querySelector<HTMLElement>("kj-checkbox [role=checkbox]")!.click();
    f.detectChanges();
    expect(rowOf(el, "git").dataset["marked"]).toBe("true");
    expect(conn.sent).toEqual([]);
  });

  it("Enter on a row sends its details", async () => {
    const { el, conn } = await mount(state("default"));
    press(rowOf(el, "git"), "Enter");
    expect(conn.sent).toEqual([ui("choose", 3)]);
  });

  it("a filter tab clicked sends it by name", async () => {
    const { el, conn } = await mount(state("default"));
    el.querySelectorAll<HTMLElement>("kj-tab button")[2]!.click();
    expect(conn.sent).toEqual([ui("filter", "updates")]);
  });
});
