-- **A replay is asked** (`weaver-admin-operator-contract` section 8.21,
-- version 13; `weaver-link-Spec` section 5; the operator's rulings of
-- 2026-12-30).
--
-- Two parts: the line `replay` in the roles' vocabulary and in an unedited
-- `operator`, and the record beside each ask's first, as `held_answer` (0076)
-- stands.
--
-- **What it does to stored rows.** The vocabulary's constraint takes one more
-- line and refuses nothing it took, so every stored role still meets it, and
-- the table is new. **Each CHECK is false, never unknown, on a missing value**,
-- 0014's rule.

-- **`replay` joins the vocabulary**, and the seeded `operator` takes it where
-- it still holds exactly 0079's lines. An `operator` an admin has edited is
-- left as it stands, and `observer` never takes it: a replay takes the agent's
-- cards, and is answered only once the agent is down.
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn',
                     'install-tables', 'set-conversation', 'remove-loop',
                     'replay']::TEXT[]
);

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points',
                  'check-model',
                  'lay-schema', 'install-state',
                  'release-turn', 'refuse-turn',
                  'install-tables', 'set-conversation', 'remove-loop',
                  'replay']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn',
                     'install-tables', 'set-conversation', 'remove-loop']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn',
                     'install-tables', 'set-conversation', 'remove-loop']::TEXT[];

-- **A replay a person asked**, written after its first record and before its
-- frame, keyed by that record's identity by its shape alone, as `held_answer`
-- is: the run and the last turn that is fed, the name that the second trace
-- stands under, and the stream's size and digest. Never a word of what was
-- said. The ranges are the contract's.
CREATE TABLE replay_ask (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  source_session TEXT NOT NULL CHECK (
    source_session IS NOT NULL
    AND octet_length(source_session) BETWEEN 1 AND 512
    AND source_session !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  source_run TEXT NOT NULL CHECK (
    source_run IS NOT NULL AND source_run ~ '^[ -~]{1,128}$'
  ),
  source_through BIGINT NOT NULL CHECK (
    source_through IS NOT NULL AND source_through BETWEEN 1 AND 9007199254740991
  ),
  session TEXT NOT NULL CHECK (
    session IS NOT NULL
    AND octet_length(session) BETWEEN 1 AND 512
    AND session !~ '[\x01-\x1f\x7f-\x9f]'
    AND session <> source_session
  ),
  bytes BIGINT NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 67108864),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX replay_ask_of_agent ON replay_ask (agent_id, asked_at DESC);

CREATE TRIGGER replay_ask_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON replay_ask
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER replay_ask_refuses_truncate
  BEFORE TRUNCATE ON replay_ask
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
