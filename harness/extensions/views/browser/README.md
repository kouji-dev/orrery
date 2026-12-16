# Browser

A web page, or a file or folder of this computer, in a pane beside a session. Its address bar, Back, Forward, Reload, History and Open in your browser are drawn by `views/page.tsx`.

## Actions

An agent in a session runs these with `orrery command run web.<id> --input '{...}'` ([What agents can do in the app](../../../../docs-site/automate/agents-in-the-app.md)). All are exposed. `page` is optional everywhere it appears: a page id from `open-page` or `pages`; without it, the page in the asking session's tab (the focused one first), else the focused page, else the first.

| Id | Input | Returns | Does |
|---|---|---|---|
| `browser.open-page` | `url`, `session?` | `page`, `url` | Opens a page beside the session (default: the asking one, else the focused pane). `url` is a web address or a local file or folder. |
| `browser.go` | `url`, `page?` | `page`, `url` | Navigates an open page. |
| `browser.back` | `page?` | `page`, `url` | One page back. |
| `browser.forward` | `page?` | `page`, `url` | One page forward. |
| `browser.reload` | `page?` | `page`, `url` | Reloads; serves a local file again after it failed. |
| `browser.pages` | none | `pages` (`page`, `url`, `title`) | Lists open pages. |
| `browser.current` | `page?` | `page`, `url`, `title`, `loading`, `error` | Reads a page's address, title and last failure. |
| `browser.close` | `page?` | `page` | Closes the pane. |
| `browser.open-in-browser` | `page?` | `url` | Opens the address in the person's browser. |
| `browser.history` | `page?` | `visits` (`url`, `title`, `at`) | The pages visited, newest first. |

The handlers are in `views/actions.ts`, registered by `views/open.tsx` (the one entry the app always loads, so a call works with no page open) and described the same in `orrery.toml`; `test/actions.test.ts` checks the two agree. The button `[action.open]` and the command `browser.open` are unchanged.

## Limits

- **Refused with the fix:** an empty address, a scheme other than http, https or a file of this computer, an unknown page id, no page open, Back or Forward with nothing there, a file of this computer sent to the browser.
- **`go`, `back`, `forward`, `reload` answer when the page took the order,** not when it finished loading, and the returned `url` can still be the previous page: read `current` (`loading`, `error`).
- **A page answers only while its pane runs:** a call to a page that does not answer fails after 10 seconds saying so.
- **Two agents driving one page at once** share one order slot: the later order replaces an unread earlier one.
- **No stop, no clear history, no page content:** the actions move and read the page's address and title, never its text, and do not touch History's contents.
- **Local files** are served by the app on loopback exactly as the address bar does it; the address returned for them is the one typed, and `current` shows the `file:///` one.
- **No permission question:** an exposed action runs unasked, so an agent can open any http(s) address in the person's session.
