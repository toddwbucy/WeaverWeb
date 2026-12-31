-- **The mark of a talk that is played on** (Spec 7.13 and 7.16): the unload
-- before it may push out the very save point that it begins on, so the server
-- marks that one first, under a number of this row's own in the form of a
-- pack's. A person's own mark on the same save point is another, and is never
-- touched by it.
--
-- **What it does to stored rows:** the table is new, and nothing else changes.
CREATE TABLE trace.play_on_mark (
  mark_id TEXT PRIMARY KEY CHECK (mark_id IS NOT NULL AND mark_id ~ '^tp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  save_point TEXT NOT NULL CHECK (save_point IS NOT NULL AND save_point ~ '^[0-9a-f]{64}$'),
  began_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  -- The replay was taken, and stands until the agent says that none does.
  stands_at TIMESTAMPTZ,
  -- It ended or did not begin, so the mark may go.
  over_at TIMESTAMPTZ,
  -- The agent let go of it.
  off_at TIMESTAMPTZ,
  CONSTRAINT play_on_mark_goes_when_it_is_over CHECK (off_at IS NULL OR over_at IS NOT NULL)
);
CREATE INDEX play_on_mark_to_do ON trace.play_on_mark (agent_id, began_at) WHERE off_at IS NULL;
