-- **The move: the schema laid and the state installed** (Spec 6.4, 7.5 and
-- 7.9; `weaver-admin-operator-contract` section 8.16, version 8, at
-- WeaverAgent main `d9cb3b35`, where pull request 783 merged; the
-- Planner's word of 2026-12-15, C3b).
--
-- Three parts: the two lines in the roles' vocabulary and in an unedited
-- `operator`; one row per lay a person asked, and its answer, the latest
-- laid answer naming the version laid on the agent; and one row per
-- install a person asked, its entries and its answer.
--
-- Every table is new, so no stored row is read under a new rule. Each is
-- append-only by trigger, under 0068's function. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule.

-- **`lay-schema` and `install-state` join the vocabulary**, and the seeded
-- `operator` takes both where it still holds exactly 0066's lines. An
-- `operator` an admin has edited is left as it stands, and `observer` never
-- takes either: laying a schema and replacing all of state are an
-- operator's acts.
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state']::TEXT[]
);

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points',
                  'check-model',
                  'lay-schema', 'install-state']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model']::TEXT[];

-- **A lay a person asked**, written after its first record and before its
-- frame, keyed by that record's identity by its shape alone, as
-- `state_seed` is: the staged version sent, its number and its origin as
-- the frame names them, and the file's digest and length. Never the file's
-- text: the version holds it.
CREATE TABLE schema_lay (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  version_id TEXT NOT NULL REFERENCES schema_version (version_id),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  origin TEXT NOT NULL CHECK (
    origin IS NOT NULL AND octet_length(origin) BETWEEN 1 AND 255 AND origin ~ '^[ -~]+$'
  ),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 65536),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX schema_lay_of_agent ON schema_lay (agent_id, asked_at DESC);

-- **A lay's answer at exit 0**, `schema_laid`: whether the file and the key
-- both stood already. The latest answered lay of an agent names the
-- version laid on it, the one Install state judges the rows against.
CREATE TABLE schema_lay_answer (
  first_record audit_id PRIMARY KEY REFERENCES schema_lay (first_record),
  again BOOLEAN NOT NULL CHECK (again IS NOT NULL),
  answered_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

-- **An install a person asked**, as `state_seed` stands beside a seed's
-- first record: the version laid that the rows were judged against, the
-- prompt's saved version, digest and length, and the count of entries.
CREATE TABLE state_install (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  laid_version_id TEXT NOT NULL REFERENCES schema_version (version_id),
  prompt_version BIGINT NOT NULL CHECK (prompt_version IS NOT NULL AND prompt_version >= 1),
  prompt_sha256 TEXT NOT NULL CHECK (
    prompt_sha256 IS NOT NULL AND prompt_sha256 ~ '^[0-9a-f]{64}$'
  ),
  prompt_bytes INTEGER NOT NULL CHECK (
    prompt_bytes IS NOT NULL AND prompt_bytes BETWEEN 1 AND 32768
  ),
  entries INTEGER NOT NULL CHECK (entries IS NOT NULL AND entries BETWEEN 0 AND 32),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

-- **Each entry an install sent, in the order sent**: a keyed entry names
-- its entry, the entry's version and the draft's; a table's names the
-- count of its rows. Each names its key and the digest and length of its
-- value's compact spelling. Never a value.
CREATE TABLE state_install_entry (
  first_record audit_id NOT NULL REFERENCES state_install (first_record),
  ordinal INTEGER NOT NULL CHECK (ordinal IS NOT NULL AND ordinal BETWEEN 0 AND 31),
  key TEXT NOT NULL CHECK (key IS NOT NULL AND octet_length(key) BETWEEN 1 AND 255),
  entry_id TEXT CHECK (entry_id ~ '^se-[0-9a-f]{16}$'),
  entry_version BIGINT CHECK (entry_version >= 1),
  draft_version BIGINT CHECK (draft_version >= 1),
  table_rows INTEGER CHECK (table_rows >= 0),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 61440),
  PRIMARY KEY (first_record, ordinal),
  CONSTRAINT state_install_key_once UNIQUE (first_record, key),
  CONSTRAINT state_install_entry_is_an_entry_or_a_table CHECK (
    (num_nonnulls(entry_id, entry_version, draft_version) = 3 AND table_rows IS NULL)
    OR (num_nonnulls(entry_id, entry_version, draft_version) = 0 AND table_rows IS NOT NULL)
  )
);

-- **The save point an install's answer published**, as a seed's.
CREATE TABLE state_install_answer (
  first_record audit_id PRIMARY KEY REFERENCES state_install (first_record),
  save_point TEXT NOT NULL CHECK (
    save_point IS NOT NULL
    AND octet_length(save_point) BETWEEN 1 AND 255
    AND save_point !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  answered_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

CREATE TRIGGER schema_lay_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON schema_lay
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_lay_refuses_truncate
  BEFORE TRUNCATE ON schema_lay
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_lay_answer_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON schema_lay_answer
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_lay_answer_refuses_truncate
  BEFORE TRUNCATE ON schema_lay_answer
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_install
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_refuses_truncate
  BEFORE TRUNCATE ON state_install
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_entry_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_install_entry
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_entry_refuses_truncate
  BEFORE TRUNCATE ON state_install_entry
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_answer_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_install_answer
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_answer_refuses_truncate
  BEFORE TRUNCATE ON state_install_answer
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
