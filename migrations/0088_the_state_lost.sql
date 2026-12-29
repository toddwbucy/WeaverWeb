-- **A run whose agent lost its state** (Spec 7.11): the number of the first
-- line that says so, a `fault` of the case `state_lost` (weaver-types-Spec
-- section 4). The agent serves on and remembers nothing new until its next
-- load, which begins another run and so another row. Talk reads it from the
-- agent's newest run, where the live window may have let the line go.
--
-- Rows saved before this migration hold none: no agent wrote the fault
-- before it.
ALTER TABLE trace_run
  ADD COLUMN state_lost BIGINT
    CHECK (state_lost IS NULL OR state_lost > run_n);
