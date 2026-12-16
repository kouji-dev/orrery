# 0192 · The web pane is the Browser extension

**Status.** accepted · 2026-12-16 (the user, in session, on the clash with the web tool: "call the desktop view:
browser its better")
**Date.** 2026-12-16
**Amends.** decision [0184](0184-a-panes-content-comes-from-an-extension.md) §9: the names only.

## Context

Decision 0184 §9 moved the web page into an extension and its build named it `web`: pane kind `web:page`, command
`web.open`. Orrery already publishes an extension with the id `web`: the tool that fetches a page for the model
(decision [0136](0136-what-a-session-can-reach-and-ask-for.md) §6), installed on people's machines. Two extensions
cannot share an id: the list holds one entry per id, an install folder holds one, and an installed extension wins
over a shipped one, so the web pane would be missing wherever the tool is installed.

## Decision

1. **The web pane's extension is `browser`,** titled Browser. Its pane kind is `browser:page`, its commands and
   described actions are `browser.<name>` (`browser.open`, `browser.open-page`, `browser.go` and the rest).
2. **`web` stays the tool.** Nothing about it changes.
3. **A saved pane is `browser:page <address>`.** A bare address saved before 0184 still opens as one. No released
   app wrote `web:page`, so it is not read.
4. The `[requires] web` grant keeps its name: it names what is asked for (a web view), not an extension.

## Consequences

- A config written by a development build between 0184 and this decision holds `web:page`: that pane no longer
  opens. Edit it to `browser:page`.
- The id says less than "web pages" about files of this computer, which the pane also shows; the description says it.
- An extension id is now checked against the published list only at release (`pnpm release:views status` shows a
  version that is not this view's). Nothing refuses a clash earlier.
