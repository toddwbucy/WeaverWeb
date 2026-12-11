-- **What became of a diagram Claude Code proposed, in words** (Spec 2.16
-- and 6.3; the operator's walk of 2026-12-10, item 8). Claude Code wrote a
-- proposed diagram twice and Weaver Web refused it both times for a wire's
-- label. The refusal went only to the server's log, so the board drew
-- nothing, the operator saw nothing, and Claude Code believed it had
-- proposed.
--
-- **One row for a turn whose run wrote the proposal file and whose file
-- was refused or kept with words**, written with the turn's end in the same
-- transaction (the follow's act), as `loop_proposal` is:
--
-- - `refused`: none of the file is kept, and `said` is why, in Weaver Web's
--   sentence: a file not of the shape, a file changed after the run listed
--   it, or one the service did not read back.
-- - `kept`: the proposal stands in `loop_proposal` for the same turn, and
--   `said` names what was left out of it, a label on a wire that is not a
--   way out (the Planner's answer of 2026-12-10). A proposal kept with
--   nothing left out has no row here.
--
-- The board, the turn's box and the next turn's note to Claude Code read
-- it. A turn ended before this migration has no row, and its proposal, if
-- any, is read as it was kept.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_proposal_said (
  turn_id TEXT PRIMARY KEY REFERENCES claude_turn (turn_id),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  outcome TEXT NOT NULL CHECK (outcome IS NOT NULL AND outcome IN ('refused', 'kept')),
  said TEXT NOT NULL CHECK (said IS NOT NULL AND octet_length(said) BETWEEN 1 AND 2048),
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY
);

CREATE INDEX loop_proposal_said_of_agent ON loop_proposal_said (agent_id, seq DESC);

-- **Never changed or removed**, as the proposals themselves.
CREATE TRIGGER loop_proposal_said_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_proposal_said
  FOR EACH ROW EXECUTE FUNCTION loop_proposal_is_append_only();

CREATE TRIGGER loop_proposal_said_refuses_truncate
  BEFORE TRUNCATE ON loop_proposal_said
  FOR EACH STATEMENT EXECUTE FUNCTION loop_proposal_is_append_only();
