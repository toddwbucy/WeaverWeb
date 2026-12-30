-- **The packs of old traces** (Spec 7.13). A pack is one file that holds
-- several runs and ends at a save point, its seal. No row is written before a
-- server that packs, and a run saved before this migration is loose.
CREATE DOMAIN trace_pack_id AS TEXT CHECK (VALUE ~ '^tp-[0-9a-f]{16}$');

-- `count` is what a person reads: "pack 3 of this agent". `record` is the
-- audit's first record of its making. A pack is `making` until its one
-- transaction seals it, or `not_made` with the reason. A sealed pack whose
-- file is not there, or is another, is `missing`. Each CHECK is false, never
-- unknown, on a missing value, 0014's rule.
CREATE TABLE trace.pack (
  pack_id trace_pack_id PRIMARY KEY CHECK (pack_id IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  count INTEGER NOT NULL CHECK (count IS NOT NULL AND count >= 1),
  state TEXT NOT NULL
    CHECK (state IS NOT NULL AND state IN ('making', 'not_made', 'sealed', 'missing')),
  seal TEXT NOT NULL CHECK (seal IS NOT NULL AND seal ~ '^[0-9a-f]{64}$'),
  before_pack trace_pack_id REFERENCES trace.pack (pack_id),
  record audit_id NOT NULL,
  began_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  why TEXT CHECK (why IS NULL OR length(why) BETWEEN 1 AND 1024),
  bytes BIGINT CHECK (bytes IS NULL OR bytes >= 1),
  sha256 TEXT CHECK (sha256 IS NULL OR sha256 ~ '^[0-9a-f]{64}$'),
  sealed_at TIMESTAMPTZ,
  missing_since TIMESTAMPTZ,
  -- When the loose files of its runs were removed, seven days after the seal.
  loose_gone_at TIMESTAMPTZ,
  CONSTRAINT pack_not_made_says_why CHECK ((state = 'not_made') = (why IS NOT NULL)),
  CONSTRAINT pack_a_seal_is_whole CHECK (num_nonnulls(bytes, sha256, sealed_at) IN (0, 3)),
  CONSTRAINT pack_sealed_has_its_seal CHECK (
    CASE state WHEN 'making' THEN sealed_at IS NULL
      WHEN 'not_made' THEN true ELSE sealed_at IS NOT NULL END
  ),
  CONSTRAINT pack_missing_says_since CHECK ((state = 'missing') = (missing_since IS NOT NULL)),
  CONSTRAINT pack_loose_files_go_after_the_seal CHECK (
    loose_gone_at IS NULL OR (sealed_at IS NOT NULL AND loose_gone_at >= sealed_at)
  )
);
-- A pack that was not made gives its count back.
CREATE UNIQUE INDEX pack_one_of_a_count ON trace.pack (agent_id, count) WHERE state <> 'not_made';
CREATE UNIQUE INDEX pack_one_in_the_making ON trace.pack (agent_id) WHERE state = 'making';

-- **The runs that a pack was begun for**, written with its row and kept,
-- whatever became of it.
CREATE TABLE trace.pack_run (
  pack_id trace_pack_id NOT NULL REFERENCES trace.pack (pack_id),
  feed_id trace_feed_id NOT NULL,
  run_n BIGINT NOT NULL,
  PRIMARY KEY (pack_id, feed_id, run_n),
  FOREIGN KEY (feed_id, run_n) REFERENCES trace.run (feed_id, run_n)
);

-- **A packed run's row names its pack**, and keeps the SHA-256 of its whole
-- file and the hash of its last line, so no reader needs the loose file. A
-- dropped run is in no pack.
ALTER TABLE trace.run
  ADD COLUMN pack_id trace_pack_id REFERENCES trace.pack (pack_id),
  ADD COLUMN packed_sha256 TEXT CHECK (packed_sha256 IS NULL OR packed_sha256 ~ '^[0-9a-f]{64}$'),
  ADD COLUMN packed_last_hash TEXT
    CHECK (packed_last_hash IS NULL OR packed_last_hash ~ '^[0-9a-f]{64}$'),
  ADD CONSTRAINT run_a_packing_is_whole CHECK (
    num_nonnulls(pack_id, packed_sha256, packed_last_hash) IN (0, 3)
  ),
  ADD CONSTRAINT run_a_dropped_one_is_in_no_pack CHECK (pack_id IS NULL OR dropped_at IS NULL);

-- **What a pack holds stands as it was packed**: no line is added to a packed
-- run and none is taken back, and it leaves its pack only for none.
CREATE FUNCTION trace_packed_stands() RETURNS trigger AS $$
BEGIN
  IF OLD.pack_id IS NOT NULL AND NEW.pack_id IS NOT NULL AND (
    NEW.pack_id, NEW.packed_sha256, NEW.packed_last_hash, NEW.last_n, NEW.file_bytes,
    NEW.first_prev, NEW.run_id, NEW.end_reason, NEW.end_hash
  ) IS DISTINCT FROM (
    OLD.pack_id, OLD.packed_sha256, OLD.packed_last_hash, OLD.last_n, OLD.file_bytes,
    OLD.first_prev, OLD.run_id, OLD.end_reason, OLD.end_hash
  ) THEN
    RAISE EXCEPTION 'a packed run stands as it was packed';
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
CREATE TRIGGER run_packed_stands
  BEFORE UPDATE ON trace.run
  FOR EACH ROW EXECUTE FUNCTION trace_packed_stands();

-- **A pack's row goes one way**: begun, then sealed or not made. A sealed one
-- is missing and whole again as its file is, and is not made where its loose
-- files stand in its place. What it was begun with, and its seal, stay.
CREATE FUNCTION trace_pack_goes_one_way() RETURNS trigger AS $$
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
  IF OLD.state = 'not_made' OR (NEW.state = 'making' AND OLD.state <> 'making')
    OR (OLD.state = 'making' AND NEW.state = 'missing') THEN
    RAISE EXCEPTION 'a pack does not go from % to %', OLD.state, NEW.state;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;
CREATE TRIGGER pack_goes_one_way
  BEFORE UPDATE ON trace.pack
  FOR EACH ROW EXECUTE FUNCTION trace_pack_goes_one_way();

-- The catalog keeps its rows (migration 0080).
CREATE TRIGGER pack_refuses_delete
  BEFORE DELETE ON trace.pack
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER pack_refuses_truncate
  BEFORE TRUNCATE ON trace.pack
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER pack_run_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON trace.pack_run
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER pack_run_refuses_truncate
  BEFORE TRUNCATE ON trace.pack_run
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
