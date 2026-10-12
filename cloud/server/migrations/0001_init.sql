-- Orrery Cloud control plane: initial schema (platform plan 03, plan 07).
-- Times are unix seconds (UTC). Ids are UUIDv7 text. Token secrets are stored
-- only as SHA-256 hashes; config secrets only as AES-256-GCM ciphertext.

CREATE TABLE accounts (
  id            TEXT PRIMARY KEY,
  email         TEXT UNIQUE,
  github_id     INTEGER UNIQUE,
  github_login  TEXT,
  name          TEXT,
  created_at    INTEGER NOT NULL
);

-- Every credential: web session cookies, client bearer tokens, node tokens.
CREATE TABLE tokens (
  id            TEXT PRIMARY KEY,
  hash          TEXT NOT NULL UNIQUE,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  scope         TEXT NOT NULL CHECK (scope IN ('web', 'client', 'node')),
  machine_id    TEXT,
  label         TEXT,
  created_at    INTEGER NOT NULL,
  expires_at    INTEGER,
  last_used_at  INTEGER,
  revoked_at    INTEGER
);
CREATE INDEX tokens_account ON tokens(account_id);
CREATE INDEX tokens_machine ON tokens(machine_id);

CREATE TABLE magic_links (
  hash        TEXT PRIMARY KEY,
  email       TEXT NOT NULL,
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  used_at     INTEGER
);

CREATE TABLE oauth_states (
  state       TEXT PRIMARY KEY,
  created_at  INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL
);

-- Device-code pairing (RFC 8628 shaped) for nodes and clients.
CREATE TABLE pairings (
  id            TEXT PRIMARY KEY,
  device_hash   TEXT NOT NULL UNIQUE,
  user_code     TEXT NOT NULL UNIQUE,
  kind          TEXT NOT NULL CHECK (kind IN ('node', 'client')),
  name          TEXT NOT NULL,
  os            TEXT,
  public_key    TEXT,
  status        TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'denied', 'consumed')),
  account_id    TEXT REFERENCES accounts(id) ON DELETE CASCADE,
  created_at    INTEGER NOT NULL,
  expires_at    INTEGER NOT NULL,
  last_poll_at  INTEGER
);

CREATE TABLE machines (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  name          TEXT NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('computer', 'instance')),
  os            TEXT,
  size          TEXT,
  node_version  TEXT,
  repos         TEXT NOT NULL DEFAULT '[]',
  public_key    TEXT,
  last_seen_at  INTEGER,
  relay_online  INTEGER,
  relay_at      INTEGER,
  created_at    INTEGER NOT NULL
);
CREATE INDEX machines_account ON machines(account_id);

-- Session summaries reported by the node. Content never lands here.
CREATE TABLE machine_sessions (
  machine_id  TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  session_id  TEXT NOT NULL,
  title       TEXT,
  repo        TEXT,
  agent       TEXT,
  state       TEXT NOT NULL CHECK (state IN ('running', 'waiting', 'done', 'failed', 'idle')),
  needs_you   INTEGER NOT NULL DEFAULT 0,
  updated_at  INTEGER NOT NULL,
  PRIMARY KEY (machine_id, session_id)
);

-- Envelope encryption: one data key per account, wrapped by a key derived
-- from CLOUD_MASTER_KEY.
CREATE TABLE vault_keys (
  account_id   TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  wrapped_key  BLOB NOT NULL,
  nonce        BLOB NOT NULL,
  created_at   INTEGER NOT NULL
);

-- User-layer (layer = 'user') and machine-layer (layer = machine id) config keys.
CREATE TABLE config_keys (
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  layer       TEXT NOT NULL,
  key         TEXT NOT NULL,
  value       TEXT,
  secret      INTEGER NOT NULL DEFAULT 0,
  ciphertext  BLOB,
  nonce       BLOB,
  hint        TEXT,
  updated_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, layer, key)
);

-- Audit log: one row per config delivery to a node. Key names only.
CREATE TABLE config_deliveries (
  id           TEXT PRIMARY KEY,
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id   TEXT NOT NULL,
  delivered_at INTEGER NOT NULL,
  key_count    INTEGER NOT NULL,
  secret_keys  TEXT NOT NULL
);

CREATE TABLE instances (
  id                   TEXT PRIMARY KEY,
  account_id           TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id           TEXT,
  name                 TEXT NOT NULL,
  size                 TEXT NOT NULL,
  region               TEXT NOT NULL,
  provider             TEXT NOT NULL,
  provider_server_id   TEXT,
  ipv4                 TEXT,
  state                TEXT NOT NULL CHECK (state IN ('creating', 'installing', 'joining', 'ready', 'failed', 'off', 'destroyed')),
  failure              TEXT,
  join_token_hash      TEXT UNIQUE,
  provider_cents       INTEGER NOT NULL,
  fee_cents            INTEGER NOT NULL,
  currency             TEXT NOT NULL,
  created_at           INTEGER NOT NULL,
  destroyed_at         INTEGER
);
CREATE INDEX instances_account ON instances(account_id);

CREATE TABLE instance_steps (
  instance_id  TEXT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
  seq          INTEGER NOT NULL,
  state        TEXT NOT NULL,
  detail       TEXT NOT NULL,
  at           INTEGER NOT NULL,
  PRIMARY KEY (instance_id, seq)
);

CREATE TABLE billing_customers (
  account_id   TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  customer_id  TEXT NOT NULL
);

CREATE TABLE billing_items (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  instance_id   TEXT NOT NULL,
  description   TEXT NOT NULL,
  amount_cents  INTEGER NOT NULL,
  currency      TEXT NOT NULL,
  external_id   TEXT,
  started_at    INTEGER NOT NULL,
  ended_at      INTEGER
);

CREATE TABLE push_subscriptions (
  id          TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  endpoint    TEXT NOT NULL UNIQUE,
  p256dh      TEXT NOT NULL,
  auth        TEXT NOT NULL,
  created_at  INTEGER NOT NULL
);
