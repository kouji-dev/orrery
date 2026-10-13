-- Account closure is marked before it starts (security review M5): while
-- `closing_at` is set, `POST /instances` answers 409 `account_closing` and the
-- provisioner aborts (deleting any server it made), so no server is created
-- for an account that is being deleted.
ALTER TABLE accounts ADD COLUMN closing_at INTEGER;
