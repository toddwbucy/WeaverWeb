-- **An install names a saved version** (Spec 7.4; the loop's carry,
-- child 4): migration `0041` named an install's version by its identity's
-- shape alone, until the Loop page's versions landed on the carry. They
-- stand from `0042`, so an install's row is checked against the version it
-- installed: the agent's own, with that version's digest and size. The
-- console installs a saved version and never free text, and the store
-- refuses a row naming anything else, so the install's first record is
-- refused with it, before any frame.
--
-- **A check at insert, not a key**: a key into `agent_loop` would make its
-- TRUNCATE fail on the key before `0042`'s trigger refuses it, as `0041`
-- found of the audit. A version is never changed or removed (`0042`), so a
-- version found at the row's insert stands as long as the row does. No row
-- is written here, and no row is checked again: the carry has laid no
-- install outside its tests.
--
-- `0041` and `0042` are frozen, so this migration adds the trigger beside
-- them.

CREATE FUNCTION loop_install_names_a_saved_version() RETURNS trigger AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM agent_loop
    WHERE loop_id = NEW.loop_id
      AND agent_id = NEW.agent_id
      AND sha256 = NEW.sha256
      AND bytes = NEW.bytes
  ) THEN
    RAISE EXCEPTION 'an install names a saved version: % is no version of % with that digest and size',
      NEW.loop_id, NEW.agent_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_install_names_a_saved_version
  BEFORE INSERT ON loop_install
  FOR EACH ROW EXECUTE FUNCTION loop_install_names_a_saved_version();
