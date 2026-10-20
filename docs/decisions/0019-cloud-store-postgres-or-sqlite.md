# 0019 · Cloud's store: SQLite for one replica, Postgres for many; serializable calls; per-replica rate limits

**Status.** accepted, 2026-10-18 (found building plan 13)
**Date.** 2026-10-18
**Amends.** [0015](0015-a-pooled-cluster-later.md) §6 ("Postgres replaces SQLite, through a one-time
export"): Postgres is added beside SQLite, not instead of it.

## Context

Cloud keeps its data in SQLite behind one mutex (`cloud/server/src/db.rs`). That is enough for one
replica, for self-hosting and for tests. The pooled tier runs several replicas, and they need a shared
store. Rewriting about 350 queries for a new driver would cost more than translating them, and
sqlx can't join the workspace (its `libsqlite3-sys` range conflicts with rusqlite).

## Decision

1. **`DATABASE_URL` picks the store.** `sqlite://` (the default) or `postgres://`. Routes keep
   rusqlite's API. `cloud/server/src/sql.rs` translates each statement for Postgres: placeholders,
   `json_each`, `json_extract`.
2. **Every `Db::call` on Postgres is one SERIALIZABLE transaction, retried on a serialization
   conflict.** Calls behave as if run one at a time across replicas, as under SQLite's mutex. The
   lease CAS (0013), the handoff state machine (0014), outbox upserts and relay presence keep their
   guarantees without per-route locking.
3. **Jobs are leased rows** (`jobs`, migration 0017): `SKIP LOCKED` on Postgres, one runner on SQLite.
   Provisioning, the handoff and retention sweeps, and reconcile are all jobs, and they are
   idempotent.
   - Every Hetzner resource carries `orrery-instance` and `orrery-cloud=<host>` labels.
   - Reconcile touches only this Cloud's resources.
4. **Rate limits and `/metrics` stay per replica.** A client spread over N replicas gets up to N times
   the limit. This is accepted until abuse shows otherwise.
5. **`orrery-cloud migrate-to-postgres --from <sqlite> --to <url>`** copies every table, checks row
   counts on both sides, and refuses a target that is not empty.
6. **The Postgres link is in-cluster or on a private network only.** It has no TLS yet.

## Consequences

- Postgres versions of the migrations live in `cloud/server/migrations/postgres/`, and every new
  migration is written for both stores.
- Helm allows more than one Cloud replica only with Postgres configured.

## Open questions

- TLS to Postgres.
- A shared rate-limit store, if per-replica limits prove too loose.
