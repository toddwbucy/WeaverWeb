-- **The loop's two lines, in the vocabulary and the roles, and an install's
-- record** (Spec 7.4, 2.13; the loop's carry, child 3): version 2 of
-- `weaver-admin-operator-contract` (section 8.9, WeaverAgent `d18e1ec2`)
-- adds two fixed root lines beside the eight, `install-loop` and
-- `read-loop`. The role vocabulary admits them, and, on the rule migration
-- `0016` set, the seeded roles carry them where an admin has not written
-- them since, mirroring the box's role split (`weaver-admin-Spec` section 2,
-- where an operator's rule adds its lines to an observer's): `read-loop` an
-- observer's and an operator's, as `show` is, and `install-loop` an
-- operator's alone.

-- The vocabulary, still refusing a missing verb by the containment itself
-- (`<@` is false, never unknown, where an element is NULL).
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop']::TEXT[]
);

-- **Each seeded role gains its line only where its verbs are still the
-- seed**, compared as a set, since `role set` keeps the order it was given:
-- a role an admin has written since is the admin's choice and is left as it
-- stands, to be widened, if at all, by `role set`. The version moves with
-- the verbs, so an edit read before this migration is refused as stale.
-- The `admin` role is untouched.
UPDATE role
SET verbs = ARRAY['show', 'read-loop']::TEXT[],
    version = version + 1
WHERE name = 'observer'
  AND verbs @> ARRAY['show']::TEXT[]
  AND verbs <@ ARRAY['show']::TEXT[];

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn']::TEXT[];

-- **What an install's first record does not hold stands here** (Spec 7.4,
-- 2.13): one row per `install_loop` a person asked, written after its first
-- record and before its frame, naming the saved version it installs, the
-- digest and the size. **Never the wire file's text**, which the console's
-- saved version already holds. The version is named by its identity's shape
-- alone until the Loop page's versions land on this stack (the loop's
-- carry, child 4), which keys it to them. A read is audited as `show` is,
-- by its first record and outcome alone.
--
-- Append-only, as the audit is (migration `0014`). **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule.
CREATE TABLE loop_install (
  -- The install's first record in the audit, by its identity's shape alone:
  -- a key into the audit would make its TRUNCATE fail on the key before its
  -- trigger refuses it, and the audit references no other table.
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  loop_id TEXT NOT NULL CHECK (loop_id IS NOT NULL AND loop_id ~ '^lp-[0-9a-f]{16}$'),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 262144),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION loop_install_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'an install''s record is append-only: % on loop_install is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_install_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_install
  FOR EACH ROW EXECUTE FUNCTION loop_install_is_append_only();

CREATE TRIGGER loop_install_refuses_truncate
  BEFORE TRUNCATE ON loop_install
  FOR EACH STATEMENT EXECUTE FUNCTION loop_install_is_append_only();
