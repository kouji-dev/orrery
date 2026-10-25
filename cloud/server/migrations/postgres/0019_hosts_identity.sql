-- Platform decisions 0024, 0025 and 0026, plan 14: a machine has one identity
-- (its Cloud id, proven by its node key, checked by its host's fingerprint),
-- hosts group machines, and Cloud pushes changes as events.
--
-- Fingerprints are stored salted per account (`sha256(account ‖ value)`):
-- the node's hashes of its OS machine id and its home path never land here
-- as sent.

-- A host: the computer or the VPS one or more machines (node homes) run on.
-- `host_fp` is NULL until a node that sends a fingerprint reports it.
CREATE TABLE hosts (
  id           TEXT PRIMARY KEY,
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  kind         TEXT NOT NULL CHECK (kind IN ('computer', 'instance')),
  host_fp      TEXT,
  name         TEXT NOT NULL,
  instance_id  TEXT,
  created_at   BIGINT NOT NULL
);
CREATE INDEX hosts_account ON hosts(account_id);
CREATE UNIQUE INDEX hosts_fp ON hosts(account_id, host_fp) WHERE host_fp IS NOT NULL;

ALTER TABLE machines ADD COLUMN host_id TEXT;
ALTER TABLE machines ADD COLUMN home_fp TEXT;
-- Set on an older row that shared its key with a newer one (a rejoin before
-- plan 14 made a duplicate): the newer row keeps the key; this one is left
-- for the person to remove.
ALTER TABLE machines ADD COLUMN revoked_at BIGINT;
-- An instance machine's home under /var/lib/orrery/homes (`default`, or the
-- name given to Add a machine); NULL on a computer.
ALTER TABLE machines ADD COLUMN home TEXT;
-- An optional cap within its host's shared limits (decision 0026 §5).
ALTER TABLE machines ADD COLUMN cap_cpu DOUBLE PRECISION;
ALTER TABLE machines ADD COLUMN cap_memory_mb BIGINT;

-- One host per existing machine (its id is the machine's).
INSERT INTO hosts (id, account_id, kind, host_fp, name, instance_id, created_at)
SELECT m.id, m.account_id, m.kind, NULL, m.name,
  (SELECT i.id FROM instances i WHERE i.machine_id = m.id AND i.state != 'destroyed'), m.created_at
FROM machines m;
UPDATE machines SET host_id = id;
UPDATE machines SET home = 'default' WHERE kind = 'instance';
UPDATE machines AS m SET revoked_at = CAST(EXTRACT(EPOCH FROM now()) AS BIGINT)
WHERE m.public_key IS NOT NULL AND EXISTS (
  SELECT 1 FROM machines n WHERE n.account_id = m.account_id AND n.public_key = m.public_key
    AND (n.created_at > m.created_at OR (n.created_at = m.created_at AND n.id > m.id)));
CREATE UNIQUE INDEX machines_key ON machines(account_id, public_key)
  WHERE public_key IS NOT NULL AND revoked_at IS NULL;

-- A pairing's fingerprint (as the node sent it; salted at approval, when the
-- account is known) and the person's take-over tick.
ALTER TABLE pairings ADD COLUMN host_fp TEXT;
ALTER TABLE pairings ADD COLUMN home_fp TEXT;
ALTER TABLE pairings ADD COLUMN take_over BIGINT NOT NULL DEFAULT 0;

-- One-time join tokens (decision 0023 §1): the ADE's "Use this computer", and
-- Add a machine on an instance (`instance_id`, `home`). Stored hashed.
CREATE TABLE machine_join_tokens (
  hash         TEXT PRIMARY KEY,
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  name         TEXT,
  take_over    BIGINT NOT NULL DEFAULT 0,
  instance_id  TEXT,
  home         TEXT,
  created_by   TEXT,
  created_at   BIGINT NOT NULL,
  expires_at   BIGINT NOT NULL,
  used_at      BIGINT,
  machine_id   TEXT
);

-- Decision 0024: the account's event stream. `event_seq` is the last id
-- given; the newest events are kept for `Last-Event-ID` (ids and a version,
-- never content).
ALTER TABLE accounts ADD COLUMN event_seq BIGINT NOT NULL DEFAULT 0;
CREATE TABLE account_events (
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  seq         BIGINT NOT NULL,
  kind        TEXT NOT NULL,
  data        TEXT NOT NULL,
  at          BIGINT NOT NULL,
  PRIMARY KEY (account_id, seq)
);

-- `add_home` / `remove_home` join the node commands (Postgres widens the
-- CHECK in place).
ALTER TABLE node_commands DROP CONSTRAINT node_commands_kind_check;
ALTER TABLE node_commands ADD CONSTRAINT node_commands_kind_check
  CHECK (kind IN ('start_session', 'stop_session', 'restart', 'logs', 'install_extension', 'add_home', 'remove_home'));
