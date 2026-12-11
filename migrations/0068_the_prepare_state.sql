-- **The Prepare state page's store** (Spec 6.4; the operator's design of
-- 2026-12-10, `brief-2026-12-10-the-prepare-state.md`): an agent's
-- declared state entries, each entry's drafted values, and a change Claude
-- Code made over a value it did not read, held for a person's confirm,
-- and the record of a seed beside its first record.
--
-- Every table is new, so no stored row is read under a new rule. Each is
-- append-only by trigger, as the system prompt's saved versions are
-- (`0064`). **Each CHECK is false, never unknown, on a missing value**,
-- 0014's rule.

-- **A declared entry, versioned**: its key, a sentence on what it holds and
-- the shape of its value (`state_value::Shape`'s closed set). A later
-- version changes the sentence or the shape, or retires the entry; the key
-- is the same in every version of an entry (checked by the store, which
-- copies it), and another key is another entry. A key is 1 to 255 bytes,
-- the board's `KEY_BYTES`. At most one live entry per agent and key, and at
-- most 32 live per agent, are the store's to check, under a lock on the
-- agent's row.
CREATE TABLE state_entry (
  entry_id TEXT NOT NULL CHECK (entry_id IS NOT NULL AND entry_id ~ '^se-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  key TEXT NOT NULL CHECK (key IS NOT NULL AND octet_length(key) BETWEEN 1 AND 255),
  sentence TEXT NOT NULL CHECK (
    sentence IS NOT NULL AND octet_length(sentence) BETWEEN 1 AND 500
    AND position(E'\n' IN sentence) = 0 AND position(E'\r' IN sentence) = 0
  ),
  shape TEXT NOT NULL CHECK (
    shape IS NOT NULL
    AND shape IN ('text', 'number', 'true or false', 'list', 'object', 'any JSON')
  ),
  retired BOOLEAN NOT NULL CHECK (retired IS NOT NULL),
  person_id person_id NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (entry_id, version)
);

CREATE INDEX state_entry_of_agent ON state_entry (agent_id, entry_id, version DESC);

-- **An entry's drafted value, versioned** as the system prompt is: its
-- compact spelling, the board's `encode` (`state_value::written`), with its
-- digest and size checked against it, at most 61,440 bytes. Its source is
-- `typed` (typed or pasted), `file`, or `claude`, a value Claude Code wrote,
-- which names its turn and the person whose turn it was. **A person's draft
-- has its first record; Claude Code's is the turn's own**, as a proposal is
-- (`0061`), and has one only where a person confirmed it from a held change,
-- the confirm's.
CREATE TABLE state_draft (
  draft_id TEXT PRIMARY KEY CHECK (draft_id IS NOT NULL AND draft_id ~ '^sd-[0-9a-f]{16}$'),
  entry_id TEXT NOT NULL,
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  value TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  source TEXT NOT NULL CHECK (source IS NOT NULL AND source IN ('typed', 'file', 'claude')),
  turn_id TEXT REFERENCES claude_turn (turn_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  first_record audit_id UNIQUE,
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT state_draft_a_persons_draft_has_its_record CHECK (
    source IS NOT NULL AND (source = 'claude' OR first_record IS NOT NULL)
  ),
  CONSTRAINT state_draft_one_row_per_version UNIQUE (entry_id, version),
  CONSTRAINT state_draft_a_value_is_its_digest CHECK (
    value IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
    AND bytes = octet_length(value)
    AND bytes BETWEEN 1 AND 61440
    AND sha256 = encode(sha256(convert_to(value, 'UTF8')), 'hex')
  ),
  CONSTRAINT state_draft_claude_names_its_turn CHECK (
    source IS NOT NULL AND ((source = 'claude') = (turn_id IS NOT NULL))
  )
);

-- **A change Claude Code made over a value it did not read**, held: the
-- version it read (`base`, 0 for none), the head standing when it was read
-- back, and the value, never landed by itself. A person confirms it, which
-- lands it as the next version with source `claude`, or discards it, each a
-- row of `state_held_act`.
CREATE TABLE state_held (
  held_id TEXT PRIMARY KEY CHECK (held_id IS NOT NULL AND held_id ~ '^sh-[0-9a-f]{16}$'),
  entry_id TEXT NOT NULL,
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  base BIGINT NOT NULL CHECK (base IS NOT NULL AND base >= 0),
  head_then BIGINT NOT NULL CHECK (head_then IS NOT NULL AND head_then >= 0),
  value TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  turn_id TEXT NOT NULL REFERENCES claude_turn (turn_id),
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT state_held_a_value_is_its_digest CHECK (
    value IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
    AND bytes = octet_length(value)
    AND bytes BETWEEN 1 AND 61440
    AND sha256 = encode(sha256(convert_to(value, 'UTF8')), 'hex')
  )
);

CREATE INDEX state_held_of_entry ON state_held (entry_id, made_at);

CREATE TABLE state_held_act (
  held_id TEXT PRIMARY KEY REFERENCES state_held (held_id),
  act TEXT NOT NULL CHECK (act IS NOT NULL AND act IN ('confirmed', 'discarded')),
  person_id person_id NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  acted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

-- **What a seed's first record does not hold stands here** (Spec 6.4,
-- 7.5), as `prompt_install` stands beside an install's: one row per seed a
-- person asked, written after its first record and before its frame,
-- naming the prompt's saved version, its digest and its length, and one
-- row per entry sent, in the order sent, naming the entry's version, the
-- draft's version, the key, and the value's digest and length. **Never the
-- prompt's text or a value**: both stand in their own versioned rows, and
-- the seed names them. The prompt is at most 32,768 bytes, as an install's.
-- An entry is never sent twice in one seed, nor a key.
CREATE TABLE state_seed (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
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

CREATE TABLE state_seed_entry (
  first_record audit_id NOT NULL REFERENCES state_seed (first_record),
  ordinal INTEGER NOT NULL CHECK (ordinal IS NOT NULL AND ordinal BETWEEN 0 AND 31),
  entry_id TEXT NOT NULL CHECK (entry_id IS NOT NULL AND entry_id ~ '^se-[0-9a-f]{16}$'),
  entry_version BIGINT NOT NULL CHECK (entry_version IS NOT NULL AND entry_version >= 1),
  draft_version BIGINT NOT NULL CHECK (draft_version IS NOT NULL AND draft_version >= 1),
  key TEXT NOT NULL CHECK (key IS NOT NULL AND octet_length(key) BETWEEN 1 AND 255),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 61440),
  PRIMARY KEY (first_record, ordinal),
  CONSTRAINT state_seed_entry_once UNIQUE (first_record, entry_id),
  CONSTRAINT state_seed_key_once UNIQUE (first_record, key)
);

-- **The save point a seed's answer published**, a row of its own written
-- at the answer, since the request's rows stand before it. A save point is
-- 1 to 255 bytes with no control character, as `restore_named` checks one.
CREATE TABLE state_seed_answer (
  first_record audit_id PRIMARY KEY REFERENCES state_seed (first_record),
  save_point TEXT NOT NULL CHECK (
    save_point IS NOT NULL
    AND octet_length(save_point) BETWEEN 1 AND 255
    AND save_point !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  answered_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

CREATE FUNCTION state_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the agent''s prepared state is append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER state_entry_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_entry
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_entry_refuses_truncate
  BEFORE TRUNCATE ON state_entry
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_draft_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_draft
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_draft_refuses_truncate
  BEFORE TRUNCATE ON state_draft
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_held_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_held
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_held_refuses_truncate
  BEFORE TRUNCATE ON state_held
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_held_act_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_held_act
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_held_act_refuses_truncate
  BEFORE TRUNCATE ON state_held_act
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_seed
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_refuses_truncate
  BEFORE TRUNCATE ON state_seed
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_entry_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_seed_entry
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_entry_refuses_truncate
  BEFORE TRUNCATE ON state_seed_entry
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_answer_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_seed_answer
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_seed_answer_refuses_truncate
  BEFORE TRUNCATE ON state_seed_answer
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();

-- **The audit's targets gain the three**, each by its row's identity: an
-- entry's version (`se-`), a draft (`sd-`), and a person's act on a held
-- change (`sh-`). The list keeps every kind it held, `0064`'s among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo', 'proposal',
      'system_prompt', 'state_entry', 'state_draft', 'state_held'
    )
  ),
  ADD CONSTRAINT audit_a_state_entry_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'state_entry'
      OR (target_id IS NOT NULL AND target_id ~ '^se-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_a_state_draft_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'state_draft'
      OR (target_id IS NOT NULL AND target_id ~ '^sd-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_a_state_held_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'state_held'
      OR (target_id IS NOT NULL AND target_id ~ '^sh-[0-9a-f]{16}$')
    )
  );
