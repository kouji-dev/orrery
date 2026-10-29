-- Magic links bound to the browser that asked for them (security review M3):
-- the hash of the `orrery_signin` cookie's nonce set at `/auth/magic/start`.
-- Verify requires the same browser; a link without one (issued before this
-- migration) is refused as "opened in another browser" and expires in 15 min.
ALTER TABLE magic_links ADD COLUMN browser_hash TEXT;
