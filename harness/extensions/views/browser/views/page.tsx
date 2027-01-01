// A web page (decisions 0178, 0181; the Browser extension's `[pane.page]`, 0184 §9; board `design/desktop/desktop.dc.html`
// › webbrowser-tab, webbrowser-states): a page beside a session. The app draws the pane's card and header (its title,
// close); this draws the browser's bar under it: Back, Forward, Reload or Stop, the address (a lock for https, a globe
// for http, a file for this computer), History, Give this page a folder, Open in your browser. The address is the pane's
// saved state (`desk.self.save`, kept in `[[tabs]]` as `browser:page <address>`); the page's title names its tab
// (`desk.self.setTitle`).
//
// Keys, while the pane has the keyboard: Ctrl+L selects the address, Ctrl+R reloads, Ctrl+H opens History, Alt+Left and
// Alt+Right go back and forward, Ctrl+M turns comment mode on and off, Esc puts the page's address back, closes History,
// ends comment mode or stops a load.
//
// Comments on the page (decision 0225) are `comment.tsx`: this gives it the web view and draws its parts.
//
// In a folder of its own (`[app.folder]`, decision 0215) the same view has the whole folder: no folder button there, "this page" where
// a pane says "this pane", and its title never holds the address's query, since every view and agent can read titles.
//
// An agent drives the pane through the `browser.*` described actions (`views/actions.ts`, registered by `open.tsx`).
//
// Limits: the keys are fixed (not in `[keys.bind]`) and a page that uses one of them keeps it while it has the keyboard;
// a page stays loaded while its pane is hidden, so each open web page holds its memory (a VM and a web view); History is
// this pane's, for the run (12 pages); a page that has the keyboard keeps Ctrl+M too; no downloads, no developer tools, no find in page. http and https addresses load
// here, and a file or folder of this computer: the app serves its folder on loopback (`orrery.serveLocal`) and the bar
// shows its `file:///…` address; another scheme typed in the bar is refused with the reason. Where the app has no web
// view the pane says so in the page's place.
import * as nsh from "nsh";
import { cleanup, effect, keymap, signal, Text, untracked, View, WebView } from "nsh";
import { desk, notify, openUrl, setShared, shared } from "@getorrery/app";
import { inFolder, KIND, keys as mail, makesFolders, why, type Ans, type Cmd, type PageState, type Shown } from "./actions";
import { Button, cutMiddle, Empty, focusRing, fs, Icon, IconButton, Input, ds, palette, tip } from "@getorrery/app/ui";
import { ago, fromLoopback, hasOtherScheme, isLocal, loopbackBase, matching, plainTitle, toUrl, webName, type Seen } from "./address";
import * as comment from "./comment";

/** `orrery.serveLocal`: the app's, reached by this pane because its extension lists `file` under `[requires] web`. */
const host = (nsh as any).host as { call(name: string, data: unknown): Promise<any> };
const payload = (e: any) => e?.nativeEvent ?? e ?? {};
const HIST_MAX = 12;
/** A history row's address, in characters: about what the 460-wide list shows beside a title. */
// shortcut: counts characters, not points (as `cutMiddle` does); a long title still cuts the address at its end.
const URL_CUT = 56;
const hostOf = (u: string) => u.replace(/^https?:\/\//i, "").split("/")[0];
/** A rejected host call in a person's words: the host's own text, or the `error` / `refused` of a JSON reply. */
function explain(e: unknown): string {
  const message = e instanceof Error ? e.message : String(e);
  try {
    const r = JSON.parse(message);
    if (r?.refused) return `${r.refused.why}. ${r.refused.fix}`;
    if (typeof r?.error === "string") return r.error;
  } catch {
    // Not JSON: the host's own words.
  }
  return message;
}

/** The address the pane is at (its saved state; "" before the first one). */
const url = signal("");
/** The first address: what the web view is made with. Later ones are loaded through its ref. */
const first = signal("");
/** What is typed and not yet entered; null shows the page's address. */
const draft = signal<string | null>(null);
const loading = signal(false);
/** The web view's own address: loopback for a file of this computer. */
const raw = signal("");
/** How many loads ended well since the page was last sent somewhere. */
const loads = signal(0);
/** Why the last load failed. */
const failed = signal("");
const back = signal(false);
const forward = signal(false);
/** The pages visited, newest first. */
const hist = signal<Seen[]>([]);
/** History is open over the page. */
const histOn = signal(false);
let ref: any = null;
let input: any = null;
/** This page is in a folder of its own; true too until the app said where it is. */
const alone = () => inFolder(desk.pane()?.id ?? "");
/** What History and the notices call this. */
const here = () => (alone() ? "this page" : "this pane");
/** Each served root's loopback base → its `file:///…/`: the web view's moves under it are shown as the disk's. */
const served: Record<string, string> = {};

/** The pane is at `shown`, titled `title`: saved and named, only when it changed. */
function remember(shown: string, title = "") {
  if (untracked(url) !== shown) {
    url.set(shown);
    void desk.self.save(shown);
  }
  void desk.self.setTitle(untracked(alone) ? plainTitle(shown, title) : title || webName(shown));
}
/** Loads `src` in the web view; `shown` is what the bar, History and `[[tabs]]` get. */
function show(src: string, shown: string) {
  failed.set("");
  raw.set(src);
  loads.set(0);
  // Listed at once: a page that never answers reports no move, and is still where the pane went.
  hist.update((h) => [{ url: shown, title: h.find((x) => x.url === shown)?.title ?? "", at: Date.now() }, ...h.filter((x) => x.url !== shown)].slice(0, HIST_MAX));
  if (!untracked(first)) first.set(src);
  else ref?.load?.({ src });
  remember(shown);
}
function go(typed: string) {
  const to = toUrl(typed);
  draft.set(null);
  histOn.set(false);
  input?.blur?.();
  if (!to) return;
  // Not a web address (a custom scheme): nothing loads; the pane says why in its failure state.
  if (hasOtherScheme(to)) return failed.set("Only web addresses (http or https) and files on this computer open in a web page.");
  if (!isLocal(to)) return show(to, to);
  // A file or folder: the app serves its folder; the bar shows the disk's address, never the loopback one.
  failed.set("");
  host.call("orrery.serveLocal", { path: to }).then(
    (r: { url: string; address: string; root: string }) => ((served[loopbackBase(r.url)] = r.root), show(r.url, r.address)),
    (e: unknown) => (remember(to), failed.set(explain(e))),
  );
}
function moved(e: any) {
  const s = payload(e);
  if (typeof s.loading === "boolean") loading.set(s.loading);
  back.set(!!s.canGoBack);
  forward.set(!!s.canGoForward);
  const now = String(s.url ?? "");
  if (!/^https?:/i.test(now)) return;
  raw.set(now);
  // A move inside one page ends with no load.
  if (s.loading === false) loads.update((n) => n || 1);
  const at = fromLoopback(now, served);
  const title = String(s.title ?? "");
  // A page that is still loading reports the address it is going to with the last page's title.
  remember(at, s.loading ? "" : title);
  hist.update((h) => [{ url: at, title: s.loading ? (h.find((x) => x.url === at)?.title ?? "") : title, at: Date.now() }, ...h.filter((x) => x.url !== at)].slice(0, HIST_MAX));
}
function history() {
  if (!untracked(hist).length) return notify(untracked(alone) ? "No page visited yet" : "No page visited in this pane yet");
  draft.set(null);
  histOn.update((on) => !on);
  // The address takes the keyboard, so Esc reaches the pane and closes History.
  if (untracked(histOn)) input?.focus?.();
}
/** A local page that failed to be served is served again; anything else is the web view's reload. */
const reload = () => (untracked(failed) && isLocal(untracked(url)) ? go(untracked(url)) : (failed.set(""), loads.set(0), ref?.reload?.()));
function select() {
  histOn.set(false);
  input?.focus?.();
  input?.setSelection?.(0, untracked(url).length);
}
function escape() {
  if (untracked(draft) !== null || untracked(histOn)) return draft.set(null), histOn.set(false), input?.blur?.();
  if (comment.escape()) return;
  ref?.stopLoading?.();
}
function outside() {
  if (isLocal(url())) return notify(`✗ A file from this computer opens in ${here()} only: open it from your file manager`);
  if (url()) void openUrl(url()).then((r) => r.ok || notify("✗ Your browser did not open: copy the address from the bar"));
}
let making = false;
/** Copies the page into a folder of its own; only the person pins it, from its menu (0208). The pane stays as it is, and the app says the folder is there. */
async function giveFolder() {
  const at = untracked(url);
  if (!at) return notify("Type an address first, then give the page a folder");
  if (making) return;
  making = true;
  const r = await desk.openFolder(KIND, { title: plainTitle(at, untracked(() => desk.pane()?.title) ?? ""), state: at });
  making = false;
  if (!r.ok) notify(`✗ ${why(r)}`);
}

/** An agent's `browser.read`: the order is answered only when the page is read, or cannot be. */
async function read(pane: string, n: string) {
  const r = await comment.readPage();
  if (r === null) return;
  const { ans } = mail(pane);
  if (typeof r === "string") return setShared(ans, { n, ok: false, error: r } satisfies Ans);
  setShared(ans, { n, ok: true, data: r } satisfies Ans);
  // The action takes the text out as it reads it: one that stopped waiting leaves it here.
  await new Promise((done) => setTimeout(done, 5000));
  if (shared<Ans>(ans)?.n === n && shared<Ans>(ans)?.data) setShared(ans, { n, ok: true } satisfies Ans);
}

export default function Page() {
  comment.begin({ inject: (js) => ref?.injectJavaScript?.(js), url, raw, told: (at) => fromLoopback(at, served), loading, failed, loads });
  // The saved address (a restored pane, or `openPane`'s `state`): loaded once, when the pane first knows it, unless an
  // address was already entered here (its own save comes back as the saved one).
  let started = false;
  effect(() => {
    const saved = desk.self.saved();
    if (started || !saved || untracked(url)) return;
    started = true;
    untracked(() => go(saved));
  });
  // What an agent's `browser.*` actions need (views/actions.ts): this pane publishes its state and runs the orders sent to it.
  effect(() => {
    const pane = desk.pane()?.id;
    if (!pane) return;
    const s: PageState = { url: url(), title: desk.pane()?.title ?? "", loading: loading(), error: failed(), back: back(), forward: forward(), visits: hist() };
    untracked(() => setShared(mail(pane).state, s));
  });
  let ran = "";
  effect(() => {
    const pane = desk.pane()?.id;
    const c = pane ? shared<Cmd>(mail(pane).cmd) : undefined;
    if (!pane || !c) return;
    untracked(() => {
      // An order already answered (this pane restarted with it still stored) is not run again, nor one still at work.
      if (ran === c.n || shared<Ans>(mail(pane).ans)?.n === c.n) return;
      ran = c.n;
      comment.endRead();
      if (c.op === "read") return void read(pane, c.n);
      let error = "";
      if (c.op === "go") go(c.arg);
      else if (c.op === "reload") reload();
      else if (c.op === "show") comment.showPlace(JSON.parse(c.arg) as Shown);
      else if (!(c.op === "back" ? back() : forward())) error = `Nothing to go ${c.op === "back" ? "back" : "forward"} to.`;
      else c.op === "back" ? ref?.goBack?.() : ref?.goForward?.();
      setShared(mail(pane).ans, { n: c.n, ok: !error, ...(error ? { error } : {}) } satisfies Ans);
    });
  });
  // The pane's keys: only while this pane has the keyboard (its own window), so a terminal keeps Ctrl+L and Ctrl+R.
  let unbind: (() => void) | undefined;
  effect(() => {
    unbind?.();
    const keys: Record<string, () => void> = { "ctrl+l": select, "ctrl+r": reload, "ctrl+h": history, "alt+left": () => ref?.goBack?.(), "alt+right": () => ref?.goForward?.() };
    if (comment.offers()) keys["ctrl+m"] = comment.toggle;
    if (draft() !== null || histOn() || loading() || comment.open()) keys.escape = escape;
    // A press in the page that still waits for its answer ends at the next key.
    const heard = Object.fromEntries(Object.entries(keys).map(([key, run]) => [key, () => (comment.forget(), run())]));
    try {
      unbind = keymap.bind(heard, { when: "always" });
    } catch (e) {
      unbind = undefined;
      notify(`✗ The web page's keys are not bound (${String(e)})`);
    }
  });
  cleanup(() => unbind?.());
  const rows = () => (histOn() ? hist() : draft() === null ? [] : matching(hist(), draft()!));
  const mark = () => (failed() ? "warning" : isLocal(url()) ? "file" : /^https:/i.test(url()) ? "lock" : "globe");
  return (
    <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, overflow: "hidden" }}>
      <View focusable={false} style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 2, paddingLeft: 6, paddingRight: 4, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <IconButton icon="arrow-left" size={24} title="Back · Alt+←" label="Back" tone={back() ? "d" : "dd"} onPress={() => ref?.goBack?.()} />
        <IconButton icon="arrow-right" size={24} title="Forward · Alt+→" label="Forward" tone={forward() ? "d" : "dd"} onPress={() => ref?.goForward?.()} />
        {loading() ? (
          <IconButton icon="close" size={24} title="Stop loading · Esc" label="Stop loading" onPress={() => ref?.stopLoading?.()} />
        ) : (
          <IconButton icon="refresh" size={24} title="Reload · Ctrl+R" label="Reload" tone={url() ? "d" : "dd"} onPress={reload} />
        )}
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, marginHorizontal: 4, flexDirection: "row" }}>
          <Input
            ref={(r: any) => (input = r)}
            value={draft() ?? url()}
            placeholder="Type a URL · Ctrl+L"
            accessibilityLabel="Address"
            autoFocus={!untracked(url)}
            submitBehavior="submit"
            onSubmit={(e: any) => go(String(payload(e).value ?? untracked(draft) ?? untracked(url)))}
            onChange={({ value }: any) => (histOn.set(false), draft.set(value))}
            onFocus={() => (comment.forget(), input?.setSelection?.(0, untracked(url).length))}
            // Esc in the field is the field's own key: the pane's binding never hears it there.
            onKeyDown={(e: any) => (comment.forget(), /^esc/i.test(String(payload(e).key ?? "")) && escape())}
            onBlur={() => draft.set(null)}
            hoverStyle={{ borderColor: ds.hair2 }}
            focusStyle={{ borderColor: ds.ind }}
            style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, paddingLeft: 26, paddingRight: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg, fontFamily: ds.mono, fontSize: 12, color: palette.ink, placeholderColor: palette.d }}
          />
          <View style={{ position: "absolute", left: 8, top: 5 }}>
            <Icon name={mark()} size={12} color={failed() ? palette.at : palette.d} />
          </View>
        </View>
        <IconButton icon="history" size={24} title="History · Ctrl+H" label="History" active={histOn()} onPress={history} />
        {makesFolders() && !alone() ? <IconButton icon="folder" size={24} title="Give this page a folder" label="Give this page a folder" tone={url() ? "d" : "dd"} onPress={() => void giveFolder()} /> : null}
        <IconButton icon="external" size={24} title="Open in your browser" label="Open in your browser" tone={url() && !isLocal(url()) ? "d" : "dd"} onPress={outside} />
        {comment.offers() ? <comment.CommentButton /> : null}
      </View>
      <comment.CommentBar />
      {loading() ? <View style={{ height: 2, backgroundColor: ds.ind, flexShrink: 0 }} /> : null}
      <View onLayout={(e: any) => comment.laid(payload(e))} style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, alignItems: "center", justifyContent: "center" }}>
        {first() ? (
          <WebView
            testID="page"
            ref={(r: any) => (ref = r)}
            src={untracked(first)}
            onLoadStart={() => (loading.set(true), failed.set(""))}
            onLoad={() => (loading.set(false), loads.update((n) => n + 1))}
            onMessage={comment.heard}
            onError={(e: any) => (loading.set(false), failed.set(String(payload(e).description ?? payload(e).message ?? "The page did not load")))}
            onNavigationStateChange={moved}
            style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, backgroundColor: "#ffffff" }}
          />
        ) : (
          <Empty icon="globe" text="No page yet" />
        )}
        <comment.CommentLayer />
        {/* The last page, dimmed while the next one loads (`.ss-webpage[data-loading]`). Comment mode's layer under it still says so at a press. */}
        {loading() && first() ? <View focusable={false} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, backgroundColor: ds.scrim, ...(comment.open() ? { pointerEvents: "none" } : {}) }} /> : null}
        {failed() ? (
          <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, backgroundColor: ds.bg, alignItems: "center", justifyContent: "center" }}>
            {isLocal(url()) ? (
              <Empty tone="error" text="Cannot open this file" body={`${failed().replace(/\.+$/, "")}.`} action={<Button text="Try again" onPress={reload} />} />
            ) : url() ? (
              <Empty tone="error" text={`Cannot reach ${hostOf(url())}`} body={`${failed().replace(/\.+$/, "")}. Start its server${alone() ? "" : " in the session"}, or check the address, then try again.`} action={<Button text="Try again" onPress={reload} />} />
            ) : (
              <Empty tone="error" text="Cannot open this address" body={`${failed().replace(/\.+$/, "")}. Type another address above.`} />
            )}
          </View>
        ) : null}
        {/* `.ss-webdrop`: History under its button, what is typed matched against it under the address. */}
        {rows().length ? (
          <View style={{ position: "absolute", left: 8, right: 8, top: 4, flexDirection: "row", justifyContent: histOn() ? "flex-end" : "flex-start", paddingLeft: histOn() ? 0 : 78 }}>
            <View accessibilityLabel={histOn() ? `History of ${here()}` : "From history"} style={{ width: 460, flexShrink: 1, minWidth: 0, flexDirection: "column", padding: 4, borderRadius: 8, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
              <Text style={{ paddingHorizontal: 8, paddingTop: 4, paddingBottom: 5, color: palette.d, fontSize: fs.micro, letterSpacing: 1.2 }}>{histOn() ? `HISTORY · ${here().toUpperCase()}` : "FROM HISTORY"}</Text>
              {rows().map((h, i) => (
                <View
                  onPress={() => go(h.url)}
                  accessibilityLabel={`Go to ${h.url}`}
                  focusVisibleStyle={focusRing()}
                  hoverStyle={{ backgroundColor: ds.elevHover }}
                  style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 5, cursor: "pointer", backgroundColor: (histOn() ? h.url === url() : i === 0) ? ds.elevHover : "transparent" }}
                >
                  <Icon name={isLocal(h.url) ? "file" : /^https:/i.test(h.url) ? "lock" : "globe"} size={12} tone="d" />
                  {h.title ? <Text tooltip={tip(h.title)} style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink, fontSize: fs.meta }}>{h.title}</Text> : null}
                  {/* An address cut in the middle keeps its host and its last part; the whole one is the tooltip (UX C21). */}
                  <Text tooltip={tip(cutMiddle(h.url, URL_CUT) === h.url ? undefined : h.url)} style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, color: palette.d, fontFamily: ds.mono, fontSize: fs.badge }}>{cutMiddle(h.url, URL_CUT)}</Text>
                  {histOn() ? <Text style={{ flexShrink: 0, color: palette.d, fontSize: fs.badge }}>{ago(Date.now() - h.at)}</Text> : null}
                </View>
              ))}
              {histOn() ? (
                <View
                  onPress={() => (hist.update((h) => h.filter((x) => x.url === untracked(url))), histOn.set(false))}
                  accessibilityLabel={`Clear ${here()}'s history`}
                  focusVisibleStyle={focusRing()}
                  hoverStyle={{ backgroundColor: ds.elevHover }}
                  style={{ height: 28, marginTop: 4, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderTopWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
                >
                  <Icon name="trash" size={12} tone="d" />
                  <Text style={{ color: palette.ink, fontSize: fs.meta }}>{`Clear ${here()}’s history`}</Text>
                </View>
              ) : null}
            </View>
          </View>
        ) : null}
      </View>
    </View>
  );
}
