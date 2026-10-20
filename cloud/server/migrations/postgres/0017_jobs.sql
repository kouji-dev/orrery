-- Plan 13, decision 0015 §6: background work as labelled, leased jobs, so
-- any replica (or the same one after a restart) picks up what another left
-- half done. `kind` + `label` name the work: (`provision`, <instance id>),
-- (`sweep.handoffs`, ''), (`sweep.retention`, ''), (`reconcile`, '').
-- A runner claims a due job by setting `owner` and `lease_until` (Cloud's
-- clock) and renews the lease while it runs; a lease that ran out belongs to
-- a replica that died, and the job is claimed again. Periodic jobs go back to
-- `pending` with the next `run_at`; one-shot jobs end `done` or `failed`.
CREATE TABLE jobs (
  kind         TEXT NOT NULL,
  label        TEXT NOT NULL,
  state        TEXT NOT NULL CHECK (state IN ('pending', 'done', 'failed')),
  run_at       BIGINT NOT NULL,
  owner        TEXT,
  lease_until  BIGINT,
  attempts     BIGINT NOT NULL DEFAULT 0,
  error        TEXT,
  created_at   BIGINT NOT NULL,
  updated_at   BIGINT NOT NULL,
  PRIMARY KEY (kind, label)
);
CREATE INDEX jobs_due ON jobs(state, run_at);
