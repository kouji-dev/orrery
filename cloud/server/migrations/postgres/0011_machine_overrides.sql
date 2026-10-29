-- The delivered config keys a machine's own layer keeps over Orrery Cloud's
-- (platform decision 0007 section 4), as its node's heartbeat names them:
-- a JSON array of dotted key names, never a value. `[]`: none.
ALTER TABLE machines ADD COLUMN overrides TEXT NOT NULL DEFAULT '[]';
