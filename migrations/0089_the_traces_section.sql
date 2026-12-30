-- **The trace's section of the database, and the list of save points** (Spec
-- 7.13): the catalog's four tables move into the schema `trace` whole, so its
-- size can be summed by itself and a right given for it alone. No row is
-- copied: every row, key, check and guard stays as it was.
CREATE SCHEMA trace;
ALTER TABLE trace_feed SET SCHEMA trace;
ALTER TABLE trace.trace_feed RENAME TO feed;
ALTER TABLE trace_run SET SCHEMA trace;
ALTER TABLE trace.trace_run RENAME TO run;
ALTER TABLE trace_break SET SCHEMA trace;
ALTER TABLE trace.trace_break RENAME TO break;
ALTER TABLE trace_setting SET SCHEMA trace;
ALTER TABLE trace.trace_setting RENAME TO setting;

-- **0082's guard told its tables apart by name**, and the renamed run would
-- take the feed's branch: the function is stated again with the new name.
CREATE OR REPLACE FUNCTION trace_drop_stands() RETURNS trigger AS $$
BEGIN
  IF TG_TABLE_NAME = 'run' THEN
    IF TG_OP = 'INSERT' THEN
      IF NEW.dropped_at IS NOT NULL OR NEW.dropped_by IS NOT NULL OR NEW.dropped_record IS NOT NULL THEN
        RAISE EXCEPTION 'a run is written dropped only by its drop';
      END IF;
    ELSIF OLD.dropped_at IS NOT NULL AND (
      NEW.dropped_at, NEW.dropped_by, NEW.dropped_record, NEW.feed_id, NEW.run_n, NEW.last_n,
      NEW.first_prev, NEW.end_reason, NEW.end_hash, NEW.closed
    ) IS DISTINCT FROM (
      OLD.dropped_at, OLD.dropped_by, OLD.dropped_record, OLD.feed_id, OLD.run_n, OLD.last_n,
      OLD.first_prev, OLD.end_reason, OLD.end_hash, OLD.closed
    ) THEN
      RAISE EXCEPTION 'a run''s drop is never undone or changed';
    END IF;
  ELSIF TG_OP = 'INSERT' THEN
    IF NEW.own_dropped_n IS NOT NULL OR NEW.own_dropped_hash IS NOT NULL OR NEW.own_dropped_body IS NOT NULL THEN
      RAISE EXCEPTION 'a feed is written with its own file dropped only by a drop';
    END IF;
  ELSIF OLD.own_dropped_n IS NOT NULL AND (
    NEW.own_dropped_n, NEW.own_dropped_hash, NEW.own_dropped_body
  ) IS DISTINCT FROM (
    OLD.own_dropped_n, OLD.own_dropped_hash, OLD.own_dropped_body
  ) THEN
    RAISE EXCEPTION 'a feed''s own drop is never undone or changed';
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- **What a run's lines say** (Spec 7.13). Rows saved before this migration
-- hold none and are unread; the server reads their files once. Each CHECK is
-- false, never unknown, on a missing value, 0014's rule.
ALTER TABLE trace.run
  ADD COLUMN facts_read BOOLEAN NOT NULL DEFAULT false CHECK (facts_read IS NOT NULL),
  ADD COLUMN load_line BIGINT CHECK (load_line IS NULL OR load_line > run_n),
  ADD COLUMN from_save_point TEXT
    CHECK (from_save_point IS NULL OR from_save_point ~ '^[0-9a-f]{64}$'),
  ADD COLUMN reset_run TEXT CHECK (reset_run IS NULL OR length(reset_run) BETWEEN 1 AND 128),
  ADD COLUMN reset_reason TEXT CHECK (reset_reason IS NULL OR reset_reason ~ '^[a-z0-9_-]{1,64}$'),
  ADD COLUMN changes_run TEXT CHECK (changes_run IS NULL OR length(changes_run) BETWEEN 1 AND 128),
  ADD COLUMN changes_count BIGINT CHECK (changes_count IS NULL OR changes_count >= 0),
  ADD COLUMN changes_sequence BIGINT CHECK (changes_sequence IS NULL OR changes_sequence >= 0),
  ADD COLUMN last_save_point TEXT
    CHECK (last_save_point IS NULL OR last_save_point ~ '^[0-9a-f]{64}$'),
  ADD COLUMN last_save_point_line BIGINT
    CHECK (last_save_point_line IS NULL OR last_save_point_line > run_n),
  ADD COLUMN unload_line BIGINT CHECK (unload_line IS NULL OR unload_line > run_n),
  ADD COLUMN unload_at TIMESTAMPTZ,
  ADD CONSTRAINT run_a_reset_is_whole CHECK (num_nonnulls(reset_run, reset_reason) IN (0, 2)),
  ADD CONSTRAINT run_the_changes_are_whole CHECK (
    num_nonnulls(changes_run, changes_count, changes_sequence) IN (0, 3)
  ),
  ADD CONSTRAINT run_a_save_point_names_its_line CHECK (
    num_nonnulls(last_save_point, last_save_point_line) IN (0, 2)
  ),
  ADD CONSTRAINT run_an_unload_names_its_time CHECK (num_nonnulls(unload_line, unload_at) IN (0, 2)),
  ADD CONSTRAINT run_a_loads_members_name_its_line CHECK (
    load_line IS NOT NULL OR num_nonnulls(from_save_point, reset_run, changes_run) = 0
  );

-- **The list of save points** (Spec 7.13): one row for each agent and digest.
-- `made_*` is the `save_point` line that made it, `heard_*` the first `load`
-- line that named it, and `covers_*` the trace position it holds.
CREATE TABLE trace.save_point (
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  digest TEXT NOT NULL CHECK (digest IS NOT NULL AND digest ~ '^[0-9a-f]{64}$'),
  made_feed trace_feed_id,
  made_run BIGINT,
  made_line BIGINT CHECK (made_line IS NULL OR made_line > made_run),
  made_name TEXT CHECK (made_name IS NULL OR made_name ~ '^[A-Za-z0-9._-]{1,128}$'),
  made_at TIMESTAMPTZ,
  covers_run TEXT CHECK (covers_run IS NULL OR length(covers_run) BETWEEN 1 AND 128),
  covers_sequence BIGINT CHECK (covers_sequence IS NULL OR covers_sequence >= 0),
  covers_turn BIGINT CHECK (covers_turn IS NULL OR covers_turn >= 0),
  heard_feed trace_feed_id,
  heard_run BIGINT,
  heard_line BIGINT CHECK (heard_line IS NULL OR heard_line > heard_run),
  PRIMARY KEY (agent_id, digest),
  FOREIGN KEY (made_feed, made_run) REFERENCES trace.run (feed_id, run_n),
  FOREIGN KEY (heard_feed, heard_run) REFERENCES trace.run (feed_id, run_n),
  CONSTRAINT save_point_a_making_is_whole CHECK (
    num_nonnulls(made_feed, made_run, made_line, made_name, made_at) IN (0, 5)
  ),
  CONSTRAINT save_point_a_hearing_is_whole CHECK (
    num_nonnulls(heard_feed, heard_run, heard_line) IN (0, 3)
  ),
  CONSTRAINT save_point_was_made_or_heard_of CHECK (num_nonnulls(made_line, heard_line) > 0)
);

-- **A row goes only where the lines that made and named it are gone**: the
-- catch's start may set a run back to a shorter file (Spec 7.11), and what a
-- line past that end had said is taken back with it. Every other delete, and
-- every truncate, is refused: nothing else unsays a line. A missing run row
-- makes the test unknown, which refuses.
CREATE FUNCTION trace_list_keeps_its_rows() RETURNS trigger AS $$
BEGIN
  IF TG_OP = 'DELETE' THEN
    IF (OLD.made_line IS NULL OR OLD.made_line > (
          SELECT last_n FROM trace.run WHERE feed_id = OLD.made_feed AND run_n = OLD.made_run))
      AND (OLD.heard_line IS NULL OR OLD.heard_line > (
          SELECT last_n FROM trace.run WHERE feed_id = OLD.heard_feed AND run_n = OLD.heard_run))
    THEN
      RETURN OLD;
    END IF;
  END IF;
  RAISE EXCEPTION 'the trace catalog keeps its rows: % on % refused', TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER save_point_refuses_delete
  BEFORE DELETE ON trace.save_point
  FOR EACH ROW EXECUTE FUNCTION trace_list_keeps_its_rows();
CREATE TRIGGER save_point_refuses_truncate
  BEFORE TRUNCATE ON trace.save_point
  FOR EACH STATEMENT EXECUTE FUNCTION trace_list_keeps_its_rows();
