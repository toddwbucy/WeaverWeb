-- **The save point that an agent's next pack is to end at** (Spec 7.13). An
-- agent keeps its newest save points alone, and a pack ends at one that is as
-- old as the days a person set. So the server marks one ahead, under the number
-- that the pack will bear, and begins that pack once the days are over.
--
-- **What it does to stored rows:** the table is new. `trace.pack` gains two
-- columns, empty in every row: which change of the days a pack was made under,
-- and when one ended as not made. Where the second is empty its beginning counts.
CREATE TABLE trace.mark_ahead (
  pack_id TEXT PRIMARY KEY CHECK (pack_id IS NOT NULL AND pack_id ~ '^tp-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  seal TEXT NOT NULL CHECK (seal IS NOT NULL AND seal ~ '^[0-9a-f]{64}$'),
  began_at TIMESTAMPTZ NOT NULL,
  -- The agent said that the mark stands.
  stands_at TIMESTAMPTZ,
  -- The pack was begun, and the mark is the pack's from then on.
  used_at TIMESTAMPTZ,
  -- No pack comes of it, so the mark may go.
  over_at TIMESTAMPTZ,
  -- What the agent said, where it did not put the mark, and when. An earlier
  -- ask whose answer was lost may have put it, so it is let go of all the same.
  refused TEXT,
  refused_at TIMESTAMPTZ,
  -- The agent let go of it.
  off_at TIMESTAMPTZ,
  CONSTRAINT mark_ahead_is_a_packs_or_goes CHECK (used_at IS NULL OR over_at IS NULL),
  CONSTRAINT mark_ahead_goes_when_it_is_over CHECK (off_at IS NULL OR over_at IS NOT NULL),
  CONSTRAINT mark_ahead_refused_is_over CHECK (
    (refused IS NULL) = (refused_at IS NULL) AND (refused IS NULL OR over_at IS NOT NULL)
  )
);
-- One waits for an agent at a time.
CREATE UNIQUE INDEX mark_ahead_waits ON trace.mark_ahead (agent_id)
  WHERE used_at IS NULL AND over_at IS NULL;
CREATE INDEX mark_ahead_of_an_agent ON trace.mark_ahead (agent_id, began_at DESC);

ALTER TABLE trace.pack
  ADD COLUMN set_record audit_id,
  ADD COLUMN not_made_at TIMESTAMPTZ;
