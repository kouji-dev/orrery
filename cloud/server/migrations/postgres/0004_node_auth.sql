-- Node sign-in (`/node/auth`): single-use challenges and one live node token
-- per machine (docs/security.md §2.1).

-- A challenge the cloud issued (`GET /node/auth/challenge`): single use, 60 s.
CREATE TABLE node_auth_nonces (
  nonce       TEXT PRIMARY KEY,
  expires_at  BIGINT NOT NULL
);

-- Signatures already accepted from nodes that sign without a challenge (the
-- pre-nonce wire, accepted for one release): a replay inside the clock window
-- is refused.
CREATE TABLE node_auth_seen (
  signature_hash  TEXT PRIMARY KEY,
  expires_at      BIGINT NOT NULL
);

-- Every sign-in used to mint another untimed node token. Keep the one each
-- machine used last; revoke the rest.
UPDATE tokens SET revoked_at = CAST(EXTRACT(EPOCH FROM now()) AS BIGINT)
WHERE scope = 'node' AND revoked_at IS NULL AND machine_id IS NOT NULL
  AND id <> (
    SELECT t.id FROM tokens t
    WHERE t.scope = 'node' AND t.revoked_at IS NULL AND t.machine_id = tokens.machine_id
    ORDER BY COALESCE(t.last_used_at, t.created_at) DESC, t.created_at DESC, t.id DESC
    LIMIT 1
  );
