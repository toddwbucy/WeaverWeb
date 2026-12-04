-- **Where an object stands on the Loop page's board** (Spec 6.3, act J3,
-- child 2, of 2026-12-04).
--
-- The board is laid out by the server from the objects alone (act J2); a
-- person holding `operator` may move an object or a drawn card to a place
-- of their own, and the server's layout then takes that place over its
-- fixed one. One row per move, written by `src/store/loop_place.rs` alone
-- and never changed or removed; the board reads each name's latest row.
--
-- **The latest is the last appended**: each row takes the next `seq` of
-- the table's identity, and the board reads the highest of a name's rows,
-- so a step of the clock back between two moves never brings an earlier
-- one back; `placed_at` is the record's time alone.
--
-- **A place is keyed by the name**, not a version: an object's versions,
-- and the drawn card an object of its name follows, stand where the name
-- was placed. Its coordinates are the centre of the item's symbol in the
-- board's own units, each from 0 to 8000.
--
-- **The audit holds the move**: a move is audited with the target kind
-- `place`, naming the row's `bp-` identity, its action naming the name and
-- the coordinates.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_place (
  place_id TEXT PRIMARY KEY CHECK (place_id IS NOT NULL AND place_id ~ '^bp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  -- An object's name, by its rule (`0046`).
  name TEXT NOT NULL CHECK (
    name IS NOT NULL
    AND name ~ '^[a-z][a-z0-9_]{0,63}$'
    AND name !~ '^test_'
    AND name <> 'on_turn'
  ),
  x INTEGER NOT NULL CHECK (x IS NOT NULL AND x BETWEEN 0 AND 8000),
  y INTEGER NOT NULL CHECK (y IS NOT NULL AND y BETWEEN 0 AND 8000),
  placed_by TEXT NOT NULL REFERENCES person (person_id),
  placed_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY
);

CREATE INDEX loop_place_latest ON loop_place (agent_id, name, seq DESC);

-- **A move is never changed or removed**: an update, a delete and a
-- truncate are refused, the last by a statement trigger, which no row
-- trigger sees.
CREATE FUNCTION loop_place_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the board''s places are append-only: % on loop_place is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_place_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_place
  FOR EACH ROW EXECUTE FUNCTION loop_place_is_append_only();

CREATE TRIGGER loop_place_refuses_truncate
  BEFORE TRUNCATE ON loop_place
  FOR EACH STATEMENT EXECUTE FUNCTION loop_place_is_append_only();

-- **The audit's targets gain the place**, by its row's `bp-` identity. The
-- list keeps every kind it held, `0049`'s `sketch` among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place'
    )
  ),
  ADD CONSTRAINT audit_a_place_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'place'
      OR (target_id IS NOT NULL AND target_id ~ '^bp-[0-9a-f]{16}$')
    )
  );
