-- **Schema templates, the schema staged for an agent, and its rows** (Spec
-- 6.4; the operator's rulings of 2026-12-11 and 2026-12-12; C1): the
-- library of `schema.toml` files, each version immutable; the version each
-- agent is given at the move, replaceable until then; and the rows of the
-- staged version's tables, each row versioned.
--
-- Every table is new, so no stored row is read under a new rule. Each is
-- append-only by trigger, under 0068's function. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule.

-- **A schema template**, by its name, unique without regard to case. A
-- person's template names the person and its first record; template 1,
-- made below, names neither.
CREATE TABLE schema (
  schema_id TEXT PRIMARY KEY CHECK (schema_id IS NOT NULL AND schema_id ~ '^sc-[0-9a-f]{16}$'),
  name TEXT NOT NULL CHECK (
    name IS NOT NULL AND octet_length(name) BETWEEN 1 AND 100
    AND position(E'\n' IN name) = 0 AND position(E'\r' IN name) = 0
  ),
  person_id person_id REFERENCES person (person_id),
  first_record audit_id UNIQUE,
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT schema_a_persons_template_has_its_record CHECK (
    (person_id IS NULL) = (first_record IS NULL)
  )
);
CREATE UNIQUE INDEX schema_one_name ON schema (lower(name));

-- **A version of a template**: the file's text as written, its digest and
-- size, the version shown when it was saved (`based_on`, of any template),
-- and how it was written. The digest is the SHA-256 of the bytes, the one
-- `[state-schema]` names; there is no canonical form. A version is never
-- changed: a save makes the next one. Only a file the schema file's parse
-- accepts is saved, which the store checks before the insert.
CREATE TABLE schema_version (
  version_id TEXT PRIMARY KEY CHECK (version_id IS NOT NULL AND version_id ~ '^sv-[0-9a-f]{16}$'),
  schema_id TEXT NOT NULL REFERENCES schema (schema_id),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  text TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  based_on TEXT REFERENCES schema_version (version_id),
  source TEXT NOT NULL CHECK (source IS NOT NULL AND source IN ('template', 'form', 'file')),
  person_id person_id REFERENCES person (person_id),
  first_record audit_id UNIQUE,
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT schema_version_one_row_per_version UNIQUE (schema_id, version),
  CONSTRAINT schema_version_a_text_is_its_digest CHECK (
    text IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
    AND bytes = octet_length(text)
    AND bytes BETWEEN 0 AND 65536
    AND sha256 = encode(sha256(convert_to(text, 'UTF8')), 'hex')
  ),
  CONSTRAINT schema_version_a_persons_version_has_its_record CHECK (
    source IS NOT NULL
    AND (source = 'template') = (person_id IS NULL)
    AND (person_id IS NULL) = (first_record IS NULL)
  )
);

-- **The version staged for an agent**: the newest row is the one the move
-- hands over. Staging again replaces it, until the move lays it.
CREATE TABLE agent_schema_staged (
  staged_seq BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  version_id TEXT NOT NULL REFERENCES schema_version (version_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  staged_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX agent_schema_staged_of_agent ON agent_schema_staged (agent_id, staged_seq DESC);

-- **A row of a staged table, versioned**: the table's name, the key
-- column's value in its compact spelling, the row object in its compact
-- spelling with its digest and size (none where the version removes the
-- row), and the staged version it was judged under, so a row saved under
-- an older staging is read by its own rule. A person's edit is `typed`; a
-- CSV import's rows are `import`, each naming the import, all under the
-- import's one first record. At most one live row per agent, table and key
-- is the store's to check, under the agent's state lock.
CREATE TABLE state_row (
  row_id TEXT NOT NULL CHECK (row_id IS NOT NULL AND row_id ~ '^sr-[0-9a-f]{16}$'),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  table_name TEXT NOT NULL CHECK (
    table_name IS NOT NULL AND table_name ~ '^[a-z][a-z0-9_]{0,62}$'
  ),
  key TEXT NOT NULL CHECK (key IS NOT NULL AND octet_length(key) BETWEEN 1 AND 61440),
  value TEXT,
  sha256 TEXT,
  bytes INTEGER,
  removed BOOLEAN NOT NULL CHECK (removed IS NOT NULL),
  version_id TEXT NOT NULL REFERENCES schema_version (version_id),
  source TEXT NOT NULL CHECK (source IS NOT NULL AND source IN ('typed', 'import')),
  import_id TEXT CHECK (import_id IS NULL OR import_id ~ '^si-[0-9a-f]{16}$'),
  person_id person_id NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL CHECK (first_record IS NOT NULL),
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (row_id, version),
  CONSTRAINT state_row_a_value_is_its_digest CHECK (
    removed IS NOT NULL AND (
      (removed AND value IS NULL AND sha256 IS NULL AND bytes IS NULL)
      OR (
        NOT removed AND value IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
        AND bytes = octet_length(value)
        AND bytes BETWEEN 2 AND 61440
        AND sha256 = encode(sha256(convert_to(value, 'UTF8')), 'hex')
      )
    )
  ),
  CONSTRAINT state_row_an_import_names_itself CHECK (
    source IS NOT NULL AND (source = 'import') = (import_id IS NOT NULL)
  )
);
CREATE INDEX state_row_of_table ON state_row (agent_id, table_name, row_id, version DESC);

CREATE TRIGGER schema_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON schema
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_refuses_truncate
  BEFORE TRUNCATE ON schema
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_version_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON schema_version
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER schema_version_refuses_truncate
  BEFORE TRUNCATE ON schema_version
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER agent_schema_staged_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON agent_schema_staged
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER agent_schema_staged_refuses_truncate
  BEFORE TRUNCATE ON agent_schema_staged
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_row_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_row
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_row_refuses_truncate
  BEFORE TRUNCATE ON state_row
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();

-- **Template 1, made here** (WeaverAgent's `weaver-types-Spec` section 2.1,
-- as read at a0510f87): one `entries` table keyed by `key`, a required
-- `json` value, the default election and the query `entry`. Its text is
-- `schema_file::TEMPLATE_1` byte for byte, which a test holds.
INSERT INTO schema (schema_id, name) VALUES ('sc-0000000000000001', 'Template 1');
INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, source)
SELECT 'sv-0000000000000001', 'sc-0000000000000001', 1, t,
       encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), 'template'
FROM (SELECT $template$about = "Template 1: one entries table, a value under each key."

[[table]]
name = "entries"
about = "One value under each key."
key = "key"

[[table.column]]
name = "key"
type = "text"
required = true
about = "The entry's name."

[[table.column]]
name = "value"
type = "json"
required = true
about = "The entry's value, in its compact spelling."

[election]
all-kinds = true
keys = [
  { kind = "message.user", paths = ["content"] },
  { kind = "message.assistant", paths = ["content"] },
]

[[query]]
name = "entry"
about = "The value under one key."
sql = "SELECT value FROM entries WHERE key = :key"
parameters = [{ name = "key", type = "text" }]
$template$::text AS t) template;

-- **The audit's targets gain four**, each by its row's identity: a
-- template (`sc-`), a template's version (`sv-`), a row (`sr-`) and an
-- import (`si-`). A staging names the agent. The list keeps every kind it
-- held, `0068`'s among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo', 'proposal',
      'system_prompt', 'state_entry', 'state_draft', 'state_held', 'schema',
      'schema_version', 'state_row', 'state_import'
    )
  ),
  ADD CONSTRAINT audit_a_schema_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'schema'
      OR (target_id IS NOT NULL AND target_id ~ '^sc-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_a_schema_version_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'schema_version'
      OR (target_id IS NOT NULL AND target_id ~ '^sv-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_a_state_row_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'state_row'
      OR (target_id IS NOT NULL AND target_id ~ '^sr-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_a_state_import_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'state_import'
      OR (target_id IS NOT NULL AND target_id ~ '^si-[0-9a-f]{16}$')
    )
  );
