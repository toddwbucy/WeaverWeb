-- **The board's wires take the fixed pieces' ends and a number each**
-- (Spec 6.3, the board as the harness, child 3, of 2026-12-08).
--
-- **The ends widen** (the operator's walk 3 of 2026-12-08): besides a step's
-- name, `turn-in` (from) and `turn-ends` (to) of `0059`, a wire's from-end
-- may be `tee` or `state`, and its to-end `spu.decoder` or `state`: a call
-- runs from a step to the decoder's port, a write from a step to state, a
-- read from state to a step, and the tee's one wire to state. The pairs a
-- kind admits are `src/store/loop_diagram.rs`'s to check, as the pass's
-- two ends are. This changes the two end checks of `loop_wire` and no row:
-- every row `0059` admitted is admitted still.
--
-- **Every wire has a number** (the operator's walk of 2026-12-08: "you may
-- have several different connections coming back into a decoder path
-- depending on what the step is"), the agent's highest plus one, written
-- in the wire's own transaction under a per-agent drawing lock, so two
-- wires added at once never take one number. It is kept in a table of its
-- own, since `loop_wire` refuses every update and could not be numbered in
-- place. A number never changes and is never reused: a removed wire keeps
-- its number, undrawn, and an undo of the removal brings it back with it.
-- **A changed end is a removal and a new wire**, with a new number, which
-- names the number it replaced.
--
-- **Each wire saved before this migration is numbered** in the order of
-- `seq` within its agent, removed ones included.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

ALTER TABLE loop_wire DROP CONSTRAINT loop_wire_from_end_check;
ALTER TABLE loop_wire DROP CONSTRAINT loop_wire_to_end_check;
ALTER TABLE loop_wire
  ADD CONSTRAINT loop_wire_from_end_check CHECK (
    from_end IS NOT NULL AND (
      from_end IN ('turn-in', 'tee', 'state')
      OR (from_end ~ '^[a-z][a-z0-9_]{0,63}$' AND from_end !~ '^test_' AND from_end <> 'on_turn')
    )
  ),
  ADD CONSTRAINT loop_wire_to_end_check CHECK (
    to_end IS NOT NULL AND (
      to_end IN ('turn-ends', 'spu.decoder', 'state')
      OR (to_end ~ '^[a-z][a-z0-9_]{0,63}$' AND to_end !~ '^test_' AND to_end <> 'on_turn')
    )
  );

CREATE TABLE loop_wire_number (
  wire_id TEXT PRIMARY KEY CHECK (wire_id IS NOT NULL AND wire_id ~ '^bw-[0-9a-f]{16}$')
    REFERENCES loop_wire (wire_id),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  number INTEGER NOT NULL CHECK (number IS NOT NULL AND number > 0),
  -- **The number a changed end replaced**, a wire of the same agent
  -- numbered before it, or none.
  replaced INTEGER CHECK (replaced IS NULL OR (number IS NOT NULL AND replaced < number)),
  CONSTRAINT loop_wire_number_once_per_agent UNIQUE (agent_id, number),
  CONSTRAINT loop_wire_number_one_per_wire UNIQUE (agent_id, wire_id),
  CONSTRAINT loop_wire_number_replaced_is_the_agents
    FOREIGN KEY (agent_id, replaced) REFERENCES loop_wire_number (agent_id, number)
);

-- **The numbers already drawn**, by `seq` within each agent, removed wires
-- included, none replacing another.
INSERT INTO loop_wire_number (wire_id, agent_id, number)
SELECT wire_id, agent_id, row_number() OVER (PARTITION BY agent_id ORDER BY seq)
FROM loop_wire;

-- **A number is never changed or removed**: an update, a delete and a
-- truncate are refused, the last by a statement trigger, which no row
-- trigger sees.
CREATE FUNCTION loop_wire_number_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the board''s wire numbers are append-only: % on loop_wire_number is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_wire_number_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_wire_number
  FOR EACH ROW EXECUTE FUNCTION loop_wire_number_is_append_only();

CREATE TRIGGER loop_wire_number_refuses_truncate
  BEFORE TRUNCATE ON loop_wire_number
  FOR EACH STATEMENT EXECUTE FUNCTION loop_wire_number_is_append_only();
