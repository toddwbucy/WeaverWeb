-- **Claude Code beside the console: its asks and its runs** (Spec 2.16, act
-- of 2026-11-30).
--
-- Every ask an admin sends to `weaver-claude` or `weaver-wire-test` is
-- audited through the audit's one writer, with the target kind `ask`
-- naming the ask's own identity (`ca-`). **What the audit's columns do not
-- hold stands here**, one row per ask, written in the identity transaction
-- that re-checks the admin's grant, after the ask's first record and
-- before the service is dialed (`src/store/claude.rs`): the ask's word,
-- its sizes, and for `send` the message text itself, at most 64 KiB, since
-- the operator asked that what is sent to Claude Code be recorded. **The
-- credential's value enters no row**: a `credential_set` keeps its kind
-- and its size alone. A run a `send` answered is a row of `claude_run`,
-- written with the ask's `ok` outcome.
--
-- Both tables are append-only, as the audit is (migration `0014`).
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE claude_ask (
  ask_id TEXT PRIMARY KEY CHECK (ask_id IS NOT NULL AND ask_id ~ '^ca-[0-9a-f]{16}$'),
  -- The ask's first record in the audit, by its identity's shape alone:
  -- a key into the audit would make its TRUNCATE fail on the key before
  -- its trigger refuses it, and the audit references no other table.
  first_record audit_id NOT NULL UNIQUE,
  person_id TEXT NOT NULL REFERENCES person (person_id),
  ask TEXT NOT NULL CHECK (
    ask IS NOT NULL AND ask IN (
      'send', 'run', 'read', 'missing', 'stop', 'credential_set', 'credential_check',
      'credential_clear', 'credential_status', 'test'
    )
  ),
  -- `send`: the message, whole, and the context's count and bytes.
  message TEXT CHECK (message IS NULL OR octet_length(message) <= 65536),
  context_items INTEGER CHECK (context_items IS NULL OR context_items >= 0),
  context_bytes INTEGER CHECK (context_bytes IS NULL OR context_bytes BETWEEN 0 AND 1048576),
  -- `run` and `stop`: the run asked of, as the ask carried it.
  run_id TEXT CHECK (run_id IS NULL OR octet_length(run_id) <= 64),
  -- `read`: the path asked for, relative to the drafts folder.
  path TEXT CHECK (path IS NULL OR octet_length(path) <= 4096),
  -- `test`: the draft's name.
  draft TEXT CHECK (draft IS NULL OR octet_length(draft) <= 64),
  -- `credential_set`: the kind and the value's size, never the value.
  credential_kind TEXT CHECK (
    credential_kind IS NULL OR credential_kind IN ('api_key', 'oauth_token')
  ),
  value_bytes INTEGER CHECK (value_bytes IS NULL OR value_bytes BETWEEN 0 AND 8192),
  -- The ask's line as written to the service, in bytes.
  line_bytes INTEGER NOT NULL CHECK (line_bytes IS NOT NULL AND line_bytes > 0),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT claude_ask_a_message_is_a_sends CHECK (
    ask IS NOT NULL AND ((ask = 'send') = (message IS NOT NULL))
  ),
  CONSTRAINT claude_ask_a_value_size_is_a_sets CHECK (
    ask IS NOT NULL AND ((ask = 'credential_set') = (value_bytes IS NOT NULL))
  )
);

-- **A run `weaver-claude` answered a `send` with**, by its `cr-` identity,
-- written with the ask's `ok` outcome.
CREATE TABLE claude_run (
  run_id TEXT PRIMARY KEY CHECK (run_id IS NOT NULL AND run_id ~ '^cr-[0-9a-f]{16}$'),
  ask_id TEXT NOT NULL UNIQUE REFERENCES claude_ask (ask_id),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  sent_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION claude_records_are_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'Claude Code''s asks and runs are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER claude_ask_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_ask
  FOR EACH ROW EXECUTE FUNCTION claude_records_are_append_only();
CREATE TRIGGER claude_ask_refuses_truncate
  BEFORE TRUNCATE ON claude_ask
  FOR EACH STATEMENT EXECUTE FUNCTION claude_records_are_append_only();
CREATE TRIGGER claude_run_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_run
  FOR EACH ROW EXECUTE FUNCTION claude_records_are_append_only();
CREATE TRIGGER claude_run_refuses_truncate
  BEFORE TRUNCATE ON claude_run
  FOR EACH STATEMENT EXECUTE FUNCTION claude_records_are_append_only();

-- **The audit's targets gain the ask**, by its `ca-` identity (Spec 2.13,
-- 2.16).
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask'
    )
  ),
  ADD CONSTRAINT audit_an_ask_target_names_its_ask CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'ask'
      OR (target_id IS NOT NULL AND target_id ~ '^ca-[0-9a-f]{16}$')
    )
  );
