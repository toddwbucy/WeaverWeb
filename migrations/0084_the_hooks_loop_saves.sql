-- **A loop version saved through the hooks' door names its session and turn**
-- (Spec 2.17): one row per version `save_loop` saved, inserted in the save's
-- own transaction, so a version and its row land together or not at all.
-- The person is the peer's uid's, the server's own reading; the session and
-- the turn are Claude Code's claims, kept as claims: the session as it named
-- itself, and the turn as one more than the `turn_ended` asks the audit holds
-- from that session on that agent. `path` is the file of the agent's folder
-- the server read the text from, by which the loop editor names who last
-- wrote it. **Each CHECK is false, never unknown, on a missing value**,
-- 0014's rule.
CREATE TABLE hooks_loop_save (
  loop_id TEXT PRIMARY KEY CHECK (loop_id IS NOT NULL AND loop_id ~ '^lp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  claimed_session TEXT NOT NULL
    CHECK (claimed_session IS NOT NULL AND length(claimed_session) BETWEEN 1 AND 128),
  turn INTEGER NOT NULL CHECK (turn IS NOT NULL AND turn >= 1),
  path TEXT NOT NULL CHECK (path IS NOT NULL AND length(path) BETWEEN 1 AND 4096),
  first_record audit_id NOT NULL UNIQUE
);
CREATE INDEX hooks_loop_save_by_agent ON hooks_loop_save (agent_id);

-- **The row names its version as saved**: the agent's own, saved by the
-- same person, so no row credits the hooks with a version a person saved
-- in the loop editor or another agent's version. It is checked here and
-- not by a foreign key, as 0048 checks an assembly's, so `agent_loop`'s
-- own refusal of a TRUNCATE is the one met.
CREATE FUNCTION hooks_loop_save_names_its_version() RETURNS trigger AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM agent_loop
    WHERE loop_id = NEW.loop_id AND agent_id = NEW.agent_id AND saved_by = NEW.person_id
  ) THEN
    RAISE EXCEPTION 'a hooks save names its version: % is no version of % saved by %',
      NEW.loop_id, NEW.agent_id, NEW.person_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER hooks_loop_save_names_its_version
  BEFORE INSERT ON hooks_loop_save
  FOR EACH ROW EXECUTE FUNCTION hooks_loop_save_names_its_version();

-- **The row is never changed or removed**, as every hooks row (0083).
CREATE TRIGGER hooks_loop_save_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON hooks_loop_save
  FOR EACH ROW EXECUTE FUNCTION hooks_rows_are_append_only();
CREATE TRIGGER hooks_loop_save_refuses_truncate
  BEFORE TRUNCATE ON hooks_loop_save
  FOR EACH STATEMENT EXECUTE FUNCTION hooks_rows_are_append_only();
