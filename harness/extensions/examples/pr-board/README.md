# `pr-board`

A mod with no process and no code: two JSON files and the two lines of `orrery.toml` that point
at them. Plan 50 step 7; decisions
[0122](../../../docs/decisions/0122-a2ui-is-the-ui-format.md) and
[0124](../../../docs/decisions/0124-mods-a-surface-is-one-json-file.md). The guide is
[Mods](../../../../docs-site/extend/mods.md).

## What it shows

Drawn as the `design/genui` mockups draw them: PR board and Standup are two tabs in the right pane.

| File | Where | What |
|---|---|---|
| `pr_board.json` | right pane, `PR board` | `open`, `need review`, `CI failing` and `reviewed today` on top; the `All`, `Needs review` and `Mine` filter and `updated 2 minutes ago`; per pull request its state (`needs review`, `open`, `draft`), `#214 A2UI surfaces`, `ana · 2 hours ago`, then `Review` and `Open` |
| `standup.json` | right pane, `Standup` | `Today · 2026-11-08.md` with its Done, Next and Blocked, `Draft today's note`, and the last days with each day's first next step |
| `exit_code.json` | under each finished `bash` call | `ok · exit 0 · 1.2s` |

- **Settings:** `repo` under `[extensions.pr-board]` names the repository (`${/settings/repo}`);
  `me`, your GitHub login, fills `Mine`.
- **Feeds:** `prs` GETs `api.github.com/repos/<repo>/pulls` every 120 s; `review`, `failing` and
  `mine` are GitHub searches (`review:required`, `status:failure`, `author:<me>`) every 300 s.
  `days` reads `notes/standup/*.md` newest first: each note's `# Done`, `# Next` and `# Blocked`
  bullets.
- **State:** `filter` (which list shows) and `reviewed`, kept per workspace.
- **Prompts:** `Review` sends `Review PR #214: A2UI surfaces.` as `pr-board`'s message and counts
  it in `reviewed` (`prompt.send` with `inc`). `Draft today's note` only fills the input.
- **Rules:** a notification when new pull requests arrive (at most once every 10 minutes), and when
  a standup note changes.
- **An attached line:** `exit_code.json` sits under each `bash` tool row (`/site/status`,
  `/site/exit`, `/site/took`).
- **Hiding the pane:** `Right pane · 2` under the input in the desktop app and Cloud web, `ctrl+p` in the
  TUI. The mods keep running; the pane comes back on the tab it showed.

## Install and run

```bash
orrery install ./harness/extensions/examples/pr-board --yes
orrery
```

Then, in `~/.orrery/config.toml`:

```toml
[extensions.pr-board]
repo = "rust-lang/rust"
me = "your-github-login"
```

The install prints the reach card: it fetches from `api.github.com`, reads
`notes/standup/*.md`, sends no keys, and sends prompts to the agent. `--yes` grants `run.send`.

To remove it: `orrery remove pr-board`.

## Check

```bash
orrery ui preview ./orrery.toml --name board --data preview.json --width 40
orrery ui preview ./orrery.toml --name standup --data preview.json --width 40
orrery ui preview ./exit_code.json --data site.json
```

The first checks `pr_board.json` as the host loads it, prints its reach card and draws it with
two sample rows; it fetches nothing.

## Limits

- **Unauthenticated:** GitHub allows 60 requests an hour per address without a key, and 10 searches
  a minute, so the list waits 120 s and the searches 300 s. A private repository needs a key: add
  `"headers": { "Authorization": "Bearer ${/creds/github}" }` to the feed and set
  `GITHUB_API_KEY` in the environment Orrery starts in; the reach card then lists `github`.
- **Stale between fetches:** a pull request opened a minute ago shows up to 2 minutes late;
  `feed.refresh` on a button fetches now.
- **No `repo`:** the callout says `the feed needs the setting `repo``, with the line to add.
  A private repository answers 404 without a key.
- **A failed fetch** (offline, rate-limited, a 404) keeps the last rows and shows its `error` in
  the callout.
- **`/site/exit`** is the command's exit code: `0` when it succeeded, `n` when it exited `n`.
  A call stopped before it finished has none, and shows `exit ` with nothing after it.
- **State is shared** by every session in the workspace.
- **No CI or size per row:** each needs a call per pull request, and a feed is one GET (decision
  0124). The `CI failing` count comes from one search instead.
- **No `me`:** `Mine` shows nothing, and its feed's error names the setting.
- **No notes:** Standup says `No notes in notes/standup/ yet.`; a note without one of the three
  headings shows that list's empty line.
