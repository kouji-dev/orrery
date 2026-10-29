-- "Install from a source" (platform plan 03): the web app queues an
-- `install_extension {source}` for one machine; the node runs `orrery install
-- <source>` and reports its output as it goes. A command the node has started
-- is `running` (so a second fetch does not run it twice) and keeps its output
-- in `progress` (a JSON array of lines). SQLite cannot widen a CHECK in place,
-- so the table is rebuilt with every column 0003 gave it.
CREATE TABLE node_commands_new (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id    TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('start_session', 'stop_session', 'restart', 'logs', 'install_extension')),
  session_id    TEXT,
  args          TEXT NOT NULL DEFAULT '{}',
  sealed        BLOB,
  nonce         BLOB,
  state         TEXT NOT NULL CHECK (state IN ('pending', 'running', 'done', 'failed')),
  failure       TEXT,
  created_at    INTEGER NOT NULL,
  acked_at      INTEGER,
  progress      TEXT NOT NULL DEFAULT '[]',
  started_at    INTEGER
);
INSERT INTO node_commands_new (id, account_id, machine_id, kind, session_id, args, sealed, nonce,
  state, failure, created_at, acked_at)
SELECT id, account_id, machine_id, kind, session_id, args, sealed, nonce,
  state, failure, created_at, acked_at FROM node_commands;
DROP TABLE node_commands;
ALTER TABLE node_commands_new RENAME TO node_commands;
CREATE INDEX node_commands_machine ON node_commands(machine_id, state);
