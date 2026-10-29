-- Orrery Cloud: per-session metrics and logs (platform plan 07, "Per-session
-- logs and metrics, visible in the web app").

-- The node's numbers for a session, as its last heartbeat said them (JSON:
-- turns, started_at, last_activity_at, cpu_pct, mem_bytes, mem_limit_bytes,
-- last_error, log_seq). Names and numbers only, never content.
ALTER TABLE machine_sessions ADD COLUMN metrics TEXT;
ALTER TABLE machine_sessions ADD COLUMN logs_requested_at INTEGER;

-- The tail of a session's log, as the node sent it in answer to a `logs`
-- command: node events (started, hibernated, resumed, consent asked and
-- answered, stopped, errors) and the stderr of the `orrery serve` inside a
-- container. Bounded per session (routes::observe::LOG_TAIL); gone with the
-- session's row.
CREATE TABLE session_logs (
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  session_id  TEXT NOT NULL,
  seq         INTEGER NOT NULL,
  at          INTEGER NOT NULL,
  level       TEXT NOT NULL,
  source      TEXT NOT NULL,
  text        TEXT NOT NULL,
  PRIMARY KEY (machine_id, session_id, seq)
);

-- `logs` joins the node commands. SQLite cannot change a CHECK in place.
CREATE TABLE node_commands_new (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id    TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('start_session', 'stop_session', 'restart', 'logs')),
  session_id    TEXT,
  args          TEXT NOT NULL DEFAULT '{}',
  sealed        BLOB,
  nonce         BLOB,
  state         TEXT NOT NULL CHECK (state IN ('pending', 'done', 'failed')),
  failure       TEXT,
  created_at    INTEGER NOT NULL,
  acked_at      INTEGER
);
INSERT INTO node_commands_new SELECT id, account_id, machine_id, kind, session_id, args, sealed, nonce,
  state, failure, created_at, acked_at FROM node_commands;
DROP TABLE node_commands;
ALTER TABLE node_commands_new RENAME TO node_commands;
CREATE INDEX node_commands_machine ON node_commands(machine_id, state);
