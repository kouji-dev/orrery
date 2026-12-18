// What an agent can do with a web page (decisions 0186, 0188): described, exposed actions, `orrery command run browser.<id>`.
// Registered by `open.tsx`, which the app always loads, so a call finds them with no page open. The page itself lives in
// another VM (`page.tsx`, one per pane): this asks it through the extension's shared values, one mailbox per pane:
//   web:state:<pane>  the page publishes: url, title, loading, error, back, forward, visits
//   web:cmd:<pane>    this asks: { n, op, arg }
//   web:ans:<pane>    the page answers: { n, ok, error? }
//
// Limits: a page answers only while its VM runs (a closed pane has none): a call times out after 10 s saying so; the
// actions move the page, they never read its content; `go`, `back`, `forward` and `reload` answer when the page took
// the order, not when it finished loading: read `current` for `loading` and `error`.
import { agents, closeSelf, command, desk, notify, openUrl, setShared, shared, type Action, type Caller } from "@getorrery/app";
import { hasOtherScheme, isLocal, toUrl, type Seen } from "./address";

export const KIND = "browser:page";
/** What a page publishes under `web:state:<pane>`. */
export interface PageState {
  url: string;
  title: string;
  loading: boolean;
  error: string;
  back: boolean;
  forward: boolean;
  visits: Seen[];
}
export interface Cmd {
  n: string;
  op: "go" | "back" | "forward" | "reload";
  arg: string;
}
export interface Ans {
  n: string;
  ok: boolean;
  error?: string;
}
export const keys = (pane: string) => ({ state: `web:state:${pane}`, cmd: `web:cmd:${pane}`, ans: `web:ans:${pane}` });

const WAIT = 10_000;
const page = { type: "string", optional: true, description: "A page id from open-page or pages. Default: the page beside your session." } as const;
const session = { type: "string", optional: true, description: "The session to open beside. Default: the session that runs this." } as const;
const id = { page: "string" } as const;

/** Every action, as `orrery.toml` writes it (`[action.<id>]` under `browser.`): the two must agree, a test checks it. */
export const actions: Action[] = [
  { id: "browser.open-page", title: "Open a web page beside a session", exposed: true,
    description: "Opens a web page, or a file or folder of this computer, in a new pane beside a session, and returns its page id.",
    input: { url: { type: "string", description: "An http(s) address, localhost:3000, or an absolute path, ~/path or file:// address." }, session },
    returns: { page: "string", url: "string" } },
  { id: "browser.go", title: "Go to an address in a web page", exposed: true,
    description: "Navigates an open web page to an address or a local file, and returns once the page took the order.",
    input: { url: { type: "string", description: "An http(s) address, localhost:3000, or an absolute path, ~/path or file:// address." }, page },
    returns: { page: "string", url: "string" } },
  { id: "browser.back", title: "Go back in a web page", exposed: true,
    description: "Goes one page back in an open web page's history; refused when there is nothing to go back to.",
    input: { page }, returns: { ...id, url: "string" } },
  { id: "browser.forward", title: "Go forward in a web page", exposed: true,
    description: "Goes one page forward in an open web page's history; refused when there is nothing to go forward to.",
    input: { page }, returns: { ...id, url: "string" } },
  { id: "browser.reload", title: "Reload a web page", exposed: true,
    description: "Reloads an open web page, or serves a local file again after it failed.",
    input: { page }, returns: { ...id, url: "string" } },
  { id: "browser.pages", title: "List open web pages", exposed: true,
    description: "Lists every open web page with its page id, address and title.",
    returns: { pages: "array" } },
  { id: "browser.current", title: "Read a web page's address and title", exposed: true,
    description: "Returns an open web page's address, title, whether it is loading and why its last load failed.",
    input: { page }, returns: { ...id, url: "string", title: "string", loading: "boolean", error: "string" } },
  { id: "browser.close", title: "Close a web page", exposed: true,
    description: "Closes an open web page's pane.",
    input: { page }, returns: id },
  { id: "browser.open-in-browser", title: "Open a web page in the system browser", exposed: true,
    description: "Opens an open web page's address in the person's own browser; a file of this computer cannot be.",
    input: { page }, returns: { url: "string" } },
  { id: "browser.history", title: "List the pages a web page visited", exposed: true,
    description: "Lists the pages an open web page visited since it opened (12 at most, newest first) with their titles.",
    input: { page }, returns: { visits: "array" } },
];
const by = (name: string) => actions.find((a) => a.id === `browser.${name}`)!;

/** A failed `Result` as the sentence a person or agent reads. */
function why(r: { ok: false } & Record<string, any>): string {
  return r.refused ? `${r.refused.why}: ${r.refused.fix}` : String(r.error);
}
/**
 * The terminal pane of a session. A caller's session is its terminal's id (`ORRERY_SESSION`), a pane's is the
 * session's name: the id is looked up among the agents first, and a name given by hand is taken as it is.
 */
function paneOf(session: string | undefined) {
  if (!session) return undefined;
  const name = agents().find((a) => a.id === session)?.name ?? session;
  return desk.findPanes({ kind: "terminal", session: name })[0];
}
/** The terminal pane of a session, else the focused pane. */
function anchor(from: string | undefined) {
  const own = paneOf(from);
  const at = own ?? desk.panes().find((p) => p.focused);
  if (!at) throw new Error("No pane to open a page beside: open a session in the app, then run it again");
  return at;
}
/** The page an action means: the one named, else one in the asking session's tab, else the focused one, else the first. */
function pick(named: string | undefined, caller: Caller): string {
  const all = desk.findPanes({ kind: KIND });
  if (named) {
    if (!all.some((p) => p.id === named)) throw new Error(`No web page \`${named}\` is open: run browser.pages to list them, or browser.open-page to open one`);
    return named;
  }
  if (!all.length) throw new Error("No web page is open: run browser.open-page with a url first");
  const tab = paneOf(caller.session)?.tab;
  const here = all.filter((p) => p.tab === tab);
  return (here.find((p) => p.focused) ?? here[0] ?? all.find((p) => p.focused) ?? all[0]).id;
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const dead = (pane: string) => new Error(`Web page \`${pane}\` did not answer in ${WAIT / 1000} s: focus its pane or open it again, then run it again`);
/** What the page published; waits for the first one of a page just opened. */
async function stateOf(pane: string): Promise<PageState> {
  for (const end = Date.now() + WAIT; Date.now() < end; await sleep(25)) {
    const s = shared<PageState>(keys(pane).state);
    if (s) return s;
  }
  throw dead(pane);
}
let seq = 0;
/** Orders the page and waits for its answer. */
async function ask(pane: string, op: Cmd["op"], arg = ""): Promise<void> {
  const k = keys(pane);
  const n = `${Date.now()}-${++seq}`;
  setShared(k.cmd, { n, op, arg } satisfies Cmd);
  for (const end = Date.now() + WAIT; Date.now() < end; await sleep(25)) {
    const a = shared<Ans>(k.ans);
    if (a?.n === n) {
      if (!a.ok) throw new Error(a.error);
      return;
    }
  }
  throw dead(pane);
}
/** An address a page can load: scheme added, a custom scheme refused. */
function address(typed: string): string {
  const to = toUrl(typed);
  if (!to) throw new Error("The address is empty: pass a url such as example.com, localhost:3000 or ~/site/index.html");
  if (hasOtherScheme(to)) throw new Error("Only http, https and files of this computer open in a web page: pass an address that starts with one of them");
  return to;
}

/** Registers every action; the returned function removes them. */
export function registerActions(): () => void {
  const off = [
    command<{ url: string; session?: string }, { page: string; url: string }>(by("open-page"), async (input, caller) => {
      const to = address(input.url);
      const of = anchor(input.session ?? caller.session).id;
      const r = await desk.openPane(KIND, { where: "beside", of, state: to });
      if (!r.ok) throw new Error(why(r));
      await stateOf(r.value.pane);
      return { page: r.value.pane, url: to };
    }),
    command<{ url: string; page?: string }, { page: string; url: string }>(by("go"), async (input, caller) => {
      const to = address(input.url);
      const p = pick(input.page, caller);
      await stateOf(p);
      await ask(p, "go", to);
      return { page: p, url: to };
    }),
    ...(["back", "forward", "reload"] as const).map((op) =>
      command<{ page?: string }, { page: string; url: string }>(by(op), async (input, caller) => {
        const p = pick(input.page, caller);
        const s = await stateOf(p);
        if (op === "back" && !s.back) throw new Error(`Web page \`${p}\` has nothing to go back to: use browser.go to open an address`);
        if (op === "forward" && !s.forward) throw new Error(`Web page \`${p}\` has nothing to go forward to: use browser.back first, or browser.go to open an address`);
        await ask(p, op);
        return { page: p, url: shared<PageState>(keys(p).state)?.url ?? s.url };
      }),
    ),
    command<Record<string, never>, { pages: { page: string; url: string; title: string }[] }>(by("pages"), () => ({
      pages: desk.findPanes({ kind: KIND }).map((p) => {
        const s = shared<PageState>(keys(p.id).state);
        return { page: p.id, url: s?.url ?? "", title: s?.title || p.title };
      }),
    })),
    command<{ page?: string }, { page: string } & Omit<PageState, "back" | "forward" | "visits">>(by("current"), async (input, caller) => {
      const p = pick(input.page, caller);
      const s = await stateOf(p);
      return { page: p, url: s.url, title: s.title, loading: s.loading, error: s.error };
    }),
    command<{ page?: string }, { page: string }>(by("close"), async (input, caller) => {
      const p = pick(input.page, caller);
      const r = await desk.closePane(p);
      if (!r.ok) throw new Error(why(r));
      return { page: p };
    }),
    command<{ page?: string }, { url: string }>(by("open-in-browser"), async (input, caller) => {
      const { url } = await stateOf(pick(input.page, caller));
      if (!url) throw new Error("The page has no address yet: run browser.go first");
      if (isLocal(url)) throw new Error("A file of this computer cannot open in a browser from here: it is served to its pane only");
      const r = await openUrl(url);
      if (!r.ok) throw new Error(`Your browser did not open: ${why(r)}`);
      return { url };
    }),
    command<{ page?: string }, { visits: Seen[] }>(by("history"), async (input, caller) => ({ visits: (await stateOf(pick(input.page, caller))).visits })),
  ];
  return () => off.forEach((f) => f());
}

/** A web page beside `of` (the focused pane when none is given), at `address` when one is given. True once it opened. */
export async function openBeside(of = "", address = ""): Promise<boolean> {
  const r = await desk.openPane(KIND, { where: "beside", ...(of ? { of } : {}), ...(address.trim() ? { state: address.trim() } : {}) });
  if (!r.ok) notify(`✗ No web page opened: ${"refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
  return r.ok;
}

/** The "Open a web page" dialog's Enter: opens the page beside the focused pane, then closes the dialog; it stays open when none opened. */
export async function submitAddress(address: string): Promise<boolean> {
  const opened = await openBeside("", address);
  if (opened) await closeSelf();
  return opened;
}
