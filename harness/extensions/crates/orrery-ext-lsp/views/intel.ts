// The language server's side of the Editor, shared by its two drawings (panel.tsx in the terminal, desktop.tsx):
// diagnostics after each read and save, hover at the caret, go to definition, references, the file's outline, a
// search of the project's symbols, and which server serves the file. Each answer comes from this extension's own
// process (`view.call`); the drawings only show these signals and call these actions.
//
// Keys (bound by the view with its own): ctrl+k then i hover · f12 definition (the Editor's own key, and a
// Mod-click) · shift+f12 references · ctrl+shift+o outline · ctrl+t project symbols · while a list is open, ↑/↓
// move, enter opens (in the terminal; on the desktop a click), esc closes it.

import { run, type Result } from "@getorrery/app";
import { cleanup, effect, keymap, signal, untracked } from "@getorrery/app/ui";
import {
  definitionAt,
  diagnose,
  diagnosticsLine,
  hoverAt,
  outline,
  placeText,
  problem,
  referencesAt,
  samePath,
  searchSymbols,
  statusOf,
  statusText,
  symbolsOf,
  type Answer,
  type Caret,
  type Diagnostic,
  type Place,
  type Status,
  type Sym,
} from "./editor";

export type Side = "outline" | "references" | "search";
/** A row of the open list: `group` starts a new heading (the outline's kinds). */
export type Entry = { text: string; note: string; group?: string; go: () => void };

export interface IntelInput {
  path: () => string | undefined;
  /** The project folder the server starts in: the agent's. */
  root: () => string;
  /** Over 2 MB: nothing is asked. */
  large: () => boolean;
  caret: () => Caret | undefined;
  /** Put the caret there, in this file. */
  goto: (c: Caret) => void;
  /** An open list takes ↑/↓ and enter from the text (the terminal: no pointer to click it with). */
  listKeys: boolean;
}

const LARGE_TEXT = "Over 2 MB: the language server is not asked about this file.";
const say = (r: { why: string; fix: string }) => [r.why, r.fix].filter(Boolean).join(" ");
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export function intel(o: IntelInput) {
  const status = signal<Answer<Status> | undefined>(undefined);
  /** The diagnostics line; `undefined` while asked. */
  const said = signal<string | undefined>(undefined);
  const diagnostics = signal<Diagnostic[]>([]);
  /** The hover card's text: `undefined` closed, `"…"` asked. */
  const hover = signal<string | undefined>(undefined);
  /** What the last action said when it opened nothing (no definition, a refusal). */
  const note = signal("");
  const side = signal<Side | null>(null);
  /** The outline's filter, or the project search's text. */
  const query = signal("");
  const selected = signal(0);
  const symbols = signal<Answer<Sym[]> | undefined>(undefined);
  const refs = signal<Answer<Place[]> | undefined>(undefined);
  const found = signal<Answer<Sym[]> | undefined>(undefined);
  const armed = signal(false);
  let searchGen = 0;

  const caretOr = (): Caret => o.caret() ?? { line: 0, column: 0 };
  const refreshStatus = async (p: string) => {
    const s = await statusOf(p, o.root());
    if (o.path() === p) status.set(s);
  };
  /** `work`, with the status asked each second while it runs: a slow first answer says starting or indexing. */
  async function watching<T>(p: string, work: Promise<T>): Promise<T> {
    let done = false;
    void (async () => {
      while (!done) {
        await wait(1000);
        if (!done && o.path() === p) await refreshStatus(p);
      }
    })();
    try {
      return await work;
    } finally {
      done = true;
      void refreshStatus(p);
    }
  }
  /** The file to ask about, or why not. */
  const target = (): string | undefined => {
    const p = o.path();
    if (p && o.large()) {
      note.set(LARGE_TEXT);
      return undefined;
    }
    return p;
  };

  /** After each read and save: the diagnostics, the status, and the outline when it is open. */
  async function check(p: string) {
    if (o.large()) {
      diagnostics.set([]);
      return said.set(`No diagnostics: ${LARGE_TEXT}`);
    }
    said.set(undefined);
    const d = await watching(p, diagnose(p, o.root()));
    if (o.path() !== p) return;
    diagnostics.set(d.ok ? d.items : []);
    said.set(d.ok ? diagnosticsLine(d.items) : `No diagnostics: ${d.why} ${d.fix}`);
    if (untracked(side) === "outline") void loadOutline(p);
  }

  async function showHover() {
    const p = target();
    if (!p) return;
    hover.set("…");
    const r = await watching(p, hoverAt(p, o.root(), caretOr()));
    if (o.path() !== p) return;
    hover.set(r.ok ? r.value || "The language server knows nothing about the symbol at the caret." : say(r));
  }

  /** Go to a place: the caret moves in this file; another file opens in Files at its line. */
  function open(to: { path: string; line: number; character: number }) {
    const p = o.path();
    if (p && samePath(to.path, p)) return o.goto({ line: to.line, column: to.character });
    void run("open-file", [to.path, o.root(), String(to.line + 1)]).then((r: Result<unknown>) => {
      if (!r.ok) note.set(say(problem(r, "")));
    });
  }

  async function definition(at: Caret = caretOr()) {
    const p = target();
    if (!p) return;
    note.set("Looking for the definition…");
    const r = await watching(p, definitionAt(p, o.root(), at));
    if (o.path() !== p) return;
    if (!r.ok) return note.set(say(r));
    if (!r.value[0]) return note.set("No definition found at the caret.");
    note.set("");
    open(r.value[0]);
  }

  async function references() {
    const p = target();
    if (!p) return;
    show("references");
    refs.set(undefined);
    const r = await watching(p, referencesAt(p, o.root(), caretOr()));
    if (o.path() === p) refs.set(r);
  }

  async function loadOutline(p: string) {
    const r = await watching(p, symbolsOf(p, o.root()));
    if (o.path() === p) symbols.set(r);
  }

  function show(s: Side) {
    side.set(s);
    selected.set(0);
    if (s !== "references") query.set("");
  }

  function toggleOutline() {
    if (untracked(side) === "outline") return side.set(null);
    const p = target();
    if (!p) return;
    show("outline");
    symbols.set(undefined);
    void loadOutline(p);
  }

  function openSearch() {
    if (!target()) return;
    show("search");
    found.set(undefined);
  }

  /** The search box's text: the outline filters at once; the project search asks after a pause in typing. */
  function type(text: string) {
    query.set(text);
    selected.set(0);
    if (untracked(side) !== "search") return;
    const g = ++searchGen;
    const p = o.path();
    if (!p || !text.trim()) return found.set(undefined);
    void wait(300).then(async () => {
      if (g !== searchGen) return;
      found.set(undefined);
      const r = await watching(p, searchSymbols(p, o.root(), text.trim()));
      if (g === searchGen) found.set(r);
    });
  }

  /** The rows of the open list. */
  function entries(): Entry[] {
    const s = side();
    const root = o.root();
    const p = o.path() ?? "";
    if (s === "outline") {
      const r = symbols();
      if (!r?.ok) return [];
      return outline(r.value, query()).flatMap((g) =>
        g.items.map((x, i) => ({
          group: i === 0 ? g.kind : undefined,
          text: x.name,
          note: `${x.container ? `${x.container} · ` : ""}${x.line + 1}`,
          go: () => o.goto({ line: x.line, column: x.character }),
        })),
      );
    }
    if (s === "references") {
      const r = refs();
      if (!r?.ok) return [];
      return r.value.map((x) => ({ text: placeText(root, x), note: "", go: () => open(x) }));
    }
    if (s === "search") {
      const r = found();
      if (!r?.ok) return [];
      return r.value.map((x) => ({
        text: x.name,
        note: `${x.kind} · ${placeText(root, { path: x.path ?? p, line: x.line })}`,
        go: () => open({ path: x.path ?? p, line: x.line, character: x.character }),
      }));
    }
    return [];
  }

  /** What the open list says instead of rows: asked, empty, or why not. */
  function listState(): string | undefined {
    const s = side();
    const r = s === "outline" ? symbols() : s === "references" ? refs() : s === "search" ? found() : undefined;
    if (s === "search" && !query().trim()) return "Type a part of a name.";
    if (!r) return s === "references" ? "Looking for references…" : "Asking the language server…";
    if (!r.ok) return say(r);
    if (entries().length) return undefined;
    if (s === "outline") return query().trim() ? `No symbol holds “${query()}”.` : "No symbols in this file.";
    if (s === "references") return "No references at the caret.";
    return `No symbol matches “${query()}”.`;
  }

  /** esc: the hover card, then the list. False when nothing was open. */
  function close(): boolean {
    if (untracked(hover) !== undefined) {
      hover.set(undefined);
      return true;
    }
    if (untracked(side)) {
      side.set(null);
      return true;
    }
    return false;
  }

  function pick(i: number) {
    const e = entries()[i];
    if (!e) return;
    selected.set(i);
    e.go();
    if (untracked(side) !== "outline") side.set(null);
  }

  // A key sequence: nsh binds one keystroke, so ctrl+k arms i for a moment.
  effect(() => {
    if (!armed()) return;
    const t = setTimeout(() => armed.set(false), 1500);
    cleanup(() => clearTimeout(t));
    cleanup(keymap.bind("i", () => (armed.set(false), void showHover()), { when: "always" }));
  });
  // While a list is open it has the arrows and enter.
  effect(() => {
    if (!o.listKeys || !side()) return;
    cleanup(
      keymap.bind(
        {
          up: () => selected.update((i) => Math.max(0, i - 1)),
          down: () => selected.update((i) => Math.min(untracked(entries).length - 1, i + 1)),
          enter: () => pick(untracked(selected)),
        },
        { when: "always" },
      ),
    );
  });

  /** The view's own keys, to bind with its others. */
  const bindings: Record<string, () => void> = {
    "ctrl+k": () => armed.set(true),
    "shift+f12": () => void references(),
    "ctrl+shift+o": toggleOutline,
    "ctrl+t": openSearch,
  };

  return {
    status,
    said,
    diagnostics,
    hover,
    note,
    side,
    query,
    selected,
    statusLine: () => statusText(status(), o.large()),
    check,
    showHover,
    definition,
    references,
    toggleOutline,
    openSearch,
    type,
    entries,
    listState,
    pick,
    close,
    goto: o.goto,
    bindings,
  };
}

export type Intel = ReturnType<typeof intel>;
