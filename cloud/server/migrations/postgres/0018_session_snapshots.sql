-- Plan 13, decision 0015 §4: a hibernated session past `hibernate_hours`
-- leaves its volume as a handoff bundle (`base..snapshot`, decision 0014 §3),
-- kept here so any machine of the account resumes it. The latest only: one
-- row per session, replaced by the next snapshot. Sealed with the account's
-- session key (0013 §8); deleted with the session (and so its account, and
-- the retention sweep).
CREATE TABLE session_snapshots (
  account_id  TEXT NOT NULL,
  session_id  TEXT NOT NULL,
  -- The machine that took it.
  machine_id  TEXT NOT NULL,
  hash        TEXT NOT NULL,
  size        BIGINT NOT NULL,
  ciphertext  BYTEA NOT NULL,
  nonce       BYTEA NOT NULL,
  -- What a target needs to check it out: snapshot, parent, base, repo, remote, agent, model (JSON).
  meta        TEXT NOT NULL,
  created_at  BIGINT NOT NULL,
  PRIMARY KEY (account_id, session_id),
  FOREIGN KEY (account_id, session_id) REFERENCES synced_sessions(account_id, id) ON DELETE CASCADE
);
