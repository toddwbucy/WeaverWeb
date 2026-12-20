-- **The catch's catalog** (Spec 7.11, sub-act C of the catch): the index of
-- the trace's files, which hold the lines' bytes. A feed is one instance of
-- an agent's service, a run is one run's file, and a break is a place where
-- the chain or the numbers do not hold. **Catalog rows and break rows are
-- never removed**: a feed and a run are updated as their lines are written
-- and synced, a break is only ever added. Each CHECK is false, never
-- unknown, on a missing value, 0014's rule.

CREATE DOMAIN trace_feed_id AS TEXT CHECK (VALUE ~ '^tf-[0-9a-f]{16}$');

-- **A feed**: its agent, its instance, its place among the agent's feeds
-- (from 1, in the order the server first caught them), and the last line
-- written and synced with that line's hash, its body and its time. `before`
-- names the feed before it with its last line caught and that line's hash
-- at the join, and `joined` the join's sentence (section 7.11: what Weaver
-- Web saw, never that nothing was lost). `last_idle_next` is the last
-- `idle` admin-con relayed for it, read by the next join. `feed_bytes` is
-- the length of the feed's own file at the last commit: at the server's
-- start the file is cut back to it, since a line past it was never
-- acknowledged and the service still holds it.
CREATE TABLE trace_feed (
  feed_id trace_feed_id PRIMARY KEY CHECK (feed_id IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  instance TEXT NOT NULL CHECK (instance IS NOT NULL AND instance ~ '^[0-9a-f]{16}$'),
  place INTEGER NOT NULL CHECK (place IS NOT NULL AND place >= 1),
  began_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  last_n BIGINT NOT NULL DEFAULT 0 CHECK (last_n IS NOT NULL AND last_n >= 0),
  last_hash TEXT CHECK (last_hash IS NULL OR last_hash ~ '^[0-9a-f]{64}$'),
  last_body TEXT CHECK (last_body IS NULL OR length(last_body) BETWEEN 1 AND 64),
  last_at TIMESTAMPTZ,
  feed_bytes BIGINT NOT NULL DEFAULT 0 CHECK (feed_bytes IS NOT NULL AND feed_bytes >= 0),
  last_idle_next BIGINT CHECK (last_idle_next IS NULL OR last_idle_next >= 1),
  last_idle_at TIMESTAMPTZ,
  before_feed trace_feed_id REFERENCES trace_feed (feed_id),
  before_last_n BIGINT CHECK (before_last_n IS NULL OR before_last_n >= 0),
  before_last_hash TEXT CHECK (before_last_hash IS NULL OR before_last_hash ~ '^[0-9a-f]{64}$'),
  joined TEXT CHECK (joined IS NULL OR length(joined) BETWEEN 1 AND 1024),
  closed_at TIMESTAMPTZ,
  CONSTRAINT trace_feed_one_instance UNIQUE (agent_id, instance),
  CONSTRAINT trace_feed_one_place UNIQUE (agent_id, place),
  CONSTRAINT trace_feed_hash_with_its_line CHECK (
    (last_n = 0) = (last_hash IS NULL)
  ),
  CONSTRAINT trace_feed_joined_after_the_first CHECK (
    (place = 1) = (joined IS NULL)
  )
);

-- **A run's file**: named by its feed and the number of its `run` line,
-- never by the `load` event's `run`, which follows and may be lost or
-- malformed. `run_id` is that `load`'s `run` where a well-formed one was
-- caught. `end_reason` and `end_hash` are its `end` line's; `closed` is set
-- where its feed closed at a new instance with no `end` caught. `file_bytes`
-- is the file's length at the last commit, as the feed's.
CREATE TABLE trace_run (
  feed_id trace_feed_id NOT NULL REFERENCES trace_feed (feed_id),
  run_n BIGINT NOT NULL CHECK (run_n IS NOT NULL AND run_n >= 1),
  buffer BIGINT CHECK (buffer IS NULL OR buffer >= 0),
  on_full TEXT CHECK (on_full IS NULL OR on_full IN ('hold', 'mark_gap')),
  started TEXT CHECK (started IS NULL OR length(started) BETWEEN 1 AND 64),
  run_id TEXT CHECK (run_id IS NULL OR length(run_id) BETWEEN 1 AND 128),
  first_prev TEXT NOT NULL CHECK (first_prev IS NOT NULL AND first_prev ~ '^[0-9a-f]{64}$'),
  last_n BIGINT NOT NULL CHECK (last_n IS NOT NULL AND last_n >= run_n),
  end_reason TEXT CHECK (end_reason IS NULL OR length(end_reason) BETWEEN 1 AND 64),
  end_hash TEXT CHECK (end_hash IS NULL OR end_hash ~ '^[0-9a-f]{64}$'),
  closed BOOLEAN NOT NULL DEFAULT false CHECK (closed IS NOT NULL),
  file_bytes BIGINT NOT NULL DEFAULT 0 CHECK (file_bytes IS NOT NULL AND file_bytes >= 0),
  PRIMARY KEY (feed_id, run_n),
  CONSTRAINT trace_run_end_with_its_hash CHECK ((end_reason IS NULL) = (end_hash IS NULL))
);

-- **A break**, kept and said (section 7.11): its feed, the line it stands
-- at, its kind, its sentence, and for a line that came twice with
-- different bytes the second's length and sha256.
CREATE TABLE trace_break (
  break_id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  feed_id trace_feed_id NOT NULL REFERENCES trace_feed (feed_id),
  n BIGINT NOT NULL CHECK (n IS NOT NULL AND n >= 1),
  kind TEXT NOT NULL CHECK (kind IS NOT NULL AND kind IN (
    'skipped', 'gone', 'chain', 'twice', 'gap', 'malformed', 'lost'
  )),
  said TEXT NOT NULL CHECK (said IS NOT NULL AND length(said) BETWEEN 1 AND 1024),
  bytes BIGINT CHECK (bytes IS NULL OR bytes >= 0),
  sha256 TEXT CHECK (sha256 IS NULL OR sha256 ~ '^[0-9a-f]{64}$'),
  at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
-- **A break is kept once**: a commit whose answer was lost after the
-- database committed it is written again, and its breaks are the same rows.
-- A break said twice with the same line, kind, sentence and digest is one.
CREATE UNIQUE INDEX trace_break_once
  ON trace_break (feed_id, n, kind, said, coalesce(sha256, ''));

CREATE FUNCTION trace_catalog_keeps_its_rows() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the trace catalog keeps its rows: % on % refused', TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trace_feed_refuses_delete
  BEFORE DELETE ON trace_feed
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_feed_refuses_truncate
  BEFORE TRUNCATE ON trace_feed
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_run_refuses_delete
  BEFORE DELETE ON trace_run
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_run_refuses_truncate
  BEFORE TRUNCATE ON trace_run
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_break_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON trace_break
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_break_refuses_truncate
  BEFORE TRUNCATE ON trace_break
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
