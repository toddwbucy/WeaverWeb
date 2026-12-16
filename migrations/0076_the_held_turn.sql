-- **A held turn's answer: release or refuse** (`weaver-admin-operator-contract`
-- section 8.17, version 9, at WeaverAgent main `f459becb`, where pull
-- request 809 merged; the Planner's word of 2026-12-16, s107b).
--
-- Two parts: the two lines in the roles' vocabulary and in an unedited
-- `operator`; and one row per answer a person asked, naming the line and
-- the held turn. This migration follows 0074 and 0075, which the columns
-- act adds.
--
-- The table is new, so no stored row is read under a new rule. It is
-- append-only by trigger, under 0068's function. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule. The vocabulary's
-- constraint is widened, never narrowed, so every stored role still meets
-- it.

-- **`release-turn` and `refuse-turn` join the vocabulary**, and the seeded
-- `operator` takes both where it still holds exactly 0073's lines. An
-- `operator` an admin has edited is left as it stands, and `observer` never
-- takes either: an answer lets a held turn go on to the dialer or refuses
-- it, an operator's act. Version 9's third line, `install-tables`, joins
-- with the act that asks it.
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn']::TEXT[]
);

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points',
                  'check-model',
                  'lay-schema', 'install-state',
                  'release-turn', 'refuse-turn']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state']::TEXT[];

-- **An answer a person asked**, written after its first record and before
-- its frame, keyed by that record's identity by its shape alone, as
-- `restore_named` is: the line asked, and the run and turn the trace's
-- `Held` record names, each 1 to 256 bytes with no control character
-- (Unicode's `Cc`), the contract's rule. The first record's action is the
-- line; this row names which held turn it answered.
CREATE TABLE held_answer (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  line TEXT NOT NULL CHECK (line IS NOT NULL AND line IN ('release-turn', 'refuse-turn')),
  run TEXT NOT NULL CHECK (
    run IS NOT NULL
    AND octet_length(run) BETWEEN 1 AND 256
    AND run !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  turn TEXT NOT NULL CHECK (
    turn IS NOT NULL
    AND octet_length(turn) BETWEEN 1 AND 256
    AND turn !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX held_answer_of_agent ON held_answer (agent_id, asked_at DESC);

CREATE TRIGGER held_answer_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON held_answer
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER held_answer_refuses_truncate
  BEFORE TRUNCATE ON held_answer
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
