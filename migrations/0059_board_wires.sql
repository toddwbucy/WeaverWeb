-- **A wire between two ends of the loop's drawing** (Spec 6.3, the board as
-- the agent's business process, child 3, of 2026-12-08).
--
-- The operator draws the loop as steps and wires. A drawn card's own ends
-- stay as written; a wire is a record of its own, so a decision may have two
-- ways out, each labelled. One row per wire added, written by
-- `src/store/loop_diagram.rs` alone and never changed or removed. A wire
-- has no versions: a change is its removal (`0060`) and a new wire.
--
-- **An end** is a step's name, by an object's rule (`0046`), or one of the
-- two ends of a pass: `turn-in`, where a pass starts, which only a wire's
-- from-end names, and `turn-ends`, where it ends, which only a to-end
-- names. Neither fits a name's rule, so neither is ever a step's name.
--
-- **The latest is the last appended**: each row takes the next `seq` of the
-- table's identity, never the clock; `saved_at` is the record's time alone.
--
-- **The audit holds the wire**: an addition is audited with the target kind
-- `wire`, naming the row's `bw-` identity, its action naming its ends.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_wire (
  wire_id TEXT PRIMARY KEY CHECK (wire_id IS NOT NULL AND wire_id ~ '^bw-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  from_end TEXT NOT NULL CHECK (
    from_end IS NOT NULL AND (
      from_end = 'turn-in'
      OR (from_end ~ '^[a-z][a-z0-9_]{0,63}$' AND from_end !~ '^test_' AND from_end <> 'on_turn')
    )
  ),
  to_end TEXT NOT NULL CHECK (
    to_end IS NOT NULL AND (
      to_end = 'turn-ends'
      OR (to_end ~ '^[a-z][a-z0-9_]{0,63}$' AND to_end !~ '^test_' AND to_end <> 'on_turn')
    )
  ),
  -- **A way out's label**, a decision's "yes" or "no": a letter or digit
  -- first, then letters, digits, spaces, `_` and `-`, at most 32; or none.
  label TEXT CHECK (label IS NULL OR label ~ '^[A-Za-z0-9][A-Za-z0-9 _-]{0,31}$'),
  saved_by TEXT NOT NULL REFERENCES person (person_id),
  saved_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY,
  CONSTRAINT loop_wire_joins_two_ends CHECK (from_end IS NOT NULL AND from_end <> to_end)
);

CREATE INDEX loop_wire_of_agent ON loop_wire (agent_id, seq);

-- **A wire is never changed or removed**: an update, a delete and a
-- truncate are refused, the last by a statement trigger, which no row
-- trigger sees. Its removal is a row of `0060`.
CREATE FUNCTION loop_wire_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the board''s wires are append-only: % on loop_wire is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_wire_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_wire
  FOR EACH ROW EXECUTE FUNCTION loop_wire_is_append_only();

CREATE TRIGGER loop_wire_refuses_truncate
  BEFORE TRUNCATE ON loop_wire
  FOR EACH STATEMENT EXECUTE FUNCTION loop_wire_is_append_only();

-- **The audit's targets gain the wire**, by its row's `bw-` identity. The
-- list keeps every kind it held, `0054`'s `claude_mode` among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire'
    )
  ),
  ADD CONSTRAINT audit_a_wire_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'wire'
      OR (target_id IS NOT NULL AND target_id ~ '^bw-[0-9a-f]{16}$')
    )
  );
