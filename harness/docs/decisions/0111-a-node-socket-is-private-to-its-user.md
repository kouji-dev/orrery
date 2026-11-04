# 0111 · A node's socket is private to its user

**Status.** accepted (the user, 2026-11-04)
**Date.** 2026-11-04
**Amends.** [0110](0110-one-platform-layer.md): `Channels` gains `shared_name`.

## Context

The pipe listener lets a client in with no token, on the reasoning that a pipe is on this machine. That says
nothing about which user: on macOS the socket was a file in `/tmp`, on Linux an abstract name any local user can
dial. On a shared machine another person could reach your sessions.

## Decision

1. **On Unix, a node's or `serve`'s pipe is a socket in `/tmp/orrery-<uid>/`,** made `0700`. Windows keeps its named pipe.
2. **Both ends refuse that folder** if it is a link, is someone else's, or others can enter it. The message says to
   remove it. Dialling a squatter's socket would hand them the client's prompts and token.
3. **The names on the wire do not change** (`pipe:orrery-node-<hash>`): the mapping is in `orrery-platform`.

## Consequences

- No protocol or client change; a pipe client still needs no token.
- A socket left by a crash is cleared when the next listener starts, if nothing answers on it.
- Root's node is not reachable over the pipe by another user on the machine, which it was on Linux.
- A client that dials the socket itself must use the full path.

## Open questions

- **Loopback HTTP.** A request from loopback needs no token ([the wire](../../../docs-site/automate/wire.md)), so another
  user on the machine can still reach a node's HTTP listener, on every OS. This decision does not close that.
