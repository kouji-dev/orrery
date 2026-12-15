// A web pane (decision 0178, board `design/desktop/desktop.dc.html` › webbrowser-tab, webbrowser-states): a page beside
// a session, in the pane's card. Its header is the browser's bar: Back, Forward, Reload or Stop, the address (a lock
// for https, a globe for http), History, Open in your browser, close. A pane like any other: it is dragged, grouped
// and moved to a tab of its own. Its tab is named by the page's title.
//
// Keys, while the pane is the focused one: Ctrl+L selects the address, Ctrl+R reloads, Ctrl+H opens History,
// Alt+Left and Alt+Right go back and forward, Esc puts the page's address back, closes History or stops a load.
//
// Limits: the keys are fixed (not in `[keys.bind]`) and a page that uses one of them keeps it while it has the
// keyboard; a page stays loaded while its tab is hidden, so each open web pane holds its memory; History is this
// pane's, for the run (12 pages); no downloads, no developer tools, no find in page. http and https addresses load here, and
// a file or folder of this computer (decision 0181): the app serves its folder on loopback (`orrery.serveLocal`) and
// the bar shows its `file:///…` address; another scheme typed in the bar is refused with the reason. On Linux the app is built without a web view: the pane says so in the page's place.
import * as nsh from "nsh";
import { cleanup, effect, keymap, signal, Text, untracked, View, WebView, type Signal } from "nsh";
import { Button, Empty, Icon, IconButton, Input, ds, menuOpen, palette } from "@getorrery/app/ui";
import { popup, say, screen } from "app/state.js";
import { EDGE, PANE_HEAD, overlays } from "./shell.js";
import { fromLoopback, hasOtherScheme, isLocal, loopbackBase, toUrl } from "./arrange.js";
import { call, explain } from "app/orrery.js";
import { headerDrag } from "./groups.js";
import { closePane, focusPane, focusedPane, webNavigated, type DeskTab, type Pane } from "./tabs.js";

interface Seen {
  url: string;
  title: string;
  at: number;
}
interface Web {
  /** The first address: what the web view is made with. Later ones are loaded through its ref. */
  first: Signal<string>;
  /** What is typed and not yet entered; null shows the page's address. */
  draft: Signal<string | null>;
  loading: Signal<boolean>;
  /** Why the last load failed. */
  failed: Signal<string>;
  back: Signal<boolean>;
  forward: Signal<boolean>;
  /** The pages visited, newest first. */
  hist: Signal<Seen[]>;
  /** History is open over the page. */
  histOn: Signal<boolean>;
  ref: any;
  /** The address field. */
  input: any;
}
/** Each web pane's state, by pane: it outlives a redraw of its pane. */
const webs = new Map<string, Web>();
function webOf(pane: Pane): Web {
  let w = webs.get(pane.id);
  if (!w) {
    // A local address is served first (`go` on the pane's first draw): the web view never gets a file: address.
    w = { first: signal(pane.web && !isLocal(pane.web) ? pane.web : ""), draft: signal<string | null>(null), loading: signal(false), failed: signal(""), back: signal(false), forward: signal(false), hist: signal<Seen[]>(pane.web ? [{ url: pane.web, title: "", at: Date.now() }] : []), histOn: signal(false), ref: null, input: null };
    webs.set(pane.id, w);
  }
  return w;
}
/** Each served root's loopback base → its `file:///…/`: the web view's moves under it are shown as the disk's. */
const served: Record<string, string> = {};
/** A closed pane's state is let go. */
export const forgetWebs = (open: string[]) => [...webs.keys()].forEach((k) => open.includes(k) || webs.delete(k));

const payload = (e: any) => e?.nativeEvent ?? e ?? {};
const HIST_MAX = 12;
/** How long ago, as History says it. */
export function ago(ms: number): string {
  const min = Math.floor(ms / 60000);
  return min < 1 ? "now" : min < 60 ? `${min} min ago` : min < 1440 ? `${Math.floor(min / 60)} h ago` : min < 2880 ? "yesterday" : `${Math.floor(min / 1440)} days ago`;
}
/** The visited pages whose address or title holds what is typed, six at most. */
export const matching = (hist: Seen[], typed: string) => {
  const q = typed.trim().toLowerCase();
  return q ? hist.filter((h) => h.url.toLowerCase().includes(q) || h.title.toLowerCase().includes(q)).slice(0, 6) : [];
};
const host = (u: string) => u.replace(/^https?:\/\//i, "").split("/")[0];

/** One of the shell's layers is over the body: a screen, a dialog, a view's dialog, a menu. */
const under = () => !!screen() || overlays() > 0 || !!popup() || menuOpen();

export function WebPane(p: { pane: () => Pane; tab: () => DeskTab }) {
  const id = untracked(() => p.pane().id);
  const w = webOf(untracked(p.pane));
  const url = () => p.pane().web ?? "";
  const ring = () => (p.tab().panes.length > 1 && focusedPane() === id ? palette.pri : ds.hair);
  const go = (typed: string) => {
    const to = toUrl(typed);
    w.draft.set(null);
    w.histOn.set(false);
    w.input?.blur?.();
    if (!to) return;
    // Not a web address (a custom scheme): nothing loads; the pane says why in its failure state.
    if (hasOtherScheme(to)) return w.failed.set("Only web addresses (http or https) and files on this computer open in a web pane.");
    if (!isLocal(to)) return show(to, to);
    // A file or folder: the app serves its folder; the bar shows the disk's address, never the loopback one.
    w.failed.set("");
    call<{ url: string; address: string; root: string }>("serveLocal", { path: to }).then(
      (r) => ((served[loopbackBase(r.url)] = r.root), show(r.url, r.address)),
      (e: unknown) => (webNavigated(id, to), w.failed.set(explain(e))),
    );
  };
  /** Loads `src` in the web view; `shown` is what the bar, History and `[[tabs]]` get. */
  const show = (src: string, shown: string) => {
    w.failed.set("");
    // Listed at once: a page that never answers reports no move, and is still where the pane went.
    w.hist.update((h) => [{ url: shown, title: h.find((x) => x.url === shown)?.title ?? "", at: Date.now() }, ...h.filter((x) => x.url !== shown)].slice(0, HIST_MAX));
    if (!untracked(w.first)) w.first.set(src);
    else w.ref?.load?.({ src });
    webNavigated(id, shown);
  };
  // A restored (or `web <path>`) pane on the disk: served now.
  if (!untracked(w.first) && !untracked(w.failed) && isLocal(untracked(url))) go(untracked(url));
  const moved = (e: any) => {
    const s = payload(e);
    if (typeof s.loading === "boolean") w.loading.set(s.loading);
    w.back.set(!!s.canGoBack);
    w.forward.set(!!s.canGoForward);
    const raw = String(s.url ?? "");
    if (!/^https?:/i.test(raw)) return;
    const at = fromLoopback(raw, served);
    const title = String(s.title ?? "");
    // A page that is still loading reports the address it is going to with the last page's title.
    webNavigated(id, at, s.loading ? "" : title);
    w.hist.update((h) => [{ url: at, title: s.loading ? (h.find((x) => x.url === at)?.title ?? "") : title, at: Date.now() }, ...h.filter((x) => x.url !== at)].slice(0, HIST_MAX));
  };
  const history = () => {
    if (!untracked(w.hist).length) return say("No page visited in this pane yet");
    focusPane(id);
    w.draft.set(null);
    w.histOn.update((on) => !on);
    // The address takes the keyboard from a terminal beside the pane, so Esc reaches the pane and closes History.
    if (untracked(w.histOn)) w.input?.focus?.();
  };
  // A local page that failed to be served is served again; anything else is the web view's reload.
  const reload = () => (untracked(w.failed) && isLocal(untracked(url)) ? go(untracked(url)) : (w.failed.set(""), w.ref?.reload?.()));
  const select = () => {
    focusPane(id);
    w.histOn.set(false);
    w.input?.focus?.();
    w.input?.setSelection?.(0, untracked(url).length);
  };
  const escape = () => {
    if (untracked(w.draft) !== null || untracked(w.histOn)) return w.draft.set(null), w.histOn.set(false), w.input?.blur?.();
    w.ref?.stopLoading?.();
  };
  // The pane's keys, only while it is the focused pane: a terminal keeps its own Ctrl+L and Ctrl+R.
  let unbind: (() => void) | undefined;
  effect(() => {
    unbind?.();
    unbind = undefined;
    if (focusedPane() !== id) return;
    const keys: Record<string, () => void> = { "ctrl+l": select, "ctrl+r": reload, "ctrl+h": history, "alt+left": () => w.ref?.goBack?.(), "alt+right": () => w.ref?.goForward?.() };
    if (w.draft() !== null || w.histOn() || w.loading()) keys.escape = escape;
    try {
      unbind = keymap.bind(keys, { when: "always" });
    } catch (e) {
      say(`✗ The web pane's keys are not bound (${String(e)})`);
    }
  });
  cleanup(() => unbind?.());
  const typed = () => (w.draft() === null ? [] : matching(w.hist(), w.draft()!));
  const rows = () => (w.histOn() ? w.hist() : typed());
  const mark = () => (w.failed() ? "warning" : isLocal(url()) ? "file" : /^https:/i.test(url()) ? "lock" : "globe");
  const outside = () => {
    const open = (nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined;
    if (isLocal(url())) return say("✗ A file from this computer opens in this pane only: open it from your file manager");
    if (url()) void open?.(url())?.catch?.(() => say("✗ Your browser did not open: copy the address from the bar"));
  };
  return (
    <View onPress={() => focusPane(id)} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, borderRadius: 8, borderWidth: EDGE, borderColor: ring(), overflow: "hidden" }}>
      <View {...headerDrag(() => id)} focusable={false} style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 2, paddingLeft: 6, paddingRight: 2, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <IconButton icon="arrow-left" size={24} title="Back · Alt+←" label="Back" tone={w.back() ? "d" : "dd"} onPress={() => w.ref?.goBack?.()} />
        <IconButton icon="arrow-right" size={24} title="Forward · Alt+→" label="Forward" tone={w.forward() ? "d" : "dd"} onPress={() => w.ref?.goForward?.()} />
        {w.loading() ? (
          <IconButton icon="close" size={24} title="Stop loading · Esc" label="Stop loading" onPress={() => w.ref?.stopLoading?.()} />
        ) : (
          <IconButton icon="refresh" size={24} title="Reload · Ctrl+R" label="Reload" tone={url() ? "d" : "dd"} onPress={reload} />
        )}
        <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, marginHorizontal: 4, flexDirection: "row" }}>
        <Input
          ref={(r: any) => (w.input = r)}
          value={w.draft() ?? url()}
          placeholder="Type a URL · Ctrl+L"
          accessibilityLabel="Address"
          autoFocus={!untracked(url)}
          submitBehavior="submit"
          onSubmit={(e: any) => go(String(payload(e).value ?? untracked(w.draft) ?? untracked(url)))}
          onChange={({ value }: any) => (w.histOn.set(false), w.draft.set(value))}
          onFocus={() => (focusPane(id), w.input?.setSelection?.(0, untracked(url).length))}
          // Esc in the field is the field's own key: the pane's binding never hears it there.
          onKeyDown={(e: any) => /^esc/i.test(String(payload(e).key ?? "")) && escape()}
          onBlur={() => w.draft.set(null)}
          hoverStyle={{ borderColor: ds.hair2 }}
          focusStyle={{ borderColor: ds.ind }}
          style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: 22, paddingLeft: 26, paddingRight: 8, borderRadius: 5, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.bg, fontFamily: ds.mono, fontSize: 12, color: palette.ink, placeholderColor: palette.dd }}
        />
          <View style={{ position: "absolute", left: 8, top: 5 }}>
            <Icon name={mark()} size={12} color={w.failed() ? palette.at : palette.d} />
          </View>
        </View>
        <IconButton icon="history" size={24} title="History · Ctrl+H" label="History" active={w.histOn()} onPress={history} />
        <IconButton icon="external" size={24} title="Open in your browser" label="Open in your browser" tone={url() && !isLocal(url()) ? "d" : "dd"} onPress={outside} />
        <IconButton icon="close" size={24} title="Close pane" label="Close pane" onPress={() => closePane(id)} />
      </View>
      {w.loading() ? <View style={{ height: 2, backgroundColor: ds.ind, flexShrink: 0 }} /> : null}
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, alignItems: "center", justifyContent: "center" }}>
        {w.first() ? (
          <WebView
            ref={(r: any) => (w.ref = r)}
            src={untracked(w.first)}
            onLoadStart={() => (w.loading.set(true), w.failed.set(""))}
            onLoad={() => w.loading.set(false)}
            onError={(e: any) => (w.loading.set(false), w.failed.set(String(payload(e).description ?? payload(e).message ?? "The page did not load")))}
            onNavigationStateChange={moved}
            // The page is a window of its own, over all the shell draws: under a dialog, a screen or a menu it would
            // stay lit and take the pointer. Moved out of sight then, at the same size (taken out, it would load again).
            style={{ position: "absolute", left: under() ? -20000 : 0, top: 0, right: under() ? 20000 : 0, bottom: 0, backgroundColor: "#ffffff" }}
          />
        ) : (
          <Empty icon="globe" text="No page yet" body="Type an address above and press Enter. A page on this computer works too: localhost:3000, or a file or folder: ~/site/index.html." />
        )}
        {/* The last page, dimmed while the next one loads (`.ss-webpage[data-loading]`). */}
        {w.loading() && w.first() ? <View focusable={false} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, backgroundColor: ds.scrim }} /> : null}
        {w.failed() ? (
          <View style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, backgroundColor: ds.bg, alignItems: "center", justifyContent: "center" }}>
            {isLocal(url()) ? (
              <Empty icon="file" text="Cannot open this file" body={`${w.failed().replace(/\.+$/, "")}.`} action={<Button text="Try again" onPress={reload} />} />
            ) : (
              <Empty icon="globe" text={`Cannot reach ${host(url())}`} body={`${w.failed().replace(/\.+$/, "")}. Start its server in the session, or check the address, then try again.`} action={<Button text="Try again" onPress={reload} />} />
            )}
          </View>
        ) : null}
        {/* `.ss-webdrop`: History under its button, what is typed matched against it under the address. */}
        {rows().length ? (
          <View style={{ position: "absolute", left: 8, right: 8, top: 4, flexDirection: "row", justifyContent: w.histOn() ? "flex-end" : "flex-start", paddingLeft: w.histOn() ? 0 : 78 }}>
            <View accessibilityLabel={w.histOn() ? "History of this pane" : "From history"} style={{ width: 460, flexShrink: 1, minWidth: 0, flexDirection: "column", padding: 4, borderRadius: 8, borderWidth: 1, borderColor: ds.hair2, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
              <Text style={{ paddingHorizontal: 8, paddingTop: 4, paddingBottom: 5, color: palette.dd, fontSize: 10.5, letterSpacing: 1.2 }}>{w.histOn() ? "HISTORY · THIS PANE" : "FROM HISTORY"}</Text>
              {rows().map((h, i) => (
                <View
                  onPress={() => go(h.url)}
                  accessibilityLabel={`Go to ${h.url}`}
                  hoverStyle={{ backgroundColor: ds.elevHover }}
                  style={{ height: 28, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 5, cursor: "pointer", backgroundColor: (w.histOn() ? h.url === url() : i === 0) ? ds.elevHover : "transparent" }}
                >
                  <Icon name={isLocal(h.url) ? "file" : /^https:/i.test(h.url) ? "lock" : "globe"} size={12} tone="d" />
                  {h.title ? <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink, fontSize: 12.5 }}>{h.title}</Text> : null}
                  <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, color: palette.dd, fontFamily: ds.mono, fontSize: 11.5 }}>{h.url}</Text>
                  {w.histOn() ? <Text style={{ flexShrink: 0, color: palette.dd, fontSize: 11.5 }}>{ago(Date.now() - h.at)}</Text> : null}
                </View>
              ))}
              {w.histOn() ? (
                <View
                  onPress={() => (w.hist.update((h) => h.filter((x) => x.url === untracked(url))), w.histOn.set(false))}
                  accessibilityLabel="Clear this pane's history"
                  hoverStyle={{ backgroundColor: ds.elevHover }}
                  style={{ height: 28, marginTop: 4, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderTopWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
                >
                  <Icon name="trash" size={12} tone="d" />
                  <Text style={{ color: palette.ink, fontSize: 12.5 }}>Clear this pane’s history</Text>
                </View>
              ) : null}
            </View>
          </View>
        ) : null}
      </View>
    </View>
  );
}

/** A tab's mark for a web pane: the globe, in the terminal mark's box. */
export const WebMark = () => (
  <View style={{ width: 14, height: 14, borderRadius: 4, borderWidth: 1, borderColor: ds.hair, backgroundColor: palette.bar, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
    <Icon name="globe" size={10} tone="d" />
  </View>
);
