-- Platform decision 0014, plan 12 step 3: a session moves between machines.
-- One row per move, a durable job: `held(src, e)` -> `handing_off(src->tgt,
-- bundle)` -> `held(tgt, e+1)`, as states `asked` (the source is to agree
-- and build the bundle), `ready` (the bundle is stored and opens), `claimed`
-- (Cloud moved the lease to the target), then `done` or `failed`. A Cloud
-- restart finds every open job here and its deadline; a passed deadline rolls
-- the lease back to the source.
CREATE TABLE handoffs (
  id             TEXT PRIMARY KEY,
  account_id     TEXT NOT NULL,
  session_id     TEXT NOT NULL,
  source_machine TEXT NOT NULL,
  target_machine TEXT NOT NULL,
  -- The source's epoch when the move was asked; the target holds `from_epoch + 1`.
  from_epoch     INTEGER NOT NULL,
  state          TEXT NOT NULL CHECK (state IN ('asked', 'ready', 'claimed', 'done', 'failed')),
  -- The last progress line, as the source or the target said it.
  step           TEXT,
  -- Who asked: the client's name (`orrery`, `ade`, `web`, ...).
  requested_by   TEXT NOT NULL,
  -- `[handoff] untracked` as the asker answered it: `include` or `skip`.
  untracked      TEXT,
  -- `bundle` (stored here), `ref` (pushed to the repository's remote) or
  -- `none` (an offline source: the log moves, the workspace does not).
  via            TEXT,
  -- What the source said about the workspace: repo, agent, base, snapshot,
  -- files, bytes (JSON).
  meta           TEXT,
  code           TEXT,
  error          TEXT,
  -- JSON: the files a refusal names.
  detail         TEXT,
  created_at     INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL,
  deadline_at    INTEGER NOT NULL,
  FOREIGN KEY (account_id, session_id) REFERENCES synced_sessions(account_id, id) ON DELETE CASCADE
);
CREATE INDEX handoffs_session ON handoffs(account_id, session_id, created_at);
-- One move at a time per session.
CREATE UNIQUE INDEX handoffs_open ON handoffs(account_id, session_id)
  WHERE state IN ('asked', 'ready', 'claimed');

-- The workspace bundle, sealed with the account's session key (0013 §8).
CREATE TABLE handoff_bundles (
  handoff_id TEXT PRIMARY KEY REFERENCES handoffs(id) ON DELETE CASCADE,
  account_id TEXT NOT NULL,
  hash       TEXT NOT NULL,
  size       INTEGER NOT NULL,
  ciphertext BLOB NOT NULL,
  nonce      BLOB NOT NULL
);
