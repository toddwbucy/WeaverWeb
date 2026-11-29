-- **The pulls' queue** (Spec 2.15; the operator's words of 2026-11-29: a
-- pick made while work runs is "an acknowledgement and that task is put in
-- a queue for the background process to take care of while the operator
-- continues"). A pull is asked `queued`, and the puller takes the oldest
-- queued pull to `running` where none runs, so one pull still runs at a
-- time (`model_pull_one_runs` stands) and a pick never waits for another.
-- A queued pull has not finished, and an admin's cancel ends it as it ends a
-- running one.
ALTER TABLE model_pull DROP CONSTRAINT model_pull_state_check;
ALTER TABLE model_pull ADD CONSTRAINT model_pull_state_check CHECK (
  state IS NOT NULL AND state IN ('queued', 'running', 'verified', 'failed', 'cancelled')
);
ALTER TABLE model_pull DROP CONSTRAINT model_pull_ends_once;
ALTER TABLE model_pull ADD CONSTRAINT model_pull_ends_once CHECK (
  state IS NOT NULL AND ((state IN ('queued', 'running')) = (finished_at IS NULL))
);
-- The puller reads the oldest queued pull.
CREATE INDEX model_pull_queue ON model_pull (asked_at, pull_id) WHERE state = 'queued';
