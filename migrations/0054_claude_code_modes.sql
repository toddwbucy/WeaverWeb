-- **Claude Code's two modes** (Spec 2.16; the operator's decisions of
-- 2026-12-05, `brief-2026-12-05-claude-code-development-mode.md`): app, the
-- application an operator gets, and development, this deployment's. An
-- admin switches between them on IAM's Claude Code page, and
-- `weaver-claude`'s config admits which may run (its `modes`, app alone
-- where absent).
--
-- **The switch's versions**: one append-only row per admin's write, after
-- its first record in the audit. The newest is in use; with none, app.
-- Append-only, as the audit is (migration `0014`). **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule.
CREATE TABLE claude_mode (
  version BIGINT PRIMARY KEY CHECK (version IS NOT NULL AND version >= 1),
  mode TEXT NOT NULL CHECK (mode IS NOT NULL AND mode IN ('app', 'development')),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  set_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION claude_mode_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'Claude Code''s mode switches are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER claude_mode_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_mode
  FOR EACH ROW EXECUTE FUNCTION claude_mode_is_append_only();
CREATE TRIGGER claude_mode_refuses_truncate
  BEFORE TRUNCATE ON claude_mode
  FOR EACH STATEMENT EXECUTE FUNCTION claude_mode_is_append_only();

-- **Each mode has its own app prompt**, versioned on its own: the versions
-- `0053` made are the app mode's, a version is numbered within its mode,
-- and a restore names a version of its own mode. The way back to the
-- shipped text means the shipped text of its own mode.
ALTER TABLE claude_app_prompt
  ADD COLUMN mode TEXT NOT NULL DEFAULT 'app'
    CHECK (mode IS NOT NULL AND mode IN ('app', 'development'));
ALTER TABLE claude_app_prompt DROP CONSTRAINT claude_app_prompt_restored_from_fkey;
ALTER TABLE claude_app_prompt DROP CONSTRAINT claude_app_prompt_pkey;
ALTER TABLE claude_app_prompt ADD PRIMARY KEY (mode, version);
ALTER TABLE claude_app_prompt
  ADD CONSTRAINT claude_app_prompt_a_restore_is_of_its_mode
  FOREIGN KEY (mode, restored_from) REFERENCES claude_app_prompt (mode, version);
ALTER TABLE claude_app_prompt ALTER COLUMN mode DROP DEFAULT;

-- **A turn records the mode it ran in**, so the next send knows to begin a
-- fresh session where the switch has moved since, and the record says
-- what Claude Code was. Turns written before this migration name none and
-- read as app, the only mode the console could choose then.
ALTER TABLE claude_turn
  ADD COLUMN mode TEXT CHECK (mode IS NULL OR mode IN ('app', 'development'));

-- **The audit's targets gain the switch**, the console's one setting of
-- its kind, naming no row, as the app prompt does (migration `0053`).
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode'
    )
  ),
  ADD CONSTRAINT audit_a_claude_mode_target_names_no_row CHECK (
    target_kind IS NOT NULL AND (target_kind <> 'claude_mode' OR target_id IS NULL)
  );
