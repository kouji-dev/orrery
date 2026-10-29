-- "Install from a source" (platform plan 03): the web app queues an
-- `install_extension {source}` for one machine; the node runs `orrery install
-- <source>` and reports its output as it goes. A command the node has started
-- is `running` (so a second fetch does not run it twice) and keeps its output
-- in `progress` (a JSON array of lines). Postgres widens the CHECKs in place
-- (SQLite rebuilds the table).
ALTER TABLE node_commands DROP CONSTRAINT node_commands_kind_check;
ALTER TABLE node_commands ADD CONSTRAINT node_commands_kind_check
  CHECK (kind IN ('start_session', 'stop_session', 'restart', 'logs', 'install_extension'));
ALTER TABLE node_commands DROP CONSTRAINT node_commands_state_check;
ALTER TABLE node_commands ADD CONSTRAINT node_commands_state_check
  CHECK (state IN ('pending', 'running', 'done', 'failed'));
ALTER TABLE node_commands ADD COLUMN progress TEXT NOT NULL DEFAULT '[]';
ALTER TABLE node_commands ADD COLUMN started_at BIGINT;
