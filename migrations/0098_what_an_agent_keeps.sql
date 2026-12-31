-- **What an agent keeps of its save points** (Spec 7.13;
-- `weaver-admin-operator-contract` section 8.22, version 14).
--
-- Three parts: the line `keep-save-points` in the roles' vocabulary and in an
-- unedited `operator`; the record beside each ask's first; and what each agent
-- last said that it keeps.
--
-- **What it does to stored rows.** The vocabulary's constraint takes one more
-- line and refuses nothing it took, so every stored role still meets it, and
-- the two tables are new. **Each CHECK is false, never unknown, on a missing
-- value**, 0014's rule.

-- **`keep-save-points` joins the vocabulary**, and the seeded `operator` takes
-- it where it still holds exactly 0093's lines. An `operator` an admin has
-- edited is left as it stands, and `observer` never takes it: a smaller number
-- lets the agent remove save points.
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
                     'replay', 'keep-save-points']::TEXT[]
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
                  'replay', 'keep-save-points']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn',
                     'install-tables', 'set-conversation', 'remove-loop',
                     'replay']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn',
                     'install-tables', 'set-conversation', 'remove-loop',
                     'replay']::TEXT[];

-- **An ask of what is kept**, written after its first record and before its
-- frame, keyed by that record's identity by its shape alone, as `replay_ask`
-- is: the number, or a mark put or taken off, by the save point's digest and
-- its owner. A person marks for themself alone, and the server, with no person,
-- for a pack alone.
CREATE TABLE keep_ask (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id REFERENCES person (person_id),
  act TEXT NOT NULL CHECK (act IS NOT NULL AND act IN ('keep', 'mark', 'unmark')),
  keep INTEGER CHECK (keep IS NULL OR keep BETWEEN 1 AND 1000),
  save_point TEXT CHECK (save_point IS NULL OR save_point ~ '^[0-9a-f]{64}$'),
  owner TEXT CHECK (owner IS NULL OR owner ~ '^(person|tp-[0-9a-f]{16})$'),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT keep_ask_is_one_of_three CHECK (
    num_nonnulls(keep) = CASE WHEN act = 'keep' THEN 1 ELSE 0 END
    AND num_nonnulls(save_point, owner) = CASE WHEN act = 'keep' THEN 0 ELSE 2 END
  ),
  CONSTRAINT keep_ask_marks_for_its_asker CHECK (
    CASE WHEN act = 'keep' THEN person_id IS NOT NULL
      ELSE (owner = 'person') = (person_id IS NOT NULL) END
  )
);
CREATE INDEX keep_ask_of_agent ON keep_ask (agent_id, asked_at DESC);

CREATE TRIGGER keep_ask_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON keep_ask
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER keep_ask_refuses_truncate
  BEFORE TRUNCATE ON keep_ask
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();

-- **What the agent last said**, one row for each: the number, none from a root
-- program older than the ask; the marks; and its list of save points, none
-- where it never gave one. It is the agent's own word with its time, and each
-- answer takes the place of the one before it.
CREATE TABLE trace.kept_points (
  agent_id agent_id PRIMARY KEY REFERENCES agent (agent_id),
  keep INTEGER CHECK (keep IS NULL OR keep BETWEEN 1 AND 1000),
  marks JSONB NOT NULL CHECK (marks IS NOT NULL AND jsonb_typeof(marks) = 'array'),
  points JSONB CHECK (points IS NULL OR jsonb_typeof(points) = 'array'),
  cut BOOLEAN NOT NULL DEFAULT false,
  said_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  listed_at TIMESTAMPTZ,
  CONSTRAINT kept_points_a_list_has_its_time CHECK ((points IS NULL) = (listed_at IS NULL))
);
