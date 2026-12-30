-- **No alert before the agent is there** (Spec 2.14, 2026-12-30): an
-- appliance pairs before its agent is made, and until then its service
-- rightly knows no such agent.

-- **When an admin-con first declared a ceiling that is not empty for the
-- agent**: the service then held it. Written once and never cleared, so an
-- agent that was there and is gone is not one that was never made.
ALTER TABLE agent ADD COLUMN first_granted_at TIMESTAMPTZ;

-- A row from before the column was granted where its ceiling is not empty,
-- or where a `show` or a `load` was answered, which no agent without one
-- answers. Its first date is not known, so the latest one held stands.
UPDATE agent SET first_granted_at = coalesce(admin_ceiling_at, load_state_at, tuple_at, now())
  WHERE cardinality(admin_ceiling) > 0 OR load_state_at IS NOT NULL OR tuple_at IS NOT NULL;

-- **Why the door says that an entry raises no alert**, decided once as the
-- entry is taken and written on its line of the operations log.
ALTER TABLE entry_inbox ADD COLUMN quiet TEXT
  CONSTRAINT entry_inbox_quiet_says_why CHECK (quiet IS NULL OR length(quiet) BETWEEN 1 AND 256);
