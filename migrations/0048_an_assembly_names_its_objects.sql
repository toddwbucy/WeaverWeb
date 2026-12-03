-- **An assembly names its objects** (Spec 6.3, the checkpoint's act C3
-- of 2026-12-03).
--
-- An assembled loop file is the agent's next saved version (`0042`'s
-- `agent_loop`), and this is its record: one row per assembled version,
-- naming that version, the file's sha256 and every object version that
-- made it, in the order the file calls them. Written by
-- `src/store/loop_assembly.rs` alone, in the transaction that saves the
-- version, and never changed or removed. A version saved as text has no
-- row here.
--
-- **The row is checked against what it names at its insert**: the version
-- is the agent's own with that digest, and every object version is the
-- agent's own with a test recorded as passed against its Python and its
-- test (`0047`), so an assembly of an object never passed is refused with
-- its save. An object version named twice is refused: the file calls each
-- function once.
--
-- **A check at insert, not a key**, as `0045`'s and `0047`'s: a key into
-- `agent_loop` or `loop_object` would make their TRUNCATE fail on the key
-- before their own triggers refuse it. A version is never changed or
-- removed, so one found at the insert stands.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_assembly (
  loop_id TEXT PRIMARY KEY CHECK (loop_id IS NOT NULL AND loop_id ~ '^lp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  -- In the order the file calls them, from 1 to 64.
  objects TEXT[] NOT NULL CHECK (
    objects IS NOT NULL
    AND cardinality(objects) BETWEEN 1 AND 64
    AND array_ndims(objects) = 1
    AND array_position(objects, NULL) IS NULL
  ),
  assembled_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION loop_assembly_names_what_made_it() RETURNS trigger AS $$
DECLARE
  object TEXT;
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM agent_loop
    WHERE loop_id = NEW.loop_id AND agent_id = NEW.agent_id AND sha256 = NEW.sha256
  ) THEN
    RAISE EXCEPTION 'an assembly names its version: % is no version of % with that digest',
      NEW.loop_id, NEW.agent_id;
  END IF;
  IF (SELECT count(DISTINCT o) FROM unnest(NEW.objects) AS o) <> cardinality(NEW.objects) THEN
    RAISE EXCEPTION 'an assembly calls each object once: % names one twice', NEW.loop_id;
  END IF;
  FOREACH object IN ARRAY NEW.objects LOOP
    IF object !~ '^ob-[0-9a-f]{16}$' OR NOT EXISTS (
      SELECT 1 FROM loop_object o
      JOIN loop_object_test t
        ON t.object_id = o.object_id
       AND t.python_sha256 = o.python_sha256
       AND t.test_sha256 = o.test_sha256
       AND t.state = 'passed'
      WHERE o.object_id = object AND o.agent_id = NEW.agent_id
    ) THEN
      RAISE EXCEPTION 'an assembly names passed objects: % is no object of % with a passed test',
        object, NEW.agent_id;
    END IF;
  END LOOP;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_assembly_names_what_made_it
  BEFORE INSERT ON loop_assembly
  FOR EACH ROW EXECUTE FUNCTION loop_assembly_names_what_made_it();

-- **An assembly's row is never changed or removed.**
CREATE FUNCTION loop_assembly_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'assemblies are append-only: % on loop_assembly is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_assembly_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_assembly
  FOR EACH ROW EXECUTE FUNCTION loop_assembly_is_append_only();

CREATE TRIGGER loop_assembly_refuses_truncate
  BEFORE TRUNCATE ON loop_assembly
  FOR EACH STATEMENT EXECUTE FUNCTION loop_assembly_is_append_only();
