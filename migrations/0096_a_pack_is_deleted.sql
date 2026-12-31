-- **A pack is deleted by a person** (Spec 7.13, "Deleting a pack"). Its row
-- says "deleting" with who, when and the audit's first record, in the one
-- transaction that marks its runs dropped by the same; then its files go; then
-- it says "deleted". `mark_off_at` stays empty while the agent still keeps the
-- save point that the pack ended at. No row is deleted before this migration.
-- Each CHECK is false, never unknown, on a missing value, 0014's rule.
ALTER TABLE trace.pack
  DROP CONSTRAINT pack_state_check,
  ADD CONSTRAINT pack_state_is_known CHECK (
    state IS NOT NULL
    AND state IN ('making', 'not_made', 'sealed', 'missing', 'deleting', 'deleted')
  ),
  ADD COLUMN deleted_by person_id REFERENCES person (person_id),
  ADD COLUMN deleting_at TIMESTAMPTZ,
  ADD COLUMN deleted_record audit_id,
  ADD COLUMN deleted_at TIMESTAMPTZ,
  ADD COLUMN mark_off_at TIMESTAMPTZ,
  ADD CONSTRAINT pack_a_deletion_names_its_author CHECK (
    num_nonnulls(deleted_by, deleting_at, deleted_record)
      = CASE WHEN state IN ('deleting', 'deleted') THEN 3 ELSE 0 END
  ),
  ADD CONSTRAINT pack_deleted_says_when CHECK ((state = 'deleted') = (deleted_at IS NOT NULL)),
  ADD CONSTRAINT pack_its_mark_goes_last CHECK (mark_off_at IS NULL OR deleted_at IS NOT NULL);

-- **The hash of the last line of a run that went with its pack**: such a run
-- may have no `end`, and an open feed is never set back below a line that no
-- file holds any more (Spec 7.11).
ALTER TABLE trace.run
  ADD COLUMN dropped_last_hash TEXT
    CHECK (dropped_last_hash IS NULL OR dropped_last_hash ~ '^[0-9a-f]{64}$'),
  ADD CONSTRAINT run_a_dropped_ones_last_line CHECK (
    dropped_last_hash IS NULL OR dropped_at IS NOT NULL
  );

-- 0092's rule with the two states after "sealed": only a sealed or a missing
-- pack is deleted, and a deletion ends there and keeps its author.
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
  IF OLD.state = 'not_made' OR (NEW.state = 'making' AND OLD.state <> 'making')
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

-- **`pack_missing`** (Spec 2.14): a sealed pack is not at its place, or is
-- another file, and its runs stand nowhere else.
ALTER TABLE alert DROP CONSTRAINT alert_kind_is_known;
ALTER TABLE alert ADD CONSTRAINT alert_kind_is_known CHECK (
  kind IS NOT NULL AND kind IN (
    'failed', 'unknown', 'refused', 'lost_contact', 'save_point_missed', 'data_at_risk',
    'data_lost', 'pack_missing'
  )
);
