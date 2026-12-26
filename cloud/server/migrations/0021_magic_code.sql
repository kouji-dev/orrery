-- The one-time code in the sign-in mail, for an app that does not share cookies with the browser a mail
-- link opens (a Home Screen app on iPhone). The hash covers the browser's `orrery_signin` nonce, which is
-- never stored, so this table alone cannot be searched for the code. A code dies after a few wrong tries;
-- a link sent before this migration has none, and still works.
ALTER TABLE magic_links ADD COLUMN code_hash TEXT;
ALTER TABLE magic_links ADD COLUMN code_tries INTEGER NOT NULL DEFAULT 0;
