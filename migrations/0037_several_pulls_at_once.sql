-- **Several pulls run at once** (Spec 2.15; the operator's words of
-- 2026-11-29: "So why can't we download more than one thing at once? That
-- should be possible. This is Weaver Web, not an agent we're talking about
-- here."). The one-running index goes: the puller bounds the running pulls
-- at `model_pulls_at_once` itself, counting them under an advisory lock as
-- it takes a queued pull, since a unique index cannot count to three.
--
-- A pull's found parts are checked before it takes a download slot, so a
-- long check never holds back another's download: `checked` says its check
-- stage has ended, and `waiting_for` says why a checked pull still waits
-- (the free space less what the running pulls still owe does not cover
-- it). A part whose check failed, or whose blob is missing, is `fetching`:
-- the page then draws its download, never the found mark.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.
DROP INDEX model_pull_one_runs;
ALTER TABLE model_pull ADD COLUMN checked BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE model_pull ADD COLUMN waiting_for TEXT;
ALTER TABLE model_pull ADD CONSTRAINT model_pull_waits_queued CHECK (
  waiting_for IS NULL
  OR (state IS NOT NULL AND state = 'queued' AND octet_length(waiting_for) BETWEEN 1 AND 1024)
);
ALTER TABLE model_pull_file ADD COLUMN fetching BOOLEAN NOT NULL DEFAULT false;
