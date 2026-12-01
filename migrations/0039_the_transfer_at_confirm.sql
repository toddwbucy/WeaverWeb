-- **The transfer at Confirm** (Spec 6.2, 8.3; the operator's ruling of
-- 2026-11-29, "on the ticketed side connection, yes confirmed"). Confirm asks
-- admin-con to copy the picks' files onto the models disk; one row per
-- transfer and one per path of its plan are the record of what the box
-- reported. The ticket never enters the store.
--
-- A transfer is `running` from Confirm's ask until admin-con's end lands it
-- `done` or `failed`, or its connection, its bound or a server restart ends
-- it `ended`. One runs per setup at a time.
CREATE TABLE setup_transfer (
  transfer_id TEXT PRIMARY KEY CHECK (
    transfer_id IS NOT NULL AND transfer_id ~ '^tr-[0-9a-f]{16}$'
  ),
  setup_id TEXT NOT NULL REFERENCES agent_setup (setup_id),
  asked_by TEXT NOT NULL REFERENCES person (person_id),
  asked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  finished_at TIMESTAMPTZ,
  state TEXT NOT NULL CHECK (
    state IS NOT NULL AND state IN ('running', 'done', 'failed', 'ended')
  ),
  reason TEXT,
  -- Why Confirm wrote no tuple after this transfer's `done`: the refusal
  -- the tuple's write answered, drawn on the page with the way back.
  tuple_refused TEXT CHECK (tuple_refused IS NULL OR state = 'done'),
  CONSTRAINT setup_transfer_ends_once CHECK (
    state IS NOT NULL AND ((state = 'running') = (finished_at IS NULL))
  ),
  CONSTRAINT setup_transfer_an_end_says_why CHECK (
    state IS NOT NULL AND ((state IN ('failed', 'ended')) = (reason IS NOT NULL))
  )
);
CREATE UNIQUE INDEX setup_transfer_one_runs ON setup_transfer (setup_id)
  WHERE state = 'running';
CREATE INDEX setup_transfer_latest ON setup_transfer (setup_id, asked_at DESC);

-- One row per path the box reported at the end: `found` (it stood and
-- matched, no byte moved), `pulled`, or `failed` with its reason.
CREATE TABLE setup_transfer_file (
  transfer_id TEXT NOT NULL REFERENCES setup_transfer (transfer_id),
  path TEXT NOT NULL CHECK (path IS NOT NULL AND length(path) BETWEEN 1 AND 1024),
  blob TEXT NOT NULL CHECK (blob IS NOT NULL AND blob ~ '^[0-9a-f]{40}([0-9a-f]{24})?$'),
  bytes BIGINT NOT NULL CHECK (bytes IS NOT NULL AND bytes >= 0),
  sha256 TEXT CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  result TEXT NOT NULL CHECK (
    result IS NOT NULL AND result IN ('found', 'pulled', 'failed')
  ),
  reason TEXT,
  PRIMARY KEY (transfer_id, path),
  CONSTRAINT setup_transfer_file_a_failure_says_why CHECK (
    result IS NOT NULL AND ((result = 'failed') = (reason IS NOT NULL))
  )
);
