-- **A turn whose provenance was not readable says so** (Spec 2.16, 6.3).
-- weaver-claude answers a send with its run and what the run knew; where
-- that provenance does not decode, is not of its shape or is not of the
-- turn's mode, the run has already started, so its turn is written all the
-- same, recording no provenance (`0055`'s columns none), and this column
-- true. A turn before this migration, or one whose service named no
-- provenance, holds false. The row is written once, at the send's commit.
ALTER TABLE claude_turn
  ADD COLUMN provenance_unreadable BOOLEAN NOT NULL DEFAULT false
    CHECK (provenance_unreadable IS NOT NULL);
