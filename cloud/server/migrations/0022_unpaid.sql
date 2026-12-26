-- Unpaid instances (`src/unpaid.rs`): why ('past_due' or 'ended'), when the first mail went (it starts the
-- clock, so an account already past due when this is applied gets its full notice), when we powered it off
-- (only those come back on by themselves), when the mail that announces the deletion went.
ALTER TABLE instances ADD COLUMN unpaid_why TEXT;
ALTER TABLE instances ADD COLUMN unpaid_mail_at INTEGER;
ALTER TABLE instances ADD COLUMN unpaid_off_at INTEGER;
ALTER TABLE instances ADD COLUMN unpaid_destroy_mail_at INTEGER;
-- When Stripe made the event behind `status`: events may arrive late or out of order.
ALTER TABLE billing_customers ADD COLUMN status_at INTEGER NOT NULL DEFAULT 0;
