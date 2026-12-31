// What a web page's address bar reads and shows (decisions 0178, 0181): what a person typed made an address, a file or
// folder of this computer told apart, the app's loopback address shown as the disk's, a page's name, History's rows.

/** An `http://` or `https://` address. */
export const isUrl = (s: string) => /^https?:\/\//i.test(s);
/** A file or folder of this computer (decision 0181): an absolute path (`/…`, `C:\…`, `C:/…`), `~/…`, or `file://…`. */
export const isLocal = (s: string) => /^(file:\/\/|~([\\/]|$)|\/|[a-z]:[\\/])/i.test(s.trim());
/** A scheme other than http, https or file (javascript:, a custom one): no web page opens it. */
export const hasOtherScheme = (s: string) => {
  const t = s.trim();
  return !isUrl(t) && !isLocal(t) && /^[a-z][a-z0-9+.-]*:\/\//i.test(t);
};
/** What a person typed as an address: a scheme added when it has none (http for this computer, https for the rest). A local path or another scheme is kept as typed. */
export function toUrl(typed: string): string {
  const t = typed.trim();
  if (!t || isUrl(t) || isLocal(t) || hasOtherScheme(t)) return t;
  return (/^(localhost|127\.|\[::1\]|0\.0\.0\.0|\d+\.\d+\.\d+\.\d+)/i.test(t) ? "http://" : "https://") + t;
}
/** The loopback base of a served root (`http://127.0.0.1:<port>/<token>/`), from an `orrery.serveLocal` url. */
export const loopbackBase = (url: string) => /^http:\/\/127\.0\.0\.1:\d+\/[^/?#]+\//.exec(url)?.[0] ?? "";
/** A web view's address under a served root, as the disk's `file:///…` (bases: loopback base → the root's `file:///…/`); any other address as it is. */
export function fromLoopback(url: string, bases: Record<string, string>): string {
  const base = loopbackBase(url);
  return base && bases[base] ? bases[base] + url.slice(base.length) : url;
}
/** A page's name: a file's or folder's name, else its address without the scheme and a last slash; "Web page" before the first one. */
export const webName = (url: string) => {
  if (isLocal(url)) {
    const name = url.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
    try {
      return decodeURIComponent(name) || url;
    } catch {
      return name || url;
    }
  }
  return url.replace(/^https?:\/\//i, "").replace(/\/$/, "") || "Web page";
};
/** An address: its scheme, its `name:password@`, its host and path, its query and fragment. A path of the disk is none: a folder may be called `C#`. */
const PARTS = /^([a-z]+:\/\/)([^/?#]*@)?([^?#]*)(.*)$/is;
/** An address without what may sign a person in: `name:password@`, and the query and fragment, where a site may put a token. */
export const bare = (url: string) => url.replace(PARTS, "$1$3");
/** A page's title, else its name, without what `bare` takes out: a page with no title shows its address as one. */
export function plainTitle(url: string, title: string): string {
  const [, , user = "", , tail = ""] = PARTS.exec(url) ?? [];
  return (title === webName(url) ? "" : title.replaceAll(user, "").replaceAll(tail, "").trim()) || webName(bare(url));
}
/** A page visited, as History lists it. */
export interface Seen {
  url: string;
  title: string;
  at: number;
}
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
