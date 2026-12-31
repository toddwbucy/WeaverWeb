-- **The server's own work at the packs** (Spec 7.13): when a pack's whole
-- SHA-256 was last read, and that the mark of a pack that was not made goes
-- too, since its agent may have put it and the answer was lost.
--
-- **What it does to stored rows.** Each new CHECK refuses nothing that 0096's
-- took, and no row holds a time in the new column. It is false, never
-- unknown, on a missing value, 0014's rule.
ALTER TABLE trace.pack
  ADD COLUMN checked_at TIMESTAMPTZ,
  ADD CONSTRAINT pack_only_a_sealed_one_is_checked CHECK (
    checked_at IS NULL OR sealed_at IS NOT NULL
  ),
  DROP CONSTRAINT pack_its_mark_goes_last,
  ADD CONSTRAINT pack_its_mark_goes_last CHECK (
    mark_off_at IS NULL OR deleted_at IS NOT NULL OR state = 'not_made'
  );

-- 0096's rule, but that the row of a pack that was not made takes the time its
-- mark went, once, and nothing else.
CREATE OR REPLACE FUNCTION trace_pack_goes_one_way() RETURNS trigger AS $$
BEGIN
  IF (NEW.pack_id, NEW.agent_id, NEW.count, NEW.seal, NEW.before_pack, NEW.record, NEW.began_at)
    IS DISTINCT FROM
    (OLD.pack_id, OLD.agent_id, OLD.count, OLD.seal, OLD.before_pack, OLD.record, OLD.began_at)
  THEN
    RAISE EXCEPTION 'a pack keeps what it was begun with';
  END IF;
  IF OLD.sealed_at IS NOT NULL AND (NEW.bytes, NEW.sha256, NEW.sealed_at)
    IS DISTINCT FROM (OLD.bytes, OLD.sha256, OLD.sealed_at) THEN
    RAISE EXCEPTION 'a pack keeps its seal';
  END IF;
  IF OLD.deleting_at IS NOT NULL AND (NEW.deleted_by, NEW.deleting_at, NEW.deleted_record)
    IS DISTINCT FROM (OLD.deleted_by, OLD.deleting_at, OLD.deleted_record) THEN
    RAISE EXCEPTION 'a pack''s deletion is never undone or changed';
  END IF;
  IF OLD.mark_off_at IS NOT NULL AND NEW.mark_off_at IS DISTINCT FROM OLD.mark_off_at THEN
    RAISE EXCEPTION 'a mark goes once';
  END IF;
  IF OLD.state = 'not_made' THEN
    OLD.mark_off_at := NEW.mark_off_at;
    IF NEW IS DISTINCT FROM OLD THEN
      RAISE EXCEPTION 'a pack that was not made stays so';
    END IF;
    RETURN NEW;
  END IF;
  IF (NEW.state = 'making' AND OLD.state <> 'making')
    OR (OLD.state = 'making' AND NEW.state = 'missing')
    OR (NEW.state = 'deleting' AND OLD.state NOT IN ('sealed', 'missing', 'deleting'))
    OR (NEW.state = 'deleted' AND OLD.state NOT IN ('deleting', 'deleted'))
    OR (OLD.state = 'deleting' AND NEW.state NOT IN ('deleting', 'deleted'))
    OR (OLD.state = 'deleted' AND NEW.state <> 'deleted') THEN
    RAISE EXCEPTION 'a pack does not go from % to %', OLD.state, NEW.state;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
