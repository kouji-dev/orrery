---
title: serve and attach
section: Automate
order: 2
---

# `serve`, the node and `attach`

A kernel can run without a client, and any number of clients can attach to it: a second terminal, an editor, a script.

## `orrery serve`

Starts one kernel, prints its endpoints, and keeps running until stopped:

```bash
orrery serve
```

```text
pipe:orrery-<session>
http://127.0.0.1:53124
```

stdout is only the endpoints, most local first. `--listen pipe:<name>` or `--listen <host:port>` picks one transport.

![Start a run over HTTP with curl](../media/serve-run.mp4)

## `orrery node`: one per machine

![Start the node, check it, then stop it](../media/node-attach.mp4)

The node is the long-running form: one kernel per machine, holding many sessions. Any terminal on the same machine reaches it without a token.

```bash
orrery node up              # start it in the background
orrery node up --install    # ...and at every login
orrery node status          # pid, endpoints, sessions (--json for a script)
orrery node token --name ci # a token for a client on another machine
orrery node down            # stop it (--uninstall also stops it starting at login)
```

`node up --listen <addr>` binds its HTTP listener; anything other than loopback takes clients with a token only. Sessions survive `node down` and a restart: they come back `hibernated` and resume on the first attach or message.

A corrected clock does not hide a running node: `node status` and the other commands know it by its process, not by the time. A node started by an older version keeps the old check until it restarts, and an older `orrery` always uses it.

## `orrery attach`

At a terminal, `attach` is the whole TUI on that session. With `-p`, `--json` or a pipe, it watches one run and exits.

| Target | Reaches |
|---|---|
| nothing | This machine's node, its first session. |
| `<session>` · `new` | That session, or a new one, on this machine's node. |
| `<machine>/<session>` | A session on another machine, through the relay (`orrery login` first). |
| `<name>` | A session of the desktop app on this machine, by its name ([below](#a-session-of-the-app)). |
| `<machine>/<name>` | A session of the app on another machine, through the relay or over SSH. |
| `http(s)://[token@]host:port` | A node's or `serve`'s listener, over its WebSocket `/ws`. `?session=<name\|id\|new>` picks one. |
| `ws(s)://…` | A WebSocket as given. |
| `pipe:<name>` | A pipe. |

```bash
orrery attach new
orrery attach 01a0df68 -p "carry on"
orrery attach http://10.0.0.5:7400 --token "$ORRERY_NODE_TOKEN"
orrery attach pipe:orrery-01a0df68 --since 120    # replay from sequence 120
```

A consent prompt can be answered from any attached terminal; the first answer wins.

## A session of the app

A session of [Orrery Desktop](../use/desktop.md) opens in any terminal, by its name, as it is there: an agent, a shell, an editor.

```bash
orrery attach --list         # what runs here
orrery attach shop           # open one
orrery attach box/shop       # one on another machine
orrery attach --list box/    # what runs there
```

```text
shop    working    claude  C:/code/shop
api     needs you  codex   C:/code/api
server  running    pwsh    C:/code/shop

open one  orrery attach shop      Ctrl+Q leaves it running
```

- **Ctrl+Q leaves.** The session goes on, and your terminal is as it was before. To use another key, set `[attach] leave` in your `config.toml` ([keys](../reference/config-keys.md#attach)).
- **One place at a time.** Opening a session gives it your terminal's size. Type in it in the app and the app has it back: your terminal says `shop is in use in another window`, and any key brings it here again. That key is not sent. When you leave, the app has its size back.
- **A name** is read as it is, then in any case. Two sessions with one name are refused with their ids: open one by its id.
- **Another machine** is reached through the relay when it is on your account, else over SSH when you added it (`orrery machine add`). A node's URL works too: `orrery attach "http://10.0.0.5:7400?session=shop"`.
- **For a script:** `--list --json` prints `{ "terminals": [...], "sessions": [...] }`, the rows of `terminal.list` and `sessions.list`. To read or type, use [`terminal.*`](wire.md#terminals).

### Limits

- Only what runs opens. A session that is stopped, or shown as a conversation, has no terminal: start it in the app.
- The last 500 lines of its output come with it. Bringing it back from the app, or falling far behind, writes them to your scrollback again.
- Images, links and line-drawing characters that were already on the screen do not come with it; what is printed next has them.
- A lost connection ends the attach with exit 6, and nothing tries again. The session runs on: attach to it again.
- A name with a `/`, a `:`, or a character a shell reads (a quote, `$`) opens by its id, which `--list` shows. `local/<name>` also works for a name with a `/`.
- The leave key never reaches the program. An editor's own terminal may take Ctrl+Q first: set another key.
- Over SSH it needs a key that works without a password, and opens the app's sessions only. For Orrery's own, `ssh` in and run `orrery attach` there.
- A relay or node URL with the session in its path opens Orrery's own sessions only: use `<machine>/<name>` or `?session=`.
- With a node older than this, a program's question to its terminal may be answered twice while the app shows the same session.

## Other machines

With an Orrery Cloud account, a node joined to a relay is reachable from anywhere you are signed in:

```bash
orrery node join https://<relay>     # once: device code, then it dials out and starts at login
orrery login https://<relay>         # on this terminal
orrery machines                      # your machines, and whether each is online
orrery sessions                      # their sessions
orrery attach <machine>/<session>
orrery handoff <session> --to <machine>   # move a session, with its uncommitted work
```

The relay carries frames and keeps nothing but routing. Joining twice changes nothing. See [Orrery Cloud and your machines](../use/cloud.md).

## Next

- [The wire protocol](wire.md): what a client sends and receives.
