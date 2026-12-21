-- **A run's trace dropped** (Spec 7.11, sub-act E of the catch's settings):
-- a person's drop removes a run's file and keeps its catalog row, marked
-- with who dropped it, when, and the drop's first record, 0081's rule for
-- an audit record: the identity's shape and no foreign key. Its first
-- `prev` and its end's hash stay, so the chain around it can still be
-- checked. Only a closed run is dropped: one whose `end` was caught, or
-- one its feed closed at a new instance. A drop is never undone.
--
-- A feed's own file, its lines outside every run, is dropped with the
-- last of its runs: the feed's row then names the highest line the drop
-- took, that line's hash and its body's name (the feed's own last line at
-- the drop), and its file's length starts again from 0. A feed whose runs
-- are dropped again later names a higher line, never a lower one.
--
-- Rows saved before this migration hold no drop. Each CHECK is false,
-- never unknown, on a missing value, 0014's rule.
ALTER TABLE trace_run
  ADD COLUMN dropped_by person_id REFERENCES person (person_id),
  ADD COLUMN dropped_at TIMESTAMPTZ,
  ADD COLUMN dropped_record audit_id,
  ADD CONSTRAINT trace_run_a_drop_names_its_author CHECK (
    (dropped_at IS NULL) = (dropped_by IS NULL)
    AND (dropped_at IS NULL) = (dropped_record IS NULL)
  ),
  ADD CONSTRAINT trace_run_only_a_closed_run_is_dropped CHECK (
    dropped_at IS NULL OR end_reason IS NOT NULL OR closed
  );

ALTER TABLE trace_feed
  ADD COLUMN own_dropped_n BIGINT CHECK (own_dropped_n IS NULL OR own_dropped_n >= 1),
  ADD COLUMN own_dropped_hash TEXT CHECK (own_dropped_hash IS NULL OR own_dropped_hash ~ '^[0-9a-f]{64}$'),
  ADD COLUMN own_dropped_body TEXT CHECK (own_dropped_body IS NULL OR length(own_dropped_body) BETWEEN 1 AND 64),
  ADD CONSTRAINT trace_feed_own_drop_with_its_line CHECK (
    (own_dropped_n IS NULL) = (own_dropped_hash IS NULL)
    AND (own_dropped_n IS NULL) = (own_dropped_body IS NULL)
    AND (own_dropped_n IS NULL OR own_dropped_n <= last_n)
  );

-- **A drop is never undone**: a run's drop, once written, is never
-- changed or cleared, and a feed's own drop only moves to a higher line.
CREATE FUNCTION trace_drop_stands() RETURNS trigger AS $$
BEGIN
  IF TG_TABLE_NAME = 'trace_run' THEN
    IF OLD.dropped_at IS NOT NULL AND (
      NEW.dropped_at IS DISTINCT FROM OLD.dropped_at
      OR NEW.dropped_by IS DISTINCT FROM OLD.dropped_by
      OR NEW.dropped_record IS DISTINCT FROM OLD.dropped_record
    ) THEN
      RAISE EXCEPTION 'a run''s drop is never undone or changed';
    END IF;
  ELSIF OLD.own_dropped_n IS NOT NULL AND (
    NEW.own_dropped_n IS NULL OR NEW.own_dropped_n < OLD.own_dropped_n
  ) THEN
    RAISE EXCEPTION 'a feed''s own drop only moves to a higher line';
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trace_run_drop_stands
  BEFORE UPDATE ON trace_run
  FOR EACH ROW EXECUTE FUNCTION trace_drop_stands();
CREATE TRIGGER trace_feed_drop_stands
  BEFORE UPDATE ON trace_feed
  FOR EACH ROW EXECUTE FUNCTION trace_drop_stands();
