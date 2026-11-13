---
title: The built-in tools
section: Use
order: 5.5
---

# The built-in tools

The `builtin` extension gives the model six tools: `read`, `write`, `edit`, `bash`, `grep` and `glob`. Each one goes through your [permissions](permissions.md): a path the rules do not let it read is neither read nor named.

| Tool | What it does |
|---|---|
| `read` | Reads a file, up to the call's output ceiling. A longer file comes back cut, and says so. |
| `write` | Replaces a file's contents, all or nothing, and shows the change as a diff. |
| `edit` | Replaces one run of text in a file (`old_text` to `new_text`, or every run with `replace_all`), all or nothing. |
| `bash` | Runs a command in the platform's shell (`/bin/sh`, or `cmd.exe` on Windows). |
| `grep` | Searches the files under `path` line by line, with a regex. |
| `glob` | Lists the files under `path` that match a glob such as `src/**/*.ts`. |

## How `grep` and `glob` walk

- They start at `path`, or the workspace when there is none.
- They skip every `.git`, and whatever a `.gitignore` inside the walk ignores, at any depth: `node_modules/`, `target/`, `*.log`. A `!` line brings a name back, as in git.
- `grep` reads `pattern` as a regex: `wor.d` matches `hello world`. A pattern that is not a valid regex, such as `call(`, is searched as the literal text, and the result says so.
- Paths come back relative to the workspace, with `/` on every platform, ready to hand to `read`. When `path` is absolute, they are relative to it.

## Limits

- **`edit` refuses a file that is not UTF-8 text** and leaves it as it was. Change it with `bash`, or replace it whole with `write`.
- **`edit` refuses a file longer than the call's output ceiling,** since rewriting it from the part it read would drop the rest.
- **A walk looks at 20,000 entries at most.** Past that, `grep` and `glob` end with a line saying the walk stopped: narrow `path`.
- **`max_matches` and `max_results` are 200 by default and at most 1,000.** A larger number is held to 1,000, and the result says when the cap was reached.
- **`grep` reads each file up to the call's output ceiling,** and names the files it only partly searched.
- **`grep` skips a file with a NUL byte in what it reads.** It has no lines to report.
- **Only `.gitignore` files inside the walk count.** One in a folder above `path`, `.git/info/exclude` and your global git excludes are not read. A name a `.gitignore` ignores, such as `.env`, is not found by `grep` or `glob`; `read` still opens it.
- **The `.gitignore` matcher is a small one:** `*`, `?`, `[a-z]`, `[!x]`, `**` and `\` escapes. A `?` or a `[...]` matches one byte, not one accented letter.
- **A regex is matched one line at a time,** so a pattern cannot span lines.
- **When `path` is relative and the rules hide every entry directly inside it,** paths may come back relative to a deeper folder.

## Web

The `web` extension gives the model one tool, `web.fetch`, to read a page. It is not installed by default:

```bash
orrery install web
```

`web.fetch` takes a `url` and an optional `max_bytes`. It sends a `GET` through Orrery's network broker, never a connection of its own, and returns:

| The page is | The model gets |
|---|---|
| HTML | Its text: scripts, styles and comments dropped, tags taken out, entities decoded, each link kept as `text (url)` with the URL made absolute. |
| Other `text/*` or JSON | The body as it is. |
| Anything else (an image, a PDF, a zip) | Its type and size, no body. |
| A redirect to another site | Where it points, so the model can fetch that URL in a call of its own. |

### What it asks

Every request is checked as `net(domain: <host>)` against your [permissions](permissions.md). The default rules say nothing about the network, so the first fetch is **refused**, and the message names the rule to add. Allow the hosts you trust, or be asked each time:

```toml
[permissions]
allow = ["net(domain: docs.rs)", "net(domain: developer.mozilla.org)"]
# or, to see a consent bar for every request:
ask = ["net(domain: *)"]
```

With `ask`, the consent bar shows `net(domain: <host>)`: `y` allows this request, `a` allows every host for the rest of the session. Under `orrery run -p` nobody can answer, so an `ask` refuses: name the hosts in `allow`.

### Limits

- **No JavaScript.** The page is the HTML the server sends. A page that draws itself in the browser comes back nearly empty.
- **No search.** There is no `web.search`: a search needs a search provider and usually a key, which Orrery does not choose for you. The model can only fetch URLs it has.
- **The body is cut at 256 KiB by default,** and at 1 MiB whatever `max_bytes` says. A cut result ends with a line saying how much was read, and `truncated` is true. The call's output ceiling can cut it sooner.
- **Only `http` and `https`.** `file:`, `ftp:`, `data:` and every other scheme are refused before anything is sent.
- **`GET` only,** with no cookies, no login and no headers of your own: a page behind a sign-in returns the sign-in page.
- **A redirect is followed only within the same site.** A move to another host comes back as its new URL, and fetching it is checked again under that host's rule.
- **An error status (404, 500) is a failed call** with the status, not the error page's text.
- **The HTML reader is a small one.** Preformatted text loses its layout, a table becomes lines, and a page that is not UTF-8 may show replacement characters.
- **It costs tokens.** A page's text goes into the model's context: 256 KiB of text is tens of thousands of tokens. Pass a smaller `max_bytes` when the start of a page is enough.
- **`ask = ["net(domain: *)"]` is every request on the network,** not only this tool's, so it may also ask before your model provider's own requests. Naming the hosts in `allow` does not.
