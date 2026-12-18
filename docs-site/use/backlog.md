---
title: Backlog
section: Use
order: 6.85
---

# Backlog

The `backlog` extension is a tab in [the ADE](ade.md): a short list of tickets for the folder of the agent you are
looking at, each **To do**, **Doing** or **Done**, with tags, and any of them sent to that agent as its prompt.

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
| `a` | A new ticket: a title, notes and tags, comma separated (both optional). `enter` saves, `esc` cancels. |
| `e` | Edits the ticket |
| `[` `]` | Moves it back or on: To do, Doing, Done |
| `d` | Deletes it, after `y` (`n` keeps it) |
| `s` | Sends it to the agent's session (asked first) |
| `o` | Starts it in a new session: New session opens in the folder with the ticket as its first prompt |
| `c` | Copies it (its title, then its notes) to the clipboard |
| `r` | Reads the file again |

In the terminal a ticket's tags follow its title (`Fix login  #ui  #bug`); there is no tag filter or ticket page
there.

On [the desktop](desktop.md) the states are tabs, each card shows its tags, and a row of every tag (with its count)
sits above the tabs: press a tag to show only its tickets, several to show tickets holding any of them, **Clear** to
show all. The filter is the tab's own: it is not saved and starts empty.

Pressing a ticket (or `enter`) opens its page in place of the board; **Back** or `esc` returns. The page has:

- the **title**, edited in place (`enter` or **Save**);
- the **state**: To do, Doing or Done;
- the **tags**: `×` removes one, the field adds one on `,` or `enter`;
- the **notes**, shown as Markdown; **Edit** turns them into a text field (**Save notes**, or `esc` to drop the edit);
- when it was created and last updated;
- **Send to *session*** (the session it is typed into, by name), **Start in a new session**, **Copy prompt** and
  **Delete** (asked first).

**Add ticket** and `e` open a dialog with the title, the notes and the tags. The other keys are the terminal's.

**Send to *session*** (`s`) types the ticket (its title, then its notes) into the session the tab belongs to (the
focused agent, else the last one focused) and presses Enter. The app asks first: *backlog wants to type this into
claude · shop*, with **Send**, **Cancel** and **Always for backlog**. Once the send is accepted, a To do ticket moves to
Doing and a notice says where it went. Nothing is sent, and the ticket stays where it is, when:

| What happened | The tab says |
|---|---|
| No agent open | No session to send the ticket to: open one in the folder, start in a new session, or copy the prompt. |
| The session has stopped | *name* has stopped: restart it, start in a new session, or copy the prompt. |
| The session is a plain shell (desktop) | *name* is a plain shell: start an agent there, start in a new session, or copy the prompt. |
| You press Cancel | The app's refusal and its fix. |
| The send failed | The ticket was not sent, and why: try again, start in a new session, or copy the prompt. |

**Start in a new session** (`o`) opens New session with the folder as its directory and the ticket (its title, then
its notes) as its **First prompt**, and moves a To do ticket to Doing once the dialog opens. Pick the agent and press
Create: the app asks before it types the prompt in. An older app, one that does not take a first prompt there, gets
the folder alone and the ticket on the clipboard instead, to paste once the agent runs; when that copy fails the
notice says to copy the text by hand.

**Copy prompt** (`c`) puts the same text on the clipboard, to paste anywhere.

## Agents can drive it

An agent in a session runs Backlog's actions with `orrery command run backlog.<id>` ([What agents can do in the
app](../automate/agents-in-the-app.md)), on the backlog of its own session's folder (else the focused session's):

| Action | Input | Answers |
|---|---|---|
| `backlog.list` | `state` (optional: `todo`, `doing` or `done`) | `tickets`: each `{ id, title, notes, state, tags }` |
| `backlog.add` | `title`, `notes` and `tags` (optional) | `id` |
| `backlog.edit` | `id`, and any of `title`, `notes`, `tags` | `id` |
| `backlog.move` | `id`, `state` | `id`, `state` |

An empty title, an unknown id or state, or tags that are not strings are refused with what to pass; nothing is
written then.

## The file

The tickets are `.orrery/backlog.json` in the agent's folder, made on the first save. It is plain JSON, so it can
be committed with the project, or kept out with `.gitignore`:

```json
{
  "version": 1,
  "tickets": [
    { "id": "t1k2x9ab", "title": "Retry failed webhooks", "notes": "Three times, with backoff.", "state": "todo", "tags": ["api"], "created": 1764763200000, "updated": 1764763200000 }
  ]
}
```

`state` is `todo`, `doing` or `done`; `created` and `updated` are milliseconds since 1970. `tags` are lowercase and
trimmed, each once, at most 8 to a ticket and 24 characters each; one that breaks a rule is dropped when read. A
ticket with no title is dropped when read; a missing field takes its default (`todo`, empty notes, no tags: a file
from before tags reads as is). A field the tab does not know is kept when it saves.

## Limits

- **One file per workspace**, the agent's folder.
- **No sync between machines**: the file is local; commit and pull it to share it.
- **Last write wins** when two windows edit the same ticket at the same moment (see below).
- **Tags are free text**: no colours, no list of allowed tags, no rename across tickets; a typo is a new tag.
- **The terminal has no tag filter and no ticket page**: tags show on the row and are typed in the form.
- **One list per folder**, the agent's. Agents in two worktrees of one repository have two lists, unless the file
  is committed and pulled.
- **Start sends to the tab's session only**: the focused agent, else the last focused. It does not open a new
  agent; **Start in a new session** does.
- **Start in a new session types the ticket only after you say yes**, once the agent is created; on an older app it
  is on the clipboard, to paste. The ticket moves to Doing when New session opens, even if you then close it without
  creating.
- **It types into whatever runs there.** A shell is caught on the desktop only (a session made from Run is an
  agent); in the terminal ADE, or a CLI typed into a desktop shell, the ticket is typed as is. Send it while the
  agent waits for input: typed mid-turn, it queues or interrupts as that agent decides.
- **Doing means sent, not read**: the ticket moves once the app typed it, whatever the agent then does with it.
- **Copy prompt in the terminal ADE** uses Orrery's own clipboard, so it pastes inside Orrery only; when the copy
  fails, the notice says to copy the text by hand.
- **Two windows saving at the same moment**: each save reads the file again first, so a change made elsewhere is
  kept; two at the same instant, the last wins.
- **A file that is not valid JSON** is not overwritten: the tab says so, and to fix or delete it.
- **No due dates, owners or links** to an issue tracker; a ticket is a title, notes and tags.
- **The list is read again by itself only while the tab is shown**: an edit of the file by hand, by an agent or by
  another window shows within a moment; hidden, nothing is read, and the tab reads once when shown again. A folder
  with no file yet is not watched: its first save elsewhere shows when the tab is shown again, or on `r`.
- **Agents cannot delete a ticket** or send one to a session: those stay the person's, in the tab.
- **An agent's action needs the tab loaded**: the app loads the view on the first call, so a call can take a moment.
- **It asks to read and write `.orrery/backlog.json`** in the agent's folder, and nothing else; each send is asked
  for by the app, unless you chose **Always for backlog**.
