-- **The prompt's three lines, in the vocabulary and the roles, and the
-- records beside a seed's and a named restore's first** (Spec 7.5, 2.13;
-- the prompt box, child 2): version 4 of `weaver-admin-operator-contract`
-- (section 8.12, WeaverAgent `b3ab595b`) adds three fixed root lines beside
-- the twelve, `seed`, `read-prompt` and `list-save-points`. The role
-- vocabulary admits them, and, on the rule migrations `0016` and `0041`
-- set, the seeded roles carry them where an admin has not written them
-- since, mirroring the contract's grants: an operator's rule grants all
-- three, and an observer's the two reads and never `seed`.

-- The vocabulary, still refusing a missing verb by the containment itself
-- (`<@` is false, never unknown, where an element is NULL).
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points']::TEXT[]
);

-- **Each seeded role gains its lines only where its verbs are still
-- `0041`'s seed**, compared as a set, since `role set` keeps the order it
-- was given: a role an admin has written since is the admin's choice and is
-- left as it stands, to be widened, if at all, by `role set`. The version
-- moves with the verbs, so an edit read before this migration is refused
-- as stale. The `admin` role is untouched.
UPDATE role
SET verbs = ARRAY['show', 'read-loop', 'read-prompt', 'list-save-points']::TEXT[],
    version = version + 1
WHERE name = 'observer'
  AND verbs @> ARRAY['show', 'read-loop']::TEXT[]
  AND verbs <@ ARRAY['show', 'read-loop']::TEXT[];

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop']::TEXT[];

-- **What a seed's first record does not hold stands here** (Spec 7.5,
-- 2.13): one row per `install_prompt` a person asked, written after its
-- first record and before its frame, naming the prompt's digest and its
-- length in bytes. **Never the prompt's text**, on the Planner's ruling of
-- 2026-12-05: the agent keeps the prompt, and the Loop page reads it back
-- from the agent. A seed is never more than 32,768 bytes as the agent
-- carries it, and its raw length never more than that.
--
-- Append-only, as the audit is (migration `0014`). **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule.
CREATE TABLE prompt_install (
  -- The seed's first record in the audit, by its identity's shape alone:
  -- a key into the audit would make its TRUNCATE fail on the key before its
  -- trigger refuses it, and the audit references no other table.
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 1 AND 32768),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- **What a named restore's first record does not hold stands here** (Spec
-- 7.5, 2.13): one row per `restore_named` a person asked, written after its
-- first record and before its frame, naming the save point asked for. The
-- first record's action is `restore`, the line it runs, as a plain
-- `restore`'s is; this row is what tells the two apart. A save point is a
-- published name or a 64-hex digest, 1 to 255 bytes with no control
-- character (Unicode's `Cc`).
CREATE TABLE restore_named (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  save_point TEXT NOT NULL CHECK (
    save_point IS NOT NULL
    AND octet_length(save_point) BETWEEN 1 AND 255
    AND save_point !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION prompt_record_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'a prompt box''s record is append-only: % on % is refused', TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER prompt_install_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON prompt_install
  FOR EACH ROW EXECUTE FUNCTION prompt_record_is_append_only();

CREATE TRIGGER prompt_install_refuses_truncate
  BEFORE TRUNCATE ON prompt_install
  FOR EACH STATEMENT EXECUTE FUNCTION prompt_record_is_append_only();

CREATE TRIGGER restore_named_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON restore_named
  FOR EACH ROW EXECUTE FUNCTION prompt_record_is_append_only();

CREATE TRIGGER restore_named_refuses_truncate
  BEFORE TRUNCATE ON restore_named
  FOR EACH STATEMENT EXECUTE FUNCTION prompt_record_is_append_only();
