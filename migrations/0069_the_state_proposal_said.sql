-- **What became of Claude Code's `proposed-state.json`, in words** (Spec
-- 6.4, Prepare state child 4). Claude Code writes the agent's state drafts
-- as it writes a proposal: the file names entries, the head version each
-- was read at and a value, and the server reads it back at the turn's end.
-- A value made over the head lands as the entry's next draft, and one made
-- over another head is held for the person (`state_held`, migration
-- `0068`). What lands nothing has to be said on the page and in the next
-- turn's facts, and the file is gone by then, so it is kept here.
--
-- **One row for each turn whose run wrote the file**, written with the
-- turn's end in the same transaction (the follow's act), as `state_draft`
-- and `state_held` are, so the newest row is what became of the agent's
-- last file:
--
-- - `refused`: none of the file was taken, and `said` is why, in Weaver
--   Web's sentence: a file not of its shape, one changed after the run
--   listed it, or one the service did not read back.
-- - `read`: the file was read, and `said` names each item that landed
--   nothing and why: a value the write grammar refuses, an entry not live,
--   or a value not of its entry's shape.
-- - `landed`: every item landed or was held, and `said` says so.
--
-- The items that landed or were held stand in `state_draft` and
-- `state_held`. `said` is Weaver Web's sentences alone, never a value. A
-- turn ended before this migration has no row. The table is new, so no
-- stored row is read under a new rule.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE state_proposal_said (
  turn_id TEXT PRIMARY KEY REFERENCES claude_turn (turn_id),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  outcome TEXT NOT NULL CHECK (outcome IS NOT NULL AND outcome IN ('refused', 'read', 'landed')),
  said TEXT NOT NULL CHECK (said IS NOT NULL AND octet_length(said) BETWEEN 1 AND 4096),
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY
);

CREATE INDEX state_proposal_said_of_agent ON state_proposal_said (agent_id, seq DESC);

-- **Never changed or removed**, as the prepared state's other tables.
CREATE TRIGGER state_proposal_said_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_proposal_said
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();

CREATE TRIGGER state_proposal_said_refuses_truncate
  BEFORE TRUNCATE ON state_proposal_said
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
