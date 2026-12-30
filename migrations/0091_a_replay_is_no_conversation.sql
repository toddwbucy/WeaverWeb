-- **A replay's trace is told from a conversation's** (Spec 7.13): the agent
-- fed a recorded run again (`replay`), or played on from a turn of one
-- (`play_on`). `replayed_run` and `replayed_through` are the run and the turn
-- that its own `replay.identity` or its `load` names, where one did. Each CHECK is
-- false, never unknown, on a missing value, 0014's rule.
ALTER TABLE trace.run
  ADD COLUMN replay TEXT CHECK (replay IS NULL OR replay IN ('replay', 'play_on')),
  ADD COLUMN replayed_run TEXT CHECK (replayed_run IS NULL OR length(replayed_run) BETWEEN 1 AND 128),
  ADD COLUMN replayed_through BIGINT CHECK (replayed_through IS NULL OR replayed_through >= 0),
  ADD CONSTRAINT run_a_replays_source_is_whole CHECK (
    num_nonnulls(replayed_run, replayed_through) IN (0, 2)
    AND (replay IS NOT NULL OR replayed_run IS NULL)
  );

-- A run caught before this migration is told by its name.
UPDATE trace.run SET replay = CASE WHEN run_id LIKE '%-replay' THEN 'replay' ELSE 'play_on' END
  WHERE run_id LIKE '%-replay' OR run_id LIKE '%-play-on';
