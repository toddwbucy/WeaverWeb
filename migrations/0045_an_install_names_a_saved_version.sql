-- **An install names a saved version** (Spec 7.4; the loop's carry,
-- child 4): migration `0041` named an install's version by its identity's
-- shape alone, until the Loop page's versions landed on the carry. They
-- stand from `0042`, so an install's row is keyed to the version it
-- installed: the agent's own, with that version's digest and size. The
-- console installs a saved version and never free text, and the store
-- refuses a row naming anything else, so the install's first record is
-- refused before any frame.
--
-- `0041` and `0042` are frozen, so this migration adds the key the row
-- references beside the version's primary key, and the reference. No row
-- is written. An install that the carry recorded before this migration
-- named a version of the shape alone; where one stands that names no saved
-- version, this migration refuses to apply rather than leave it unkeyed.
--
-- **Each column of the key is NOT NULL** on both sides, so the reference
-- is never satisfied by a missing value.

ALTER TABLE agent_loop
  ADD CONSTRAINT agent_loop_a_version_as_installed
    UNIQUE (loop_id, agent_id, sha256, bytes);

ALTER TABLE loop_install
  ADD CONSTRAINT loop_install_names_a_saved_version
    FOREIGN KEY (loop_id, agent_id, sha256, bytes)
    REFERENCES agent_loop (loop_id, agent_id, sha256, bytes);
