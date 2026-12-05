-- **Claude Code's conversation, one per agent** (Spec 2.16, act of
-- 2026-12-05, child 5b).
--
-- An agent's conversation is opened at its first turn and never again: one
-- row per agent. **Its session is its own row**, since Claude Code's memory
-- of a session can be lost (weaver-claude's state folder wiped): the server
-- then opens the next session under the next ordinal, the conversation and
-- its transcript standing, and the latest ordinal is the session a turn
-- resumes.
--
-- **A turn is a `send` weaver-claude acknowledged with a run**, its row
-- written in the transaction that writes the send's `ok` outcome and its
-- `claude_run` row (`store::claude`), with the first record of the server's
-- follow beside it. The message is the send's own row's (`claude_ask`), not
-- copied here. **The server follows the turn** (`claude::follow`): it reads
-- the run's events from weaver-claude as they come and copies each here, and
-- at the run's end writes the turn's end and the follow's outcome together.
-- A turn whose run weaver-claude no longer holds (it restarted) ends `lost`,
-- its follow `failed`.
--
-- Every table is append-only, as the audit is (migration `0014`): a turn's
-- end is a row of its own, written once, and a lost session is a new
-- session's row. **Each CHECK is false, never unknown, on a missing value**,
-- 0014's rule.

CREATE TABLE claude_conversation (
  conversation_id TEXT PRIMARY KEY CHECK (
    conversation_id IS NOT NULL AND conversation_id ~ '^cv-[0-9a-f]{16}$'
  ),
  agent_id agent_id NOT NULL UNIQUE REFERENCES agent (agent_id),
  opened_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- **A conversation's sessions**, the first at its opening and one more for
-- each session Claude Code lost. The UUID is the server's, drawn from the
-- operating system's random source, and the one value of an ask that
-- enters Claude Code's command line (Spec 8.4).
CREATE TABLE claude_session (
  conversation_id TEXT NOT NULL REFERENCES claude_conversation (conversation_id),
  ordinal INTEGER NOT NULL CHECK (ordinal IS NOT NULL AND ordinal >= 1),
  session_id UUID NOT NULL UNIQUE,
  opened_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (conversation_id, ordinal)
);

-- **A turn**: its place in the conversation, the session it ran in, the
-- send and the run, its writer, the chip of the selection it rode with,
-- and the first record of the server's follow.
CREATE TABLE claude_turn (
  turn_id TEXT PRIMARY KEY CHECK (turn_id IS NOT NULL AND turn_id ~ '^ct-[0-9a-f]{16}$'),
  conversation_id TEXT NOT NULL,
  sequence INTEGER NOT NULL CHECK (sequence IS NOT NULL AND sequence >= 1),
  session_ordinal INTEGER NOT NULL,
  ask_id TEXT NOT NULL UNIQUE REFERENCES claude_ask (ask_id),
  run_id TEXT NOT NULL UNIQUE REFERENCES claude_run (run_id),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  chip TEXT CHECK (chip IS NULL OR octet_length(chip) BETWEEN 1 AND 256),
  -- The follow's first record, by its identity's shape alone, as
  -- `claude_ask.first_record` is.
  follow_record audit_id NOT NULL UNIQUE,
  started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (conversation_id, sequence),
  FOREIGN KEY (conversation_id, session_ordinal)
    REFERENCES claude_session (conversation_id, ordinal)
);

-- **A turn's events, as weaver-claude kept them**: one row per event,
-- under weaver-claude's own count, so a copy read twice lands once. The
-- event is a JSON object of at most 256 KiB as its line came (Spec 8.4);
-- its stored text is bounded at twice that, the JSON store's rendering
-- adding at most a space for each separator. `kind` is the event's `type`,
-- or empty where it names none.
CREATE TABLE claude_event (
  turn_id TEXT NOT NULL REFERENCES claude_turn (turn_id),
  sequence BIGINT NOT NULL CHECK (sequence IS NOT NULL AND sequence >= 0),
  kind TEXT NOT NULL CHECK (kind IS NOT NULL AND octet_length(kind) <= 64),
  body JSONB NOT NULL CHECK (
    body IS NOT NULL AND jsonb_typeof(body) = 'object'
    AND octet_length(body::text) <= 524288
  ),
  PRIMARY KEY (turn_id, sequence)
);

-- **A turn's end**, written once with the follow's outcome: the run's last
-- state as weaver-claude answered it, or `lost`; the events copied and the
-- count weaver-claude let go; and the files the run wrote or changed, as
-- its last answer listed them (`path`, `size`, `sha256`), a JSON array
-- bounded at 256 KiB, empty for a lost turn.
CREATE TABLE claude_turn_end (
  turn_id TEXT PRIMARY KEY REFERENCES claude_turn (turn_id),
  state TEXT NOT NULL CHECK (
    state IS NOT NULL AND state IN ('done', 'failed', 'cut', 'stopped', 'lost')
  ),
  events BIGINT NOT NULL CHECK (events IS NOT NULL AND events >= 0),
  dropped BIGINT NOT NULL CHECK (dropped IS NOT NULL AND dropped >= 0),
  files JSONB NOT NULL CHECK (
    files IS NOT NULL AND jsonb_typeof(files) = 'array'
    AND octet_length(files::text) <= 262144
  ),
  ended_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- **The test after a turn** (act of 2026-12-05, child 5d): where a turn's
-- run wrote a draft pair, `<name>.py` and `test_<name>.py` at the agent's
-- folder's root, the server asks weaver-wire-test to test it once the turn
-- has ended, its own audited act (`record`, the server its principal and
-- the turn its target), and writes the result here with the act's outcome:
-- `passed`, `failed` or `cut` as the runner answered, `refused` with its
-- word and message, or `unanswered` where the runner could not be reached.
-- The output kept is its tail, at most 64 KiB, beside the count of every
-- byte it wrote. The next turn carries the result in its context.
CREATE TABLE claude_turn_test (
  turn_id TEXT NOT NULL REFERENCES claude_turn (turn_id),
  draft TEXT NOT NULL CHECK (draft IS NOT NULL AND draft ~ '^[a-z][a-z0-9_]{0,63}$'),
  record audit_id NOT NULL UNIQUE,
  state TEXT NOT NULL CHECK (
    state IS NOT NULL AND state IN ('passed', 'failed', 'cut', 'refused', 'unanswered')
  ),
  exit INTEGER,
  millis BIGINT NOT NULL CHECK (millis IS NOT NULL AND millis >= 0),
  output TEXT NOT NULL CHECK (output IS NOT NULL AND octet_length(output) <= 65536),
  output_bytes BIGINT NOT NULL CHECK (output_bytes IS NOT NULL AND output_bytes >= 0),
  said TEXT NOT NULL CHECK (said IS NOT NULL AND octet_length(said) <= 4096),
  tested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (turn_id, draft)
);

CREATE FUNCTION claude_conversations_are_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'Claude Code''s conversations are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER claude_conversation_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_conversation
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_conversation_refuses_truncate
  BEFORE TRUNCATE ON claude_conversation
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_session_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_session
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_session_refuses_truncate
  BEFORE TRUNCATE ON claude_session
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_turn
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_refuses_truncate
  BEFORE TRUNCATE ON claude_turn
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_event_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_event
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_event_refuses_truncate
  BEFORE TRUNCATE ON claude_event
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_end_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_turn_end
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_end_refuses_truncate
  BEFORE TRUNCATE ON claude_turn_end
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_test_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON claude_turn_test
  FOR EACH ROW EXECUTE FUNCTION claude_conversations_are_append_only();
CREATE TRIGGER claude_turn_test_refuses_truncate
  BEFORE TRUNCATE ON claude_turn_test
  FOR EACH STATEMENT EXECUTE FUNCTION claude_conversations_are_append_only();

-- **The audit's targets gain the turn**, by its `ct-` identity, for the
-- server's follow of it (Spec 2.13, 2.16).
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn'
    )
  ),
  ADD CONSTRAINT audit_a_turn_target_names_its_turn CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'turn'
      OR (target_id IS NOT NULL AND target_id ~ '^ct-[0-9a-f]{16}$')
    )
  );
