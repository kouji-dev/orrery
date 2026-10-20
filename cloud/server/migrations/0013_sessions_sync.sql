-- Platform decision 0013, plan 12 step 2: a joined machine's sessions kept in
-- Cloud in full. Content (entries, forks, blobs) is AES-256-GCM ciphertext
-- under the account's session key; titles and lease metadata stay plaintext.
-- Rows are keyed by account first: one account never reaches another's.

-- One data key per account for session content, separate from the vault's
-- (`vault_keys`), wrapped under CLOUD_MASTER_KEY. Closing the account deletes
-- it (cascade), which is what makes every backup copy unreadable.
CREATE TABLE session_keys (
  account_id   TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  wrapped_key  BLOB NOT NULL,
  nonce        BLOB NOT NULL,
  created_at   INTEGER NOT NULL
);

-- A kept session and its one writer: the lease. `machine_id` holds it until
-- `expires_at` (Cloud's clock); `epoch` grows on every transfer and is the
-- fencing token every push carries. No FK on machines: a session stays
-- readable after its machine went offline or was removed.
CREATE TABLE synced_sessions (
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  id          TEXT NOT NULL,
  machine_id  TEXT NOT NULL,
  epoch       INTEGER NOT NULL,
  expires_at  INTEGER NOT NULL,
  title       TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, id)
);

-- The received log. `seq` is session-wide and contiguous across epochs;
-- `hash` is the SHA-256 of the plaintext body, so a replay is checked.
CREATE TABLE session_entries (
  account_id  TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  epoch       INTEGER NOT NULL,
  seq         INTEGER NOT NULL,
  kind        TEXT NOT NULL,
  key         TEXT NOT NULL,
  hash        TEXT NOT NULL,
  ciphertext  BLOB NOT NULL,
  nonce       BLOB NOT NULL,
  at          INTEGER NOT NULL,
  PRIMARY KEY (account_id, session_id, epoch, seq),
  UNIQUE (account_id, session_id, seq),
  FOREIGN KEY (account_id, session_id) REFERENCES synced_sessions(account_id, id) ON DELETE CASCADE
);

-- Entries a machine pushed after it lost the lease (a stale epoch): kept,
-- never merged, shown as "unsynced work from <machine>".
CREATE TABLE session_forks (
  account_id  TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  machine_id  TEXT NOT NULL,
  epoch       INTEGER NOT NULL,
  seq         INTEGER NOT NULL,
  kind        TEXT NOT NULL,
  key         TEXT NOT NULL,
  hash        TEXT NOT NULL,
  ciphertext  BLOB NOT NULL,
  nonce       BLOB NOT NULL,
  at          INTEGER NOT NULL,
  PRIMARY KEY (account_id, session_id, machine_id, epoch, seq),
  FOREIGN KEY (account_id, session_id) REFERENCES synced_sessions(account_id, id) ON DELETE CASCADE
);

-- Large payloads an entry references by hash, uploaded before the entry.
-- Per session: never deduplicated across accounts (or sessions).
CREATE TABLE session_blobs (
  account_id  TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  hash        TEXT NOT NULL,
  size        INTEGER NOT NULL,
  ciphertext  BLOB NOT NULL,
  nonce       BLOB NOT NULL,
  created_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, session_id, hash),
  FOREIGN KEY (account_id, session_id) REFERENCES synced_sessions(account_id, id) ON DELETE CASCADE
);

-- A deleted session: a node that still holds a copy is answered 410
-- `session_deleted` and stops replicating it.
CREATE TABLE session_tombstones (
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  session_id  TEXT NOT NULL,
  deleted_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, session_id)
);
