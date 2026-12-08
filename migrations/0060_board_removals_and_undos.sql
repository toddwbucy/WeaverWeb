-- **A removal from the loop's drawing, and an undo** (Spec 6.3, the board
-- as the agent's business process, child 3, of 2026-12-08).
--
-- **A removal is a recorded act, never a deletion**: removing a step or a
-- wire appends a row naming it, who and when; the thing leaves the board
-- and stays in the history, and every board table still refuses a delete.
-- A restore is a row of the same shape. **The latest act per target rules**,
-- the last appended by `seq`, never by the clock. A step is named by its
-- name, as a place is (`0050`), so a removed step's later versions stay
-- removed until it is restored; a wire by its `bw-` identity (`0059`).
-- **A removed step with code keeps its code**: an object row is never
-- touched, and the page says its step was removed.
--
-- **An undo** appends the opposite of the person's own last act on the
-- agent that no undo has reversed, and one row here naming the act it
-- reversed and the row it wrote: a removal, a restore, a place or a drawn
-- card's version. A row an undo wrote is never itself the act a later undo
-- takes, so undoing again walks further back. Where the act's opposite
-- already stands (a wire someone else removed since), the undo writes
-- nothing and its row says so, so the walk still moves on.
--
-- **The audit holds both**: a removal or restore by its row's `br-`
-- identity, target kind `removal`; an undo by its row's `bu-` identity,
-- target kind `undo`, its action naming what it reversed and what it wrote.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_removal (
  removal_id TEXT PRIMARY KEY CHECK (removal_id IS NOT NULL AND removal_id ~ '^br-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  kind TEXT NOT NULL CHECK (kind IS NOT NULL AND kind IN ('step', 'wire')),
  target TEXT NOT NULL CHECK (
    target IS NOT NULL AND (
      (kind = 'step' AND target ~ '^[a-z][a-z0-9_]{0,63}$' AND target !~ '^test_'
        AND target <> 'on_turn')
      OR (kind = 'wire' AND target ~ '^bw-[0-9a-f]{16}$')
    )
  ),
  act TEXT NOT NULL CHECK (act IS NOT NULL AND act IN ('removed', 'restored')),
  acted_by TEXT NOT NULL REFERENCES person (person_id),
  acted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY
);

CREATE INDEX loop_removal_latest ON loop_removal (agent_id, kind, target, seq DESC);

CREATE TABLE loop_undo (
  undo_id TEXT PRIMARY KEY CHECK (undo_id IS NOT NULL AND undo_id ~ '^bu-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  -- **The act reversed**: a drawn card's version, a place, a wire, or a
  -- removal or restore, by its row's identity.
  undone_kind TEXT NOT NULL CHECK (
    undone_kind IS NOT NULL AND undone_kind IN ('sketch', 'place', 'wire', 'removal')
  ),
  undone_id TEXT NOT NULL CHECK (
    undone_id IS NOT NULL AND undone_id ~ '^(dr|bp|bw|br)-[0-9a-f]{16}$'
  ),
  -- **The row it wrote**, or none where the opposite already stood.
  wrote_kind TEXT CHECK (wrote_kind IS NULL OR wrote_kind IN ('sketch', 'place', 'removal')),
  wrote_id TEXT CHECK (wrote_id IS NULL OR wrote_id ~ '^(dr|bp|br)-[0-9a-f]{16}$'),
  undone_by TEXT NOT NULL REFERENCES person (person_id),
  undone_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY,
  CONSTRAINT loop_undo_wrote_both_or_neither CHECK (
    (wrote_kind IS NULL) = (wrote_id IS NULL)
  )
);

CREATE INDEX loop_undo_of_agent ON loop_undo (agent_id, undone_by, seq DESC);

-- **A removal and an undo are never changed or removed**: an update, a
-- delete and a truncate are refused, the last by a statement trigger.
CREATE FUNCTION loop_removal_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the board''s removals and undos are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_removal_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_removal
  FOR EACH ROW EXECUTE FUNCTION loop_removal_is_append_only();

CREATE TRIGGER loop_removal_refuses_truncate
  BEFORE TRUNCATE ON loop_removal
  FOR EACH STATEMENT EXECUTE FUNCTION loop_removal_is_append_only();

CREATE TRIGGER loop_undo_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_undo
  FOR EACH ROW EXECUTE FUNCTION loop_removal_is_append_only();

CREATE TRIGGER loop_undo_refuses_truncate
  BEFORE TRUNCATE ON loop_undo
  FOR EACH STATEMENT EXECUTE FUNCTION loop_removal_is_append_only();

-- **The audit's targets gain the removal and the undo**, each by its row's
-- identity. The list keeps every kind it held, `0059`'s `wire` among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo'
    )
  ),
  ADD CONSTRAINT audit_a_removal_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'removal'
      OR (target_id IS NOT NULL AND target_id ~ '^br-[0-9a-f]{16}$')
    )
  ),
  ADD CONSTRAINT audit_an_undo_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'undo'
      OR (target_id IS NOT NULL AND target_id ~ '^bu-[0-9a-f]{16}$')
    )
  );
