-- **The faces' three lines and their records** (`weaver-admin-operator-contract`
-- sections 8.9, 8.18 and 8.19, versions 9 and 10, at WeaverAgent main
-- `1d869a61`; the operator's approval of 2026-12-18, s115, F1).
--
-- Three parts: the three lines in the roles' vocabulary and in an unedited
-- `operator`; the record beside each new ask's first, as `held_answer`
-- (0076) and `state_install` (0073) stand; and a loop install's name and
-- cap.
--
-- **What it does to stored rows.** Every rule here widens: the vocabulary's
-- constraint takes three more lines and refuses nothing it took, so every
-- stored role still meets it; the tables are new; and `loop_install`'s two
-- new columns may be absent, so a row kept under 0041 reads as an install
-- of the loop `default` at the default cap of 8, which is what every
-- install before version 10 laid. Adding a column with no default writes
-- no row, so 0041's append-only trigger is not met. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule, the members that may
-- be absent excepted.

-- **`install-tables`, `set-conversation` and `remove-loop` join the
-- vocabulary**, and the seeded `operator` takes all three where it still
-- holds exactly 0076's lines. An `operator` an admin has edited is left as
-- it stands, and `observer` never takes any: each changes what the agent
-- holds or what its next turn reads, an operator's act.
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
                     'install-tables', 'set-conversation', 'remove-loop']::TEXT[]
);

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points',
                  'check-model',
                  'lay-schema', 'install-state',
                  'release-turn', 'refuse-turn',
                  'install-tables', 'set-conversation', 'remove-loop']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model',
                     'lay-schema', 'install-state',
                     'release-turn', 'refuse-turn']::TEXT[];

-- **A channel's conversation a person asked set** (section 8.19), written
-- after its first record and before its frame, keyed by that record's
-- identity by its shape alone, as `held_answer` is: the `routes` row's
-- position, and the conversation, or none where the ask cleared it. The
-- last kept value of a channel is the latest of these whose outcome record
-- answers it `ok` (the operator's ruling of 2026-12-18, Q2): no table holds
-- the conversations themselves.
CREATE TABLE conversation_set (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  channel BIGINT NOT NULL CHECK (
    channel IS NOT NULL AND channel BETWEEN 0 AND 9007199254740991
  ),
  conversation TEXT CHECK (conversation ~ '^[A-Za-z0-9._-]{1,64}$'),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX conversation_set_of_channel
  ON conversation_set (agent_id, channel, asked_at DESC);

-- **A loop a person asked removed** (section 8.9, version 10): its name,
-- the grammar of 8.9, `wires` reserved.
CREATE TABLE laid_loop_removal (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  name TEXT NOT NULL CHECK (
    name IS NOT NULL AND name ~ '^[a-z0-9-]{1,64}$' AND name <> 'wires'
  ),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

-- **A loop install's name and cap** (section 8.9, version 10), where the
-- install named them. Absent on every row kept before, read as `default` at
-- 8.
ALTER TABLE loop_install
  ADD COLUMN name TEXT CHECK (name ~ '^[a-z0-9-]{1,64}$' AND name <> 'wires'),
  ADD COLUMN max_decodes INTEGER CHECK (max_decodes BETWEEN 1 AND 63);

-- **The tables a person asked installed alone** (section 8.18), as
-- `state_install` stands beside an install's first record: the version
-- laid the rows were judged against, and the count of tables sent. There
-- is no prompt.
CREATE TABLE tables_install (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  laid_version_id TEXT NOT NULL REFERENCES schema_version (version_id),
  tables INTEGER NOT NULL CHECK (tables IS NOT NULL AND tables BETWEEN 1 AND 9),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

-- **Each table sent, in the order sent**: its name, the count of its rows,
-- and the digest and length of its list's compact spelling. Never a value.
CREATE TABLE tables_install_entry (
  first_record audit_id NOT NULL REFERENCES tables_install (first_record),
  ordinal INTEGER NOT NULL CHECK (ordinal IS NOT NULL AND ordinal BETWEEN 0 AND 8),
  table_name TEXT NOT NULL CHECK (
    table_name IS NOT NULL AND table_name ~ '^[a-z][a-z0-9_]{0,62}$'
  ),
  table_rows INTEGER NOT NULL CHECK (table_rows IS NOT NULL AND table_rows >= 0),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 2 AND 61440),
  PRIMARY KEY (first_record, ordinal),
  CONSTRAINT tables_install_table_once UNIQUE (first_record, table_name)
);

-- **Each row sent, by its table and its place**, as 0078's
-- `state_install_row`: an agent's refusal names a row by its place.
CREATE TABLE tables_install_row (
  first_record audit_id NOT NULL REFERENCES tables_install (first_record),
  table_name TEXT NOT NULL CHECK (
    table_name IS NOT NULL AND table_name ~ '^[a-z][a-z0-9_]{0,62}$'
  ),
  place INTEGER NOT NULL CHECK (place IS NOT NULL AND place >= 0),
  row_id TEXT NOT NULL CHECK (row_id IS NOT NULL AND row_id ~ '^sr-[0-9a-f]{16}$'),
  row_version BIGINT NOT NULL CHECK (row_version IS NOT NULL AND row_version >= 1),
  PRIMARY KEY (first_record, table_name, place),
  CONSTRAINT tables_install_row_names_a_sent_table
    FOREIGN KEY (first_record, table_name)
    REFERENCES tables_install_entry (first_record, table_name),
  CONSTRAINT tables_install_row_names_a_row_version
    FOREIGN KEY (row_id, row_version) REFERENCES state_row (row_id, version)
);

-- **The save point the tables' install published**, as an install's.
CREATE TABLE tables_install_answer (
  first_record audit_id PRIMARY KEY REFERENCES tables_install (first_record),
  save_point TEXT NOT NULL CHECK (
    save_point IS NOT NULL
    AND octet_length(save_point) BETWEEN 1 AND 255
    AND save_point !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  answered_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

CREATE TRIGGER conversation_set_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON conversation_set
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER conversation_set_refuses_truncate
  BEFORE TRUNCATE ON conversation_set
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER laid_loop_removal_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON laid_loop_removal
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER laid_loop_removal_refuses_truncate
  BEFORE TRUNCATE ON laid_loop_removal
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON tables_install
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_refuses_truncate
  BEFORE TRUNCATE ON tables_install
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_entry_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON tables_install_entry
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_entry_refuses_truncate
  BEFORE TRUNCATE ON tables_install_entry
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_row_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON tables_install_row
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_row_refuses_truncate
  BEFORE TRUNCATE ON tables_install_row
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_answer_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON tables_install_answer
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER tables_install_answer_refuses_truncate
  BEFORE TRUNCATE ON tables_install_answer
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
