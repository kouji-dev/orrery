-- Platform decision 0022, plan 14: config syncs on its own, last write wins in
-- the order Cloud receives the writes (`accounts.config_version`, one more per
-- write), and every write is kept with who made it, from where, and the
-- previous value so it can be restored. `*_shown` is the value for a plain
-- key and the mask for a secret: never a secret in clear. The previous value
-- itself (`prev_*`) is kept as `config_keys` keeps it (a secret sealed), for
-- Restore. `layer`: 'account' or 'machine' (then `machine_id`).
ALTER TABLE accounts ADD COLUMN config_version INTEGER NOT NULL DEFAULT 0;
CREATE TABLE config_history (
  id               TEXT PRIMARY KEY,
  account_id       TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  version          INTEGER NOT NULL,
  layer            TEXT NOT NULL,
  machine_id       TEXT,
  key              TEXT NOT NULL,
  prev_shown       TEXT,
  new_shown        TEXT,
  secret           INTEGER NOT NULL DEFAULT 0,
  origin           TEXT NOT NULL,
  by_machine_id    TEXT,
  by_client        TEXT,
  at               INTEGER NOT NULL,
  prev_value       TEXT,
  prev_secret      INTEGER NOT NULL DEFAULT 0,
  prev_ciphertext  BLOB,
  prev_nonce       BLOB,
  prev_hint        TEXT
);
CREATE INDEX config_history_key ON config_history(account_id, key, version);
