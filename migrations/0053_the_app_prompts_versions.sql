-- **The app prompt's versions** (Spec 2.16; the operator's ruling of
-- 2026-12-05 that the app prompt is edited on IAM's Claude Code page): the
-- repository's `src/claude/app-prompt.md` is the shipped text, and this
-- table keeps the text in use. The newest row is in use; with no row, the
-- shipped text is. Each row is one admin's write, after its first record
-- in the audit: an edit saved (`edited`), an earlier version made current
-- again (`restored`, naming it), or the way back to the shipped text
-- (`shipped`). **A `shipped` row holds no text**: it means the shipped
-- text of the release that runs, so a later release's text follows it,
-- and a turn's own digest says which text it ran under. The app prompt is
-- distinct from an agent's system prompt, which the agent keeps.
--
-- A text is 1 to 65,536 bytes (`APP_PROMPT_BOUND`), and its digest and
-- length are checked against it here. Append-only, as the audit is
-- (migration `0014`). **Each CHECK is false, never unknown, on a missing
-- value**, 0014's rule.
CREATE TABLE claude_app_prompt (
  version BIGINT PRIMARY KEY CHECK (version IS NOT NULL AND version >= 1),
  source TEXT NOT NULL CHECK (
    source IS NOT NULL AND source IN ('edited', 'restored', 'shipped')
  ),
  text TEXT,
  sha256 TEXT,
  bytes INTEGER,
  restored_from BIGINT REFERENCES claude_app_prompt (version),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  -- The write's first record, by its identity's shape alone, as
  -- `claude_ask.first_record` is.
  first_record audit_id NOT NULL UNIQUE,
  saved_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT claude_app_prompt_a_text_is_its_source CHECK (
    source IS NOT NULL AND (
      (
        source = 'shipped'
        AND text IS NULL AND sha256 IS NULL AND bytes IS NULL
      )
      OR (
        source <> 'shipped'
        AND text IS NOT NULL AND sha256 IS NOT NULL AND bytes IS NOT NULL
        AND bytes = octet_length(text)
        AND bytes BETWEEN 1 AND 65536
        AND sha256 = encode(sha256(convert_to(text, 'UTF8')), 'hex')
      )
    )
  ),
  CONSTRAINT claude_app_prompt_a_restore_names_its_version CHECK (
    source IS NOT NULL
    AND (source = 'restored') = (restored_from IS NOT NULL)
  )
);

CREATE FUNCTION claude_app_prompt_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the app prompt''s versions are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER claude_app_prompt_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_app_prompt
  FOR EACH ROW EXECUTE FUNCTION claude_app_prompt_is_append_only();
CREATE TRIGGER claude_app_prompt_refuses_truncate
  BEFORE TRUNCATE ON claude_app_prompt
  FOR EACH STATEMENT EXECUTE FUNCTION claude_app_prompt_is_append_only();

-- **A turn records the digest of the app prompt it was sent with**: the
-- text in use at its send, the shipped text's digest where that was in use.
-- Turns written before this migration name none.
ALTER TABLE claude_turn
  ADD COLUMN app_prompt_sha256 TEXT CHECK (
    app_prompt_sha256 IS NULL OR app_prompt_sha256 ~ '^[0-9a-f]{64}$'
  );

-- **The audit's targets gain the app prompt**, the console's one text of
-- its kind, naming no row, as the Hugging Face account does (migration
-- `0024`).
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt'
    )
  ),
  ADD CONSTRAINT audit_an_app_prompt_target_names_no_row CHECK (
    target_kind IS NOT NULL AND (target_kind <> 'app_prompt' OR target_id IS NULL)
  );
