-- A session a node holds with nothing running (a container gone idle, a host
-- session brought back after a node restart) is reported `hibernated`: the
-- cloud shows it held, not lost, and the next message resumes it. SQLite
-- cannot widen a CHECK in place, so the table is rebuilt with every column
-- 0001-0003 gave it.
CREATE TABLE machine_sessions_new (
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  session_id  TEXT NOT NULL,
  title       TEXT,
  repo        TEXT,
  agent       TEXT,
  state       TEXT NOT NULL CHECK (state IN ('running', 'waiting', 'done', 'failed', 'idle', 'hibernated')),
  needs_you   INTEGER NOT NULL DEFAULT 0,
  updated_at  INTEGER NOT NULL,
  branch      TEXT,
  model       TEXT,
  tokens_in   INTEGER,
  tokens_out  INTEGER,
  cost_usd    REAL,
  open_in     TEXT NOT NULL DEFAULT '[]',
  metrics     TEXT,
  logs_requested_at INTEGER,
  PRIMARY KEY (machine_id, session_id)
);
INSERT INTO machine_sessions_new
  (machine_id, session_id, title, repo, agent, state, needs_you, updated_at,
   branch, model, tokens_in, tokens_out, cost_usd, open_in, metrics, logs_requested_at)
SELECT machine_id, session_id, title, repo, agent, state, needs_you, updated_at,
   branch, model, tokens_in, tokens_out, cost_usd, open_in, metrics, logs_requested_at
FROM machine_sessions;
DROP TABLE machine_sessions;
ALTER TABLE machine_sessions_new RENAME TO machine_sessions;
