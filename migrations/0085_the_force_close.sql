-- **An admin's force-close of an agent's hooks folder** (Spec 2.17; the
-- operator's pick of 2026-12-24). Where the switch back to the column refuses
-- because the agent's folder is past the check's bounds (`unreadable`) or
-- holds a link (`not_a_file`), an admin closes the folder to the operator's
-- account at its top alone, and the column does not take it. One append-only
-- row per force-close, after its first record in the audit: the `hooks`
-- version of `agent_path` it closed, the word the check refused with, and the
-- admin. **The mark holds while that version is the agent's newest**: a later
-- switch to `column` that passes writes the next version, and the mark ends
-- with no row changed. Agents stored before this migration have none, so each
-- reads unmarked, as before. **Each CHECK is false, never unknown, on a
-- missing value**, 0014's rule.
CREATE TABLE agent_path_closed (
  agent_id TEXT NOT NULL,
  path_version BIGINT NOT NULL CHECK (path_version IS NOT NULL AND path_version >= 1),
  reason TEXT NOT NULL
    CHECK (reason IS NOT NULL AND reason IN ('unreadable', 'not_a_file')),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  closed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (agent_id, path_version),
  FOREIGN KEY (agent_id, path_version) REFERENCES agent_path (agent_id, version)
);

-- **A force-close names a version the hooks held**: the column's own
-- version is never closed this way, since the switch is its way.
CREATE FUNCTION agent_path_closed_names_the_hooks() RETURNS trigger AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM agent_path
    WHERE agent_id = NEW.agent_id AND version = NEW.path_version AND path = 'hooks'
  ) THEN
    RAISE EXCEPTION 'a force-close names a hooks version: version % of % is not one',
      NEW.path_version, NEW.agent_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER agent_path_closed_names_the_hooks
  BEFORE INSERT ON agent_path_closed
  FOR EACH ROW EXECUTE FUNCTION agent_path_closed_names_the_hooks();

-- **The row is never changed or removed**, as every hooks row (0083).
CREATE TRIGGER agent_path_closed_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON agent_path_closed
  FOR EACH ROW EXECUTE FUNCTION hooks_rows_are_append_only();
CREATE TRIGGER agent_path_closed_refuses_truncate
  BEFORE TRUNCATE ON agent_path_closed
  FOR EACH STATEMENT EXECUTE FUNCTION hooks_rows_are_append_only();
