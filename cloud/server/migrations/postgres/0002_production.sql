-- Orrery Cloud: what the web app needs and the production integrations
-- (sessions started from the web, node commands, machine metadata, session
-- summary fields, SSH keys, Stripe, display currency).

-- The person's display currency. Prices are stored and billed in EUR.
ALTER TABLE accounts ADD COLUMN display_currency TEXT NOT NULL DEFAULT 'EUR';

-- Machine metadata reported by the node.
ALTER TABLE machines ADD COLUMN extensions TEXT NOT NULL DEFAULT '[]';
ALTER TABLE machines ADD COLUMN uptime_s BIGINT;
ALTER TABLE machines ADD COLUMN latency_ms BIGINT;
ALTER TABLE machines ADD COLUMN location TEXT;
ALTER TABLE machines ADD COLUMN restart_requested_at BIGINT;

-- Session summary fields. Still no content: names, numbers and where it is open.
ALTER TABLE machine_sessions ADD COLUMN branch TEXT;
ALTER TABLE machine_sessions ADD COLUMN model TEXT;
ALTER TABLE machine_sessions ADD COLUMN tokens_in BIGINT;
ALTER TABLE machine_sessions ADD COLUMN tokens_out BIGINT;
ALTER TABLE machine_sessions ADD COLUMN cost_usd DOUBLE PRECISION;
ALTER TABLE machine_sessions ADD COLUMN open_in TEXT NOT NULL DEFAULT '[]';

-- Work the control plane asks a node to do (start a session, restart). The
-- node fetches them with its node token; the relay's `/hint` only wakes it.
-- A start's first message is sealed by the vault and erased once acknowledged.
CREATE TABLE node_commands (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  machine_id    TEXT NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('start_session', 'stop_session', 'restart')),
  session_id    TEXT,
  args          TEXT NOT NULL DEFAULT '{}',
  sealed        BYTEA,
  nonce         BYTEA,
  state         TEXT NOT NULL CHECK (state IN ('pending', 'done', 'failed')),
  failure       TEXT,
  created_at    BIGINT NOT NULL,
  acked_at      BIGINT
);
CREATE INDEX node_commands_machine ON node_commands(machine_id, state);

-- Owner SSH keys (decision 0008: optional), chosen per instance.
CREATE TABLE ssh_keys (
  id           TEXT PRIMARY KEY,
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  name         TEXT NOT NULL,
  public_key   TEXT NOT NULL,
  fingerprint  TEXT NOT NULL,
  created_at   BIGINT NOT NULL,
  UNIQUE (account_id, fingerprint)
);

CREATE TABLE instance_ssh_keys (
  instance_id  TEXT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
  key_id       TEXT NOT NULL REFERENCES ssh_keys(id) ON DELETE CASCADE,
  PRIMARY KEY (instance_id, key_id)
);

ALTER TABLE instances ADD COLUMN provider_firewall_id TEXT;

-- The card on file (Stripe sends it by webhook; never the number).
CREATE TABLE billing_cards (
  account_id   TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  brand        TEXT NOT NULL,
  last4        TEXT NOT NULL,
  exp_month    BIGINT NOT NULL,
  exp_year     BIGINT NOT NULL,
  external_id  TEXT NOT NULL,
  updated_at   BIGINT NOT NULL
);

ALTER TABLE billing_customers ADD COLUMN status TEXT NOT NULL DEFAULT 'ok';

-- Webhook events already handled, so a retry is a no-op.
CREATE TABLE billing_events (
  id           TEXT PRIMARY KEY,
  kind         TEXT NOT NULL,
  received_at  BIGINT NOT NULL
);
