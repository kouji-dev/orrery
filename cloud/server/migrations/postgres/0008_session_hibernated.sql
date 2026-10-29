-- A session a node holds with nothing running (a container gone idle, a host
-- session brought back after a node restart) is reported `hibernated`: the
-- cloud shows it held, not lost, and the next message resumes it. Postgres
-- widens the CHECK in place (SQLite rebuilds the table).
ALTER TABLE machine_sessions DROP CONSTRAINT machine_sessions_state_check;
ALTER TABLE machine_sessions ADD CONSTRAINT machine_sessions_state_check
  CHECK (state IN ('running', 'waiting', 'done', 'failed', 'idle', 'hibernated'));
