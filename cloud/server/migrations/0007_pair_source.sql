-- Where a pairing request came from (security review I1): the address that
-- called `POST /pair/start` (the last `X-Forwarded-For` hop behind a trusted
-- proxy), shown on the approval page next to when it started, so a request
-- from an unexpected place stands out. NULL when the server could not tell.
ALTER TABLE pairings ADD COLUMN source_ip TEXT;
