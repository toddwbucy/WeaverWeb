-- **An agent's loop objects, versioned** (Spec 6.3, the checkpoint's act
-- C1 of 2026-12-03).
--
-- An object is a line with its flow symbol, one piece of Python with one
-- test and one hash, which the assembler puts in order into the one loop
-- file the appliance runs. One row per version of an object, written by
-- `src/store/loop_object.rs` alone and never changed or removed.
--
-- **The card** is the object's declaration as one canonical text: its
-- symbol, its two ends and its legs, each leg its condition, verb, noun,
-- ask and keeps entry. Its grammar is the store module's, which writes it
-- from its parts and refuses a card that is not canonical. The schema
-- holds what it can check without the grammar: the bounds, and that each
-- digest is its own text's.
--
-- **The object's hash** covers the card, the Python and the test, through
-- their three digests, so a change to any leg's keeps entry, verb or noun
-- changes it, though the assembled file carries no keeps entry yet. The
-- prompt's digest is beside it and not in it: it says how the pair was
-- written, not what the object is.
--
-- **No text enters an audit record**: a save is audited with the target
-- kind `object`, naming the version's `ob-` identity, its action naming
-- the object's name, its hash and the two texts' byte counts.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_object (
  object_id TEXT PRIMARY KEY CHECK (object_id IS NOT NULL AND object_id ~ '^ob-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  -- **The object's name is its Python function's name and its draft's
  -- name**: a lower-case letter, then lower-case letters, digits and `_`,
  -- at most 64, the drafts' rule (Spec 2.16), never `test_` first and never
  -- the loop's own entry. The store refuses a Python keyword too.
  name TEXT NOT NULL CHECK (
    name IS NOT NULL
    AND name ~ '^[a-z][a-z0-9_]{0,63}$'
    AND name !~ '^test_'
    AND name <> 'on_turn'
  ),
  -- Each object's versions count from 1, one more than its head at each save.
  version INTEGER NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  card TEXT NOT NULL CHECK (card IS NOT NULL AND octet_length(card) BETWEEN 1 AND 16384),
  card_sha256 TEXT NOT NULL,
  -- The Python as stored, each CRLF stored as LF; at most the wire file's
  -- 256 KiB, since it goes into one.
  python TEXT NOT NULL CHECK (
    python IS NOT NULL AND octet_length(python) BETWEEN 1 AND 262144
  ),
  python_sha256 TEXT NOT NULL,
  -- The test as stored; at most a draft file's 1 MiB (Spec 2.16).
  test TEXT NOT NULL CHECK (
    test IS NOT NULL AND octet_length(test) BETWEEN 1 AND 1048576
  ),
  test_sha256 TEXT NOT NULL,
  -- **The digest of the fixed prompt the coding model ran under** when it
  -- wrote the pair (the Planner's addendum of 2026-12-03), none where no
  -- coding model's prompt is known.
  prompt_sha256 TEXT CHECK (prompt_sha256 IS NULL OR prompt_sha256 ~ '^[0-9a-f]{64}$'),
  sha256 TEXT NOT NULL,
  saved_by TEXT NOT NULL REFERENCES person (person_id),
  saved_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT loop_object_one_row_per_version UNIQUE (agent_id, name, version),
  -- **Each digest is its own text's**, lowercase hex, so no row names a
  -- digest its text does not have. Named, so a refusal says which.
  CONSTRAINT loop_object_card_digest CHECK (
    card_sha256 IS NOT NULL
    AND card_sha256 = encode(sha256(convert_to(card, 'UTF8')), 'hex')
  ),
  CONSTRAINT loop_object_python_digest CHECK (
    python_sha256 IS NOT NULL
    AND python_sha256 = encode(sha256(convert_to(python, 'UTF8')), 'hex')
  ),
  CONSTRAINT loop_object_test_digest CHECK (
    test_sha256 IS NOT NULL
    AND test_sha256 = encode(sha256(convert_to(test, 'UTF8')), 'hex')
  ),
  -- **The object's hash**: the digest of the three digests, each followed
  -- by a line feed, card, Python, test, in that order.
  CONSTRAINT loop_object_hash_is_its_parts CHECK (
    sha256 IS NOT NULL
    AND sha256 = encode(sha256(convert_to(
      card_sha256 || E'\n' || python_sha256 || E'\n' || test_sha256 || E'\n', 'UTF8'
    )), 'hex')
  )
);

-- **A version is never changed or removed** (Spec 6.3): an update, a
-- delete and a truncate are refused, the last by a statement trigger, which
-- no row trigger sees.
CREATE FUNCTION loop_object_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'an agent''s loop objects are append-only: % on loop_object is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_object_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_object
  FOR EACH ROW EXECUTE FUNCTION loop_object_is_append_only();

CREATE TRIGGER loop_object_refuses_truncate
  BEFORE TRUNCATE ON loop_object
  FOR EACH STATEMENT EXECUTE FUNCTION loop_object_is_append_only();

-- **The audit's targets gain the object**, by its version's `ob-`
-- identity, for its save (Spec 2.13, 6.3). The list keeps every kind it
-- held, `0042`'s `loop` among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object'
    )
  ),
  ADD CONSTRAINT audit_an_object_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'object'
      OR (target_id IS NOT NULL AND target_id ~ '^ob-[0-9a-f]{16}$')
    )
  );
