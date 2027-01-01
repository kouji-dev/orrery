# Browser

A web page, or a file or folder of this computer, in a pane beside a session or in a folder of its own. Its address bar, Back, Forward, Reload, History, Give this page a folder and Open in your browser are drawn by `views/page.tsx`.

`[app.folder]` gives it a folder in the sidebar when it is installed: the page fills it, with no session around it. The folder button in the bar of a page beside a session, **Give this page a folder**, copies the page's address into a new folder named by its title; the pane stays where it is. Pin the folder from its menu to keep it in the top bar. In a folder the button is not drawn.

## Actions

An agent in a session runs these with `orrery command run browser.<id> --input '{...}'` ([What agents can do in the app](../../../../docs-site/automate/agents-in-the-app.md)). All are exposed. `page` is optional everywhere it appears: a page id from `open-page` or `pages`; without it, the page in the asking session's tab (the focused one first), else the focused page, else the first. A page in a folder is only taken by its page id.

| Id | Input | Returns | Does |
|---|---|---|---|
| `browser.open-page` | `url`, `session?`, `place?` | `page`, `url` | Opens a page beside the session (default: the asking one, else the focused pane). `url` is a web address or a local file or folder. With `place` = `folder` it makes a folder for it, not pinned and behind what is in front; `session` is then refused. |
| `browser.go` | `url`, `page?` | `page`, `url` | Navigates an open page. |
| `browser.back` | `page?` | `page`, `url` | One page back. |
| `browser.forward` | `page?` | `page`, `url` | One page forward. |
| `browser.reload` | `page?` | `page`, `url` | Reloads; serves a local file again after it failed. |
| `browser.pages` | none | `pages` (`page`, `url`, `title`, `place`) | Lists open pages; `place` is `pane` or `folder`. |
| `browser.current` | `page?` | `page`, `url`, `title`, `loading`, `error` | Reads a page's address, title and last failure. |
| `browser.close` | `page?` | `page` | Closes the pane; refused for a page in a folder. |
| `browser.open-in-browser` | `page?` | `url` | Opens the address in the person's browser. |
| `browser.history` | `page?` | `visits` (`url`, `title`, `at`) | The pages visited, newest first. |
| `browser.read` | `page?` | `page`, `url`, `title`, `text`, `headings`, `fields`, `cut`, `note` | Copies what a page of this computer, beside the asking session, says ([what it leaves out](../../../../docs-site/automate/agents-in-the-app.md#read-the-page-beside-you)). |

The handlers are in `views/actions.ts`, registered by `views/open.tsx` (the one entry the app always loads, so a call works with no page open) and described the same in `orrery.toml`; `test/actions.test.ts` checks the two agree. The button `[action.open]` and the command `browser.open` are unchanged.

## Comments on a page

**Comment** in the bar (`ctrl+m`) lets the person press a part of a page and write to the session's agent ([Comment on a page](../../../../docs-site/use/desktop.md#comment-on-a-page), decision 0225). `views/comment.tsx` draws it, `views/pick.ts` checks what a page answers and keeps the place, and `views/in-page.ts` is the one script that runs in a page.

The command `browser.show-comment` (the session's name, the place as JSON) opens the page of a comment at its part: the app runs it from **Comments**. An agent's place is `at` = the address, a space, a CSS path.

## Limits

- **Refused with the fix:** an empty address, a scheme other than http, https or a file of this computer, an unknown page id, no page open, Back or Forward with nothing there, a file of this computer sent to the browser.
- **A page in a folder is the person's:** no action takes it without its page id or closes it, and every action tells its address without `name:password@`, query and fragment, where a sign-in may be. A folder not opened since Orrery started is not in `pages`.
- **`open-page` in a folder answers when the folder is made,** before its page loads: read `current` for that. Orrery refuses more than 12 folders for one extension.
- **An Orrery Desktop without folders for extensions** draws no folder button and refuses `place` = `folder`, asking to be updated; the rest works.
- **Each folder and each pane is its own copy of the page,** with its own memory and History. A folder once opened keeps its page loaded, and it may play sound while hidden.
- **`go`, `back`, `forward`, `reload` answer when the page took the order,** not when it finished loading, and the returned `url` can still be the previous page: read `current` (`loading`, `error`).
- **A page answers only while its pane runs:** a call to a page that does not answer fails after 10 seconds saying so.
- **Two agents driving one page at once** share one order slot: the later order replaces an unread earlier one.
- **No stop, no clear history, no press, no typing:** only `read` gives what a page shows, and no action touches History's contents.
- **`read` needs a proved session** and a page of this computer in that session's tab. It is refused for a page in a folder, another site, and in WSL or a container that hides `ORRERY_SESSION_PROOF`.
- **Local files** are served by the app on loopback exactly as the address bar does it; the address returned for them is the one typed, and `current` shows the `file:///` one.
- **No permission question:** an exposed action runs unasked, so an agent can open any http(s) address in the person's session.
