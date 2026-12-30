---
title: The built-in tools
section: Use
order: 5.5
---

# The built-in tools

The `builtin` extension gives the model six tools: `read`, `write`, `edit`, `bash`, `grep` and `glob`. Each one goes through your [permissions](permissions.md): a path the rules do not let it read is neither read nor named.

| Tool | What it does |
|---|---|
| `read` | Reads a file: whole when it fits one result, else as many of its lines as fit. `offset` is the line to start at, counted from 1, and `limit` how many lines. |
| `write` | Replaces a file's contents, all or nothing, and shows the change as a diff. |
| `edit` | Replaces one run of text in a file (`old_text` to `new_text`, or every run with `replace_all`), all or nothing. |
| `bash` | Runs a command in the platform's shell (`/bin/sh`, or `cmd.exe` on Windows). |
| `grep` | Searches the files under `path` line by line, with a regex, or one file when `path` is a file. |
| `glob` | Lists the files under `path` that match a glob such as `src/**/*.ts`. |

## Reading a long file

How much one result may hold depends on the model's window ([Tool output](../extend/context-and-memory.md#tool-output)). When a file is longer, `read` ends with the lines it gave and the next call:

```text
[lines 700 to 720 of 1843. For more: offset 721]
```

An output Orrery cut works the same way: the cut says which lines are left out, where the whole output is, and the `offset` to read it from. `grep` on that file finds a line anywhere in it.

## Changing a file

- **`edit` does not mind line endings.** `old_text` with `\n` finds the lines of a file with `\r\n` (Windows), and the reverse. The new lines take the ending of the place they go to; every other byte of the file stays as it was. Two texts that differ in line endings only are used as they are: that is how to change them.
- **`write` and `edit` leave a file alone when it is not UTF-8 text.** Windows-1252 or UTF-16, common in older projects, cannot be shown whole: `read` puts `�` or a zero byte where it cannot, and says so in a line at the end. Both refuse such a file, since what it holds would be lost. A shell command can change it in its own encoding, or delete it first when nobody needs what it holds.

## Arguments a tool does not take

The tool runs, and its first line names them: ``[ignored: grep takes no `glob`. It takes pattern, path, max_matches]``. Two are refused, because without them the call would do something else than asked: `append` on `write`, and `background` or `run_in_background` on `bash`. A `description` on `bash` is taken without a word.

## How `grep` and `glob` walk

- They start at `path`, or the workspace when there is none. A path that is not there is an error, not "no match".
- They skip every `.git`, and whatever a `.gitignore` inside the walk ignores, at any depth: `node_modules/`, `target/`, `*.log`. A `!` line brings a name back, as in git.
- `grep` reads `pattern` as a regex: `wor.d` matches `hello world`. A pattern that is not a valid regex, such as `call(`, is searched as the literal text, and the result says so.
- Paths come back relative to the workspace, with `/` on every platform, ready to hand to `read`. When `path` is absolute, they are relative to it.

## Limits

- **The middle of one line longer than a result cannot be read by `read`.** It gives the start, and the `offset` of the next line. A shell command reaches the rest.
- **`read` says how many lines a file has only when it reached the end.** It reads 1 MiB at a time and stops when the result is full.
- **Each part is found from the start of the file,** so parts far into a very large one take longer, and each MiB read is two lines in the audit log: going through a very large file part by part can push older lines out of it.
- **A file over 1 MiB is read in several pieces,** and a rule that asks, asks for each one, unless you answer "always".
- **`read` and `grep` on one file stop at three quarters of the call's time,** give what they found and say how far they got.
- **`grep` on one file looks at the first 1 MiB of a line,** and says so when a line is longer.
- **A file can end in words that look like a tool's note,** such as `[lines 1 to 40 of 900]`. They are the file's own text.
- **`bash` keeps the first and the last part of an output over 1 MiB,** with a line between them that says how much is left out. The middle is not in the kept file either: send the output to a file to read all of it.
- **Past 64 MiB `bash` stops reading,** and a line at the end says so. Most commands then end with an error of their own; one that ignores it runs until its time limit.
- **A program a command left running** can hold the output open. Under 1 MiB `bash` waits for it up to the time limit; past it, half a second after the command ended.
- **A command stopped by a signal** (macOS, Linux) is a failure, `no-exit-code`, also when it printed something.
- **`edit` and `write` refuse a file that is not UTF-8 text** and leave it as it was. Where the agent may not run `bash`, as under `orrery run -p` with no rule for it, such a file cannot be changed at all.
- **They also refuse a file with a zero byte,** such as an image or UTF-16 without a mark, also when the rest is UTF-8.
- **`write` cannot tell when the first bytes that are not text come after the call's output ceiling** (1 MiB), or when the rules let it write a file but not read it. It then replaces the file.
- **`write` keeps nothing of the old file's form:** its line endings and its byte order mark are those of the text it was given.
- **When `edit` replaces lines of both kinds of ending at once,** the new text goes in with the endings it was sent with.
- **Places that differ in line endings only count as the same text,** so `edit` may ask for a longer `old_text` in a file that mixes them.
- **`edit` refuses a file longer than the call's output ceiling,** since rewriting it from the part it read would drop the rest.
- **A walk looks at 20,000 entries at most.** Past that, `grep` and `glob` end with a line saying the walk stopped: narrow `path`.
- **`max_matches` and `max_results` are 200 by default and at most 1,000.** A larger number is held to 1,000, and the result says when the cap was reached.
- **In a folder, `grep` reads the first 1 MiB of each file,** and names the files it only partly searched. Give it one of them as `path` to search the whole of it.
- **`grep` skips a file with a NUL byte in its first 1 MiB.** It has no lines to report. When that file is its `path`, it says so.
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
