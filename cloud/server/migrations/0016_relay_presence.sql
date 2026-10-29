-- Which relay replica holds a machine's node socket (plan 13, decision 0015
-- §6): the relay's id, the address its peers and the control plane reach it
-- at, and the relay's own clock (unix ms) when it said so. A report older
-- than the one stored, from the same relay, is ignored; an offline report
-- from a relay that no longer holds the machine is ignored.
ALTER TABLE machines ADD COLUMN relay_id TEXT;
ALTER TABLE machines ADD COLUMN relay_url TEXT;
ALTER TABLE machines ADD COLUMN relay_seq INTEGER;
