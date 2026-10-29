-- How full a session's context window is, 0–100, as its node's heartbeat
-- says (harness decision 0046 §8: the heartbeat's `sessions[]` carries
-- `ctx_pct` beside `cost_usd`). NULL while the node's host knows no limit.
ALTER TABLE machine_sessions ADD COLUMN ctx_pct INTEGER;
