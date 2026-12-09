-- **The system prompt's saved versions** (Spec 6.3, 7.5; the operator's
-- word of 2026-12-08, `brief-2026-12-08-the-system-prompt-drafts.md`):
-- the System prompt box takes text on every agent, whatever its admin
-- service speaks, and Save keeps it here, versioned per agent. Writing a
-- prompt depends on Weaver Web alone; putting one on the agent stays
-- Install prompt's, through admin-con at version 4 of the operator
-- contract (migration `0051`), which sends the latest saved version.
--
-- **One row per save**, after its first record in the audit, numbered
-- within its agent from 1. A later save is a new version and never an edit
-- in place. An agent with no row opens the box holding the shipped default
-- (`src/surfaces/system-prompt-default.txt`), marked as not saved, and the
-- default is never a row until a person saves it.
--
-- A text is 1 to 32,768 bytes, the bound beside the box; the rule a seed
-- checks (`admin_service::check_prompt`: no control character but tab, line
-- feed and carriage return, and at most 32,768 bytes as the agent carries
-- it) is the save's too, so every saved version is one an install can
-- send. Its digest and length are checked against it here. Append-only, as
-- the audit is (migration `0014`). **Each CHECK is false, never unknown, on
-- a missing value**, 0014's rule.
CREATE TABLE system_prompt (
  draft_id TEXT PRIMARY KEY CHECK (draft_id IS NOT NULL AND draft_id ~ '^sp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  text TEXT NOT NULL,
  sha256 TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  person_id person_id NOT NULL REFERENCES person (person_id),
  -- The save's first record, by its identity's shape alone, as
  -- `claude_app_prompt.first_record` is.
  first_record audit_id NOT NULL UNIQUE,
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  CONSTRAINT system_prompt_one_row_per_version UNIQUE (agent_id, version),
  CONSTRAINT system_prompt_a_text_is_its_digest CHECK (
    text IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
    AND bytes = octet_length(text)
    AND bytes BETWEEN 1 AND 32768
    AND sha256 = encode(sha256(convert_to(text, 'UTF8')), 'hex')
  )
);

CREATE FUNCTION system_prompt_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the system prompt''s saved versions are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER system_prompt_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON system_prompt
  FOR EACH ROW EXECUTE FUNCTION system_prompt_is_append_only();
CREATE TRIGGER system_prompt_refuses_truncate
  BEFORE TRUNCATE ON system_prompt
  FOR EACH STATEMENT EXECUTE FUNCTION system_prompt_is_append_only();

-- **The audit's targets gain a save of the system prompt**, by its row's
-- `sp-` identity. The list keeps every kind it held, `0061`'s among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo', 'proposal',
      'system_prompt'
    )
  ),
  ADD CONSTRAINT audit_a_system_prompt_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'system_prompt'
      OR (target_id IS NOT NULL AND target_id ~ '^sp-[0-9a-f]{16}$')
    )
  );
