-- Orrery Cloud: per-session metrics and logs (platform plan 07, "Per-session
-- logs and metrics, visible in the web app").

-- The node's numbers for a session, as its last heartbeat said them (JSON:
-- turns, started_at, last_activity_at, cpu_pct, mem_bytes, mem_limit_bytes,
-- last_error, log_seq). Names and numbers only, never content.
ALTER TABLE machine_sessions ADD COLUMN metrics TEXT;
ALTER TABLE machine_sessions ADD COLUMN logs_requested_at BIGINT;

-- The tail of a session's log, as the node sent it in answer to a `logs`
-- command: node events (started, hibernated, resumed, consent asked and
-- answered, stopped, errors) and the stderr of the `orrery serve` inside a
-- container. Bounded per session (routes::observe::LOG_TAIL); gone with the
-- session's row.
CREATE TABLE session_logs (
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  session_id  TEXT NOT NULL,
  seq         BIGINT NOT NULL,
  at          BIGINT NOT NULL,
  level       TEXT NOT NULL,
  source      TEXT NOT NULL,
  text        TEXT NOT NULL,
  PRIMARY KEY (machine_id, session_id, seq)
);

-- `logs` joins the node commands (Postgres widens the CHECK in place).
ALTER TABLE node_commands DROP CONSTRAINT node_commands_kind_check;
ALTER TABLE node_commands ADD CONSTRAINT node_commands_kind_check
  CHECK (kind IN ('start_session', 'stop_session', 'restart', 'logs'));
