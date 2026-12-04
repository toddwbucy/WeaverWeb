-- **A drawn card, before any Python exists** (Spec 6.3, act J3, child 1,
-- of 2026-12-04).
--
-- Drawing an object on the Loop page's board declares its card first: its
-- flow symbol, its two ends and its legs, each leg one ask and one return
-- with a verb, a noun and what it keeps. An object version needs its Python
-- and its test (`0046`), so a card drawn before them is a row of its own
-- here, one row per version, written by `src/store/loop_sketch.rs` alone
-- and never changed or removed. The board draws a drawn card dashed, with
-- no code yet, until an object of its name is saved.
--
-- **The card's grammar is `0046`'s**, the store module's: the same text an
-- object version's card holds, so the card a drawing declares is the card
-- the object takes. The schema holds what it can check without the
-- grammar: the bounds, and that the digest is the card's.
--
-- **No text enters an audit record**: a save is audited with the target
-- kind `sketch`, naming the version's `dr-` identity, its action naming the
-- card's name, its digest and its byte count.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_sketch (
  sketch_id TEXT PRIMARY KEY CHECK (sketch_id IS NOT NULL AND sketch_id ~ '^dr-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  -- **The name an object of it will bear**, by an object's own rule
  -- (`0046`): a lower-case letter, then lower-case letters, digits and `_`,
  -- at most 64, never `test_` first and never the loop's own entry. The
  -- store refuses a Python keyword too.
  name TEXT NOT NULL CHECK (
    name IS NOT NULL
    AND name ~ '^[a-z][a-z0-9_]{0,63}$'
    AND name !~ '^test_'
    AND name <> 'on_turn'
  ),
  -- Each name's versions count from 1, one more than its head at each save.
  version INTEGER NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  card TEXT NOT NULL CHECK (card IS NOT NULL AND octet_length(card) BETWEEN 1 AND 16384),
  card_sha256 TEXT NOT NULL,
  saved_by TEXT NOT NULL REFERENCES person (person_id),
  saved_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT loop_sketch_one_row_per_version UNIQUE (agent_id, name, version),
  -- **The digest is the card's own**, lowercase hex.
  CONSTRAINT loop_sketch_card_digest CHECK (
    card_sha256 IS NOT NULL
    AND card_sha256 = encode(sha256(convert_to(card, 'UTF8')), 'hex')
  )
);

-- **A version is never changed or removed**: an update, a delete and a
-- truncate are refused, the last by a statement trigger, which no row
-- trigger sees.
CREATE FUNCTION loop_sketch_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'an agent''s drawn cards are append-only: % on loop_sketch is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_sketch_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_sketch
  FOR EACH ROW EXECUTE FUNCTION loop_sketch_is_append_only();

CREATE TRIGGER loop_sketch_refuses_truncate
  BEFORE TRUNCATE ON loop_sketch
  FOR EACH STATEMENT EXECUTE FUNCTION loop_sketch_is_append_only();

-- **The audit's targets gain the drawn card**, by its version's `dr-`
-- identity, for its save. The list keeps every kind it held, `0046`'s
-- `object` among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch'
    )
  ),
  ADD CONSTRAINT audit_a_sketch_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'sketch'
      OR (target_id IS NOT NULL AND target_id ~ '^dr-[0-9a-f]{16}$')
    )
  );
