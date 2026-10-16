-- Platform decision 0012, plan 11: a joined machine's local changes to its
-- user layer (keys added, changed or removed there, not what Cloud
-- delivered), as its heartbeat's `local_changes` reports them, and the
-- person's answer to each. `shown` is the value for a plain key and
-- `••••` + last 4 for a secret: never a secret in clear.
-- `answer`: NULL (waiting), 'upload' (Sync to Cloud) or 'use_cloud'.
-- `scope`: where an upload lands, 'account' (user layer) or 'machine'.
CREATE TABLE machine_local_changes (
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  key         TEXT NOT NULL,
  kind        TEXT NOT NULL,
  shown       TEXT,
  secret      INTEGER NOT NULL DEFAULT 0,
  origin      TEXT NOT NULL,
  reported_at INTEGER NOT NULL,
  answer      TEXT,
  scope       TEXT,
  answered_at INTEGER,
  PRIMARY KEY (machine_id, key)
);

-- Audit log: one row per upload of a machine's values to Cloud. Key names only.
CREATE TABLE config_uploads (
  id           TEXT PRIMARY KEY,
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id   TEXT NOT NULL,
  uploaded_at  INTEGER NOT NULL,
  key_count    INTEGER NOT NULL,
  secret_keys  TEXT NOT NULL,
  layers       TEXT NOT NULL
);

-- Whether the machine's node has sent `local_changes` yet: the changes in its
-- first report are the join's (`origin: "join"`), later ones a hand edit's.
ALTER TABLE machines ADD COLUMN local_changes_seen INTEGER NOT NULL DEFAULT 0;
