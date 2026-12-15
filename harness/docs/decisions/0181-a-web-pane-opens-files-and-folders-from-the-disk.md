# 0181 · A web pane opens files and folders from the disk

**Status.** accepted · 2026-12-15 (the user, in session: "the current browser capability should be able to load and
open html files or directories from the disk.. like any other browser"; given the two routes, "go ahead for what is
remaining" on the recommended one: the app serves the folder)
**Date.** 2026-12-15
**Amends.** decision [0178](0178-a-web-page-is-a-pane.md) §3 (what a typed address becomes), §4 (what is saved) and
§5 ("No `file:` and no other scheme"). Desktop app only.

## Context

- 0178 gave web panes http and https only. A `file:///…` address typed in the bar became `https://file:///…` and
  was refused; a built page, a report an agent wrote or a folder of mockups could not be looked at beside its session.
- Native Shell grants a web view http(s) hosts only; a `file:` grant needs a change and a release there.

## Decision

1. **A path or a `file://` address in a web pane's bar, or given to the `web` command, opens from this computer's
   disk.** An absolute path (`/Users/me/site/index.html`, `C:\site\index.html`), `~/…`, or `file:///…`.
2. **The app serves it on loopback.** One listener on `127.0.0.1`, a port the system picks, started with the first
   such pane and kept for the app's run. Each opened *root* gets its own random token:
   `http://127.0.0.1:<port>/<token>/<path under the root>`. The root of a file is its folder; the root of a folder
   is itself. Read-only: GET and HEAD.
3. **The bar shows the disk's address,** `file:///…`, never the loopback one; the tab is named by the page's title,
   or the file's name.
4. **A folder shows a listing:** its folders, then its files, by name, each a link; nothing else. A file is sent
   with the type its extension names; an unknown one as plain bytes (the web view offers what it does with them).
5. **Saved as its `file:///…` address** in `[[tabs]] panes`; writing it by hand does the same. It is served again
   when the tab is restored.
6. **Nothing else changes in 0178 §5:** no other scheme; extensions' views get no web view from this; the web
   view's grant stays http and https hosts.

## Consequences

- **A page from the disk runs its scripts,** as in a browser, and can read every file under its root through the
  loopback address (a browser's `file:` page cannot `fetch` its neighbours; here it can, inside the root only).
- **A link or an asset above the root is refused** (`../shared.css` from a file opened by its own path): the page
  says to open the folder that holds both. An absolute `/x.css` resolves inside the root.
- **Any program on this computer that learns a root's port and token can read that root** while the app runs. The
  token is 128 random bits, never logged, and dies with the app.
- **The page's origin is `http://127.0.0.1:<port>`,** not `file:`: its storage is shared by every local page of
  this run and lost at the next (the port changes).
- **A path that is gone, or not readable, is a page that says so** with the path; nothing is retried.
- **This computer only:** a session on another machine has its files there; its pages are not served.
- Costs a listening port from the first local page until the app closes. No new dependency.
- Rules out, for now: live reload, "Open in a web pane" from Files, and a `file:` grant in Native Shell.

## Open questions

- Whether Files should open an `.html` file in a web pane (its row menu).
- Whether a folder with an `index.html` should open it instead of the listing.
