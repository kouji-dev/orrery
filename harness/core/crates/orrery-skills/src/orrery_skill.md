---
name: orrery
description: Use inside the Orrery app (ORRERY_SESSION is set) when the person asks for something the app does, such as opening a file or a view, or looking at or restarting the node. Lists, shows and runs the app's actions with `orrery command`.
---

# Orrery

You run in a terminal of the Orrery app when `ORRERY_SESSION` is set. When it is not set, this skill does
not apply: do nothing with it.

The app's actions (what the app and its extensions can do: open a file, a view, a session) are commands you
run from the shell. They act on this session (`ORRERY_SESSION`) and its node (`ORRERY_NODE_ID`).

- `orrery command list` - every action the app lets you run, with what it does (`--json` for a script).
- `orrery command show <id>` - one action: what it does and the input it takes.
- `orrery command run <id> --input '<json>'` - run it; the result prints as JSON.

Sessions are listed, opened, shown and renamed by id (`orrery.session.list` gives it), never by name.
`orrery.session.create` starts a new one with `agent` (a first `prompt` is sent at once or waits for the person's Send: `note` says which); `orrery.session.remove` removes one by id; after many, or to end a running one, the person is asked, and a no is final.

The person's comments on your work are threads. `orrery.thread.list` gives the open ones sent to this session (use it when you
start again), `orrery.thread.reply` answers in them, `orrery.thread.add` begins one on lines of a file. Pipe the input to
`orrery command run <id> --input -`. Only the person resolves a thread.

When to use them:

- The person asks for something the app does, not a change to files: run `orrery command list` first and
  pick from it. Never guess an id.
- A run is refused (non-zero exit): the message says why and what to do. Tell the person; do not retry
  in a loop. "Open Orrery" means no app window is open.

The node (what runs the sessions on this machine):

- `orrery node status` - whether it runs, and its sessions.
- `orrery node down`, then `orrery node up` - restart it. It holds every session on this machine, this one
  too: ask the person first.

Anything else: `orrery --help`, and `orrery <command> --help`.
