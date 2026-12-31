-- **"Pack traces older than"** (Spec 7.13): a person's time for one agent, in
-- whole days, one the shortest. No row means that nobody set it, and nothing
-- is packed then, as where the days are none, which a person set back to off.
-- `version` moves with each change, which names its author, its time and the
-- audit's first record of it.
CREATE TABLE trace.retention (
  agent_id agent_id PRIMARY KEY CHECK (agent_id IS NOT NULL) REFERENCES agent (agent_id),
  days INTEGER CHECK (days IS NULL OR days BETWEEN 1 AND 36500),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  set_by person_id NOT NULL REFERENCES person (person_id),
  set_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  set_record audit_id NOT NULL
);

-- The catalog keeps its rows (migration 0080).
CREATE TRIGGER retention_refuses_delete
  BEFORE DELETE ON trace.retention
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER retention_refuses_truncate
  BEFORE TRUNCATE ON trace.retention
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
