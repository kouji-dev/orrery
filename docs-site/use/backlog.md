---
title: Backlog
section: Use
order: 6.85
---

# Backlog

The `backlog` extension is a tab in [the ADE](ade.md): a short list of tickets for the folder of the agent you are
looking at, each **To do**, **Doing** or **Done**, and an agent started on any of them.

```bash
orrery install harness/extensions/views/backlog
```

Open it from the command list (`ctrl+space :`, **Backlog**).

## Use it

The tab shows one state at a time, with how many tickets each holds and the file they live in
(`To do 4 · Doing 1 · Done 7 · …/.orrery/backlog.json`).

| Key | Does |
|---|---|
| `←` `→` | The state shown |
| `↑` `↓` | The ticket |
| `a` | A new ticket: a title, then notes (optional). `enter` saves, `esc` cancels. |
| `e` | Edits the ticket |
| `[` `]` | Moves it back or on: To do, Doing, Done |
| `d` | Deletes it, after `y` (`n` keeps it) |
| `s` | Starts an agent on it |
| `r` | Reads the file again |

On [the desktop](desktop.md) the states are tabs, a press selects a ticket, and its row has **Start an agent**,
**Edit**, the moves and **Delete**; **Add ticket** and **Edit** open a dialog. The keys are the same.

**Start an agent** copies the ticket (its title, then its notes) to the clipboard, opens New agent with the folder
filled in, and moves a To do ticket to Doing. Pick the agent and press Start, then paste the ticket into it.

## The file

The tickets are `.orrery/backlog.json` in the agent's folder, made on the first save. It is plain JSON, so it can
be committed with the project, or kept out with `.gitignore`:

```json
{
  "version": 1,
  "tickets": [
    { "id": "t1k2x9ab", "title": "Retry failed webhooks", "notes": "Three times, with backoff.", "state": "todo", "created": 1764763200000, "updated": 1764763200000 }
  ]
}
```

`state` is `todo`, `doing` or `done`; `created` and `updated` are milliseconds since 1970. A ticket with no title
is dropped when read; a missing field takes its default (`todo`, empty notes).

## Limits

- **One list per folder**, the agent's. Agents in two worktrees of one repository have two lists, unless the file
  is committed and pulled.
- **Start an agent does not type the ticket in.** It is on the clipboard: paste it once the agent runs. In the
  terminal ADE the clipboard is Orrery's own, so it pastes inside Orrery only; when the copy fails, the notice says
  to copy the text by hand.
- **Two windows saving at the same moment**: each save reads the file again first, so a change made elsewhere is
  kept; two at the same instant, the last wins.
- **A file that is not valid JSON** is not overwritten: the tab says so, and to fix or delete it.
- **No due dates, owners, labels or links** to an issue tracker; a ticket is a title and notes.
- **The list is not read again by itself**: an edit of the file by hand or by an agent shows on `r`.
- **It asks to read and write `.orrery/backlog.json`** in the agent's folder, and nothing else.
