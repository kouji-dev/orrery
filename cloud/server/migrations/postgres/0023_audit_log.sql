-- The audit log (platform decision 0030 §5): who did what, where. Names and ids, never a value or content.
-- Append-only: a row is never changed; it goes with its account or by age (`CLOUD_AUDIT_DAYS`).
CREATE TABLE audit_log (
  id          TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  at          BIGINT NOT NULL,
  action      TEXT NOT NULL,
  by_token    TEXT,
  machine_id  TEXT,
  session_id  TEXT,
  detail      TEXT NOT NULL
);
CREATE INDEX audit_log_account ON audit_log(account_id, id);
CREATE INDEX audit_log_session ON audit_log(session_id, id);
CREATE INDEX audit_log_at ON audit_log(at);
CREATE FUNCTION audit_log_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'audit_log is append-only';
END;
$$;
CREATE TRIGGER audit_log_append_only BEFORE UPDATE ON audit_log
  FOR EACH ROW EXECUTE FUNCTION audit_log_append_only();
-- A run's audit row names the secrets its machine was last given.
CREATE INDEX config_deliveries_machine ON config_deliveries(machine_id, delivered_at);
