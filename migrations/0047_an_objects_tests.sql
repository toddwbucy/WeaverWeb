-- **An object's tests, as the runner answered them** (Spec 6.3, the
-- checkpoint's act C2 of 2026-12-03).
--
-- One row per test of an object version that the console asked and
-- `weaver-wire-test` answered `tested`, written by
-- `src/store/loop_object.rs` alone and never changed or removed. A row
-- names the version by its `ob-` identity, the `test` ask that ran it by
-- its `ca-` identity (whose row and audit records name the person), the
-- runner's end, exit and time, the Python version the runner checked the
-- test's Python against, and the digests of the two files it ran.
--
-- **A row is written only where the files the runner ran are the
-- version's own**: the trigger checks the two digests against the
-- version's Python and test at the insert, so a test of other bytes, the
-- drafts folder changed since the save among them, records nothing. An
-- object whose current hashes have no row ending `passed` is not
-- assembled (Spec 6.3).
--
-- **A check at insert, not a key**, as `0045`'s: a key into `loop_object`
-- would make its TRUNCATE fail on the key before `0046`'s trigger refuses
-- it. A version is never changed or removed, so one found at the insert
-- stands.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_object_test (
  ask_id TEXT PRIMARY KEY CHECK (ask_id IS NOT NULL AND ask_id ~ '^ca-[0-9a-f]{16}$'),
  object_id TEXT NOT NULL CHECK (object_id IS NOT NULL AND object_id ~ '^ob-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  state TEXT NOT NULL CHECK (state IS NOT NULL AND state IN ('passed', 'failed', 'cut')),
  exit INTEGER,
  millis BIGINT NOT NULL CHECK (millis IS NOT NULL AND millis >= 0),
  -- The major and minor version, as `3.15`.
  python TEXT NOT NULL CHECK (python IS NOT NULL AND python ~ '^[0-9]+\.[0-9]+$'),
  python_sha256 TEXT NOT NULL CHECK (python_sha256 IS NOT NULL AND python_sha256 ~ '^[0-9a-f]{64}$'),
  test_sha256 TEXT NOT NULL CHECK (test_sha256 IS NOT NULL AND test_sha256 ~ '^[0-9a-f]{64}$'),
  tested_by TEXT NOT NULL REFERENCES person (person_id),
  tested_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  -- **A pass is exit 0, and only exit 0 is a pass**, as the runner
  -- answers it.
  CONSTRAINT loop_object_test_a_pass_is_exit_0 CHECK (
    state IS NOT NULL AND ((state = 'passed') = (exit IS NOT NULL AND exit = 0))
  )
);

CREATE INDEX loop_object_test_by_object ON loop_object_test (object_id, tested_at);

CREATE FUNCTION loop_object_test_names_the_versions_files() RETURNS trigger AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM loop_object
    WHERE object_id = NEW.object_id
      AND agent_id = NEW.agent_id
      AND python_sha256 = NEW.python_sha256
      AND test_sha256 = NEW.test_sha256
  ) THEN
    RAISE EXCEPTION 'a test names its version''s files: % of % has no Python and test with those digests',
      NEW.object_id, NEW.agent_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_object_test_names_the_versions_files
  BEFORE INSERT ON loop_object_test
  FOR EACH ROW EXECUTE FUNCTION loop_object_test_names_the_versions_files();

-- **A test's row is never changed or removed.**
CREATE FUNCTION loop_object_test_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'an object''s tests are append-only: % on loop_object_test is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_object_test_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_object_test
  FOR EACH ROW EXECUTE FUNCTION loop_object_test_is_append_only();

CREATE TRIGGER loop_object_test_refuses_truncate
  BEFORE TRUNCATE ON loop_object_test
  FOR EACH STATEMENT EXECUTE FUNCTION loop_object_test_is_append_only();
