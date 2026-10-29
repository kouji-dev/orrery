-- What a node's outbox has not pushed yet (platform decision 0013, plan 12):
-- the heartbeat's `sessions[].unsynced`. Kept after the machine goes offline,
-- so a screen says "n not synced" for the work still on it.
ALTER TABLE machine_sessions ADD COLUMN unsynced INTEGER;
