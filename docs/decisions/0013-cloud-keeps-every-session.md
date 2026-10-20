# 0013 · In Cloud mode, Cloud keeps every session in full

**Status.** accepted, settled with the user on 2026-10-17; §6 and §7 amended by [0018](0018-replay-from-the-writer-cloud-when-it-is-gone.md)
**Date.** 2026-10-17
**Amends.** [0001](0001-one-runtime-many-machines.md) §3 ("never holds … code"), superseded for a
joined machine's sessions, and its "Rules out" line on the same point; `vision.md` §1 ("One session,
every screen") and §4 invariant 5 is restated below. Harness decision 0006 (proposed) is the local
store's shape; this decision is what leaves the machine.

## Context

As of 2026-10-17, a session lives only in the node's `<workspace>/.orrery/sessions.db`. Cloud holds
a summary (state, tokens, cost, `ctx_pct`, a 500-line log tail), and the relay keeps nothing. Turn a
machine off and its sessions are gone from every other screen: they can't be read, and they can't be
continued anywhere else. The owner wants Cloud to work like claude.ai does with Claude Code: the
conversation is kept server-side, readable while the person is away and continuable from any of the
account's machines.

A standalone `orrery` must not change. A person who never joins Cloud keeps everything local.

## Decision

1. **Two modes.**
   - Standalone (not joined): the session store is local only, exactly as today.
   - Joined (Cloud mode): the node also replicates every session to Cloud.
   - Joining is the switch. The code ships behind the CLI's `cloud` feature (harness decision 0059).
2. **Everything in the session, not a summary.** That means the `turns` (messages, tool calls and
   results, reasoning), the `entries` (runs, agents, commands, settings, consent, handoffs), the
   `events` and the blobs they reference. Cloud stores the index in its database and large payloads
   in object storage.
3. **One writer per session, held by Cloud.**
   - The lease is a Cloud row `(session, machine, epoch, expires_at)`, changed only by
     compare-and-swap. Every transfer increments `epoch`, which acts as a fencing token.
   - Expiry is decided by Cloud's clock alone. The node renews with a relative TTL.
   - A standalone node keeps the local pid lease (`orrery-ext-session-sqlite/src/writer.rs`).
4. **Local first, then an outbox.**
   - Every append is written to `sessions.db` first. It is then pushed in strict sequence order,
     each push carrying its `epoch`.
   - Cloud upserts on `(session, epoch, seq)` with a content hash. It refuses a stale epoch, and
     answers a gap with `409 expected=N`.
   - A blob is uploaded before the entry that references it.
   - An outbox survives restarts. Nothing written locally is lost.
5. **A lost lease forks; nothing is merged silently.** A node whose lease expired while it was
   offline keeps writing to a local fork branch (the store's `branches`). When it reconnects, Cloud
   keeps that branch and every client shows "unsynced work from \<machine\>".
6. **The cursor is `(epoch, entry_seq, frame_seq)`.**
   - Within one epoch a client resumes from the node's frame ring, as today.
   - When the epoch changes (a handoff, or a node that restarted or was replaced), the client drops
     its partial frames and replays from `entry_seq` out of Cloud.
   - A turn still streaming when its node dies loses its unfinished deltas. That is said, not hidden.
7. **Any screen reads from Cloud.** A session is addressed by id, and Cloud resolves it to
   `(machine, epoch)`. A session whose machine is offline is still listed and readable. The web view
   merges Cloud's log with the live stream, deduplicated on `(epoch, entry_seq)`.
8. **Encrypted at rest, server-held.**
   - Each account has a session key. It is wrapped by the master key and is separate from the vault's
     key. This is server-side encryption: Cloud can decrypt, which is what lets web and phone draw a
     session. The privacy page says so.
   - Titles and metadata stay plaintext, so they can be searched. Content is searched per account,
     after decryption.
   - Blobs are never deduplicated across accounts.
9. **Deleting is destroying the key.**
   - Deleting a session or an account deletes its rows and, for an account, its session key.
   - Nodes that cached a copy get a tombstone.
   - The backup retention period is the stated deadline.
   - How long a session is kept is a config key (`[cloud.retention] days`).
10. **The relay is unchanged.** Replication goes node → control plane over the node's authenticated
    HTTPS channel, like configuration (0007 §3). The relay still carries only the live stream.

Invariant 5 now reads: *The wire is AG-UI, and it is all the relay carries. Between node and client,
frames are the harness's own, unchanged. The relay moves a session's live stream and nothing else.
A joined node replicates the stored session to the control plane over its own channel (decision
0013).*

## Consequences

- Cloud gains session, lease, outbox-receipt and blob storage, plus a session key per account. Its
  SQLite store is enough for the first version; moving to Postgres is decision 0015's part.
- The node gains an outbox and a Cloud lease client, behind `cloud`.
- Clients gain the three-part cursor and a read-from-Cloud path (`@orrery/chat`, the ADE, the TUI's
  `attach`).
- Plans 01, 02 and 03 gain the sync steps. Plan 12 (new) builds it.
- Rules out: Cloud holding only summaries; two machines writing one session; silent merges.

## Open questions

- End-to-end encryption with a client-held key: later, if asked for. The relay is still trusted (0008).
- Redacting secrets found in tool results before upload: a first version blocks the known patterns;
  a full scanner is left for later.
