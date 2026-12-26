# 0178 · A web page is a pane

**Status.** accepted · 2026-12-10 (asked: "… I want to introduce tab content as browser", then "a browser
icon button in each shell/agent terminal … open a split tab next to that terminal … then drag drop it or move it into
a new tab"; boards `design/desktop/desktop.dc.html` › webbrowser-tab, webbrowser-states)
**Date.** 2026-12-10
**Amended by.** decision [0181](0181-a-web-pane-opens-files-and-folders-from-the-disk.md) (a path or a `file://` address opens from the disk, served by the app on loopback).
**Amends.** decision [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) (a pane shows a session or a web
page; `[[tabs]] panes` takes an address).

## Context

- An agent builds a web app and the person looks at it in another window. Some terminal apps put the page beside the terminal.
- Native Shell has a web view (WebView2 on Windows, WKWebView on a Mac), drawn inside the window, under the
  shell's menus and dialogs.

## Decision

1. **The desktop app has web panes.** A pane shows a session or a web page. A web pane is a pane like any other:
   it is in a tab with up to two more, it is dragged by its header, grouped, and moved to a tab of its own.
2. **Every session's header has a globe.** A press opens a web pane right of that session, in the same tab; in a
   tab of its own when the tab already has three panes or is a column.
3. **Its header is the browser's bar:** Back, Forward, Reload (Stop while loading), the address, History (this
   pane's, newest first), Open in your browser, close. A typed address with no scheme gets `https://`;
   `localhost`, `127.…` and a bare IP get `http://`.
4. **Saved as its address.** `[[tabs]] panes` takes a session's name or an `http(s)://` address, and writing it by
   hand opens the same pane (0003). A web pane with no address yet is not saved.
5. **The shell is granted every http and https host for web views, and nothing else:** the person types the
   address. No `file:` and no other scheme. Extensions' views get no web view from this.
6. **The shell draws it, not an extension.** It is part of the app's own layout, as a terminal is.

## Consequences

- The page shares one profile with the app's other web panes (cookies and sign-ins last between runs, in the
  app's own folder, apart from the person's browser).
- A page stays loaded while its tab is hidden: each open web pane holds its memory until it is closed.
- While the page has the keys, the shell's shortcuts do not run; a press on the shell gives them back.
- History is per pane and lasts the run. No downloads, no developer tools, no find in page, no zoom control.
- Views keep following the last focused session while a web pane has the focus.
- Linux: the app is built without a web view there, so the pane draws a placeholder. Not tried on a Mac.
- Not in the terminal ADE (`orrery --ade`): a terminal has no web view.
- Built as the boards draw it: the page's title names its tab (never saved), a lock for https, the typed text
  matched against History, History as a panel over the page with Clear, the last page dimmed while the next loads.
- The pane's keys (Ctrl+L, Ctrl+R, Ctrl+H, Alt+Left, Alt+Right, Esc) are bound only while the web pane is the
  focused one, and are fixed: not in `[keys.bind]`. A terminal keeps its own Ctrl+L and Ctrl+R.
- While a web pane is the focused one, no terminal of the tab asks for the keyboard.
