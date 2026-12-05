---
title: Cost of Claude Code sessions
section: Use
order: 6.8
---

# Cost of Claude Code sessions

The `cost` extension is a view beside the agent in [the ADE](ade.md) (right of it, as Changes is). It reads the
session files Claude Code writes, counts each answer's tokens, and prices them at Anthropic's API list prices: what
today, the last 7 days and the last 30 days would cost on the API, by day, by session and by project.

It only reads. It sends nothing anywhere and asks for no network.

## Set it up

A view cannot know your home folder: say where Claude Code keeps its sessions, in `config.toml`.

```toml
[extensions.cost]
claudeProjects = "C:/Users/you/.claude/projects"   # or "/home/you/.claude/projects"
```

Then install it and open the ADE:

```bash
orrery install harness/extensions/views/cost
orrery --ade
```

Without the key the view says what to add. The key is
[`extensions.cost.claudeProjects`](../reference/config-keys.md#extensionsid).

## What it shows

- **Three totals** at the top: `Today $1.20 · 7 days $8.45 · 30 days $31.02`.
- **By day**: a bar per day of the range chosen (7 days for Today), its height the day's cost (its tokens when
  nothing is priced).
- **Sessions** in the range, the latest first: the project, the model it used most, its tokens in, out and cached,
  and its cost.
- **Projects** in the range, the dearest first, with their tokens and cost.
- The last line says the date of the prices and that only Claude Code's sessions count.

| Key | Does |
|---|---|
| `t` | The range: Today, 7 days, 30 days (also the toggle at the top) |
| `r` | Reads the session files again |

### Where the numbers come from

- Each session file is `<claudeProjects>/<project>/<session>.jsonl`. Every answer of the model in it carries its
  tokens: input, output, cache writes and cache reads. An answer written several times while it streamed counts
  once.
- A project is named after the folder the session ran in.
- The prices are a table in the extension, written on **2026-12-03** from Anthropic's published list, in US dollars
  per million tokens. Cache writes cost 1.25 times the input price (2 times for a one-hour cache); cache reads
  have their own price. Claude Haiku 5.5 costs more above 100K tokens of prompt, as Anthropic prices it.
- A model the table does not know is counted and not priced: its cost reads `unknown`, and a total that holds some
  reads `$1.20 + unknown`. It never guesses.

## Limits

- **Claude Code only.** Other agents' sessions (Codex, Gemini CLI, pi, Orrery's own) are not read.
- **List prices, not your bill.** A subscription (Pro, Max), a discount, batch pricing or another provider's price
  is not what it shows: it says what the tokens would cost on Anthropic's API.
- **The prices are as of their date.** When Anthropic changes them, the table changes with a new version of the
  extension; until then the old prices apply, to old sessions too.
- **At most 200 session files** are read, in the order the folder lists them, not the newest first; the rest are
  named as not counted. A file over 4 MiB is not read (a view may read no more in one call); the view says how many.
- **It reads everything each time** it opens and on `r`, eight files at a time: with many sessions that is a few
  seconds and some memory. It does not read again by itself while Claude Code works.
- **A line Claude Code was writing** when it was read is skipped; `r` counts it later.
- **Days are your computer's**: a session that ran past midnight is split between two days.
- **It reads on the agent's machine.** The folder is read where the agent you are looking at runs; on another
  machine, write that machine's path.
- **It asks to read `.claude/projects` folders** (`[requires] read`), so a folder named otherwise is refused, with
  the fix.
