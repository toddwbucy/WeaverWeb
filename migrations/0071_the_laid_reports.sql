-- **The setup's laid reports** (Spec 8.3; act 2, the laid stage,
-- 2026-12-12). Once a setup's Confirm stands, the appliance's setup script
-- lays the agent from the confirmed tuple and reports the outcome with
-- `admin-con setup report --stage laid`, a `weaver-laid/1` report (the
-- suite repository's `docs/profiles/weaver-laid-format.md`). The console
-- keeps it verbatim, as it keeps the survey's, and reads it on display alone.
--
-- **Every laid report is kept**, in the order it arrived, since the format's
-- section 3 has a reader keep every report: a later `refused` report of a
-- tuple is shown beside the `laid` or `admitted` one that stands, never in
-- its place. So a laid report is a row of its own here and never a stage of
-- `agent_setup_report`, whose key keeps one report per stage; that table, its
-- CHECK and its trigger are untouched, and no row of it reads differently.
--
-- **At most 64 for each setup** (`seq` 1 to 64), this act's election of
-- 2026-12-12, which the Planner accepted, so a box that reports in a loop
-- cannot grow the store without limit. The console refuses the 65th
-- `report_refused` before it writes, and **keeps the 64th place for a report
-- that names the confirmed tuple laid or admitted**, so a box that sent 63
-- refusals can still be laid.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE agent_setup_laid (
  setup_id TEXT NOT NULL REFERENCES agent_setup (setup_id),
  -- The report's place in arrival order, 1 for the first.
  seq INTEGER NOT NULL CHECK (seq IS NOT NULL AND seq BETWEEN 1 AND 64),
  -- One JSON object within 64 KiB, as admin-con checked it.
  report TEXT NOT NULL CHECK (report IS NOT NULL AND octet_length(report) <= 65536),
  arrived_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (setup_id, seq)
);

-- **A laid report is of a confirmed setup alone** (Spec 8.3), beside the
-- console's `not_confirmed`: the laying follows Confirm.
CREATE FUNCTION agent_setup_laid_of_an_open_setup_is_refused() RETURNS trigger AS $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM agent_setup WHERE setup_id = NEW.setup_id AND state = 'confirmed') THEN
    RAISE EXCEPTION 'a laid report follows Confirm: one for the open setup % is refused', NEW.setup_id;
  END IF;
  RETURN NEW;
END
$$ LANGUAGE plpgsql;

CREATE TRIGGER agent_setup_laid_refuses_an_open_setup
  BEFORE INSERT ON agent_setup_laid
  FOR EACH ROW EXECUTE FUNCTION agent_setup_laid_of_an_open_setup_is_refused();

-- **The laid reports are append-only**: a report once kept is never
-- changed or removed, so the order they arrived in stands.
CREATE FUNCTION agent_setup_laid_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the laid reports are append-only: % on agent_setup_laid is refused', TG_OP;
END
$$ LANGUAGE plpgsql;

CREATE TRIGGER agent_setup_laid_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON agent_setup_laid
  FOR EACH ROW EXECUTE FUNCTION agent_setup_laid_is_append_only();

CREATE TRIGGER agent_setup_laid_refuses_truncate
  BEFORE TRUNCATE ON agent_setup_laid
  FOR EACH STATEMENT EXECUTE FUNCTION agent_setup_laid_is_append_only();

-- **Whether a laid report follows the tuple** (Spec 6.2): Check the model
-- waits on the laying the tuple's report names. **It follows the pairing's
-- time, not Confirm's**: a setup paired before this migration was paired by
-- a setup script that laid the agent's account and folder right after the
-- pairing (the operator's ruling of 2026-11-26) and sends no laid report, so
-- its tuple reads `false` and is never waited on, whether it was confirmed
-- before this migration or is confirmed after it. Adding the column fills
-- every older row with `false` and fires no row trigger, so those rows stand
-- as they are under 0029's rule that a tuple never changes. A tuple written
-- from here takes its value from the trigger below: `false` where its setup
-- was paired before `laid_stage.began_at`, else `true`, its agent laid once,
-- after Confirm (the operator's approval of 2026-12-12).
ALTER TABLE deployment_tuple
  ADD COLUMN laid_follows BOOLEAN NOT NULL DEFAULT false;

-- The one row naming when this migration ran; nothing writes it after.
CREATE TABLE laid_stage (
    one BOOLEAN PRIMARY KEY DEFAULT true CHECK (one IS TRUE),
    began_at TIMESTAMPTZ NOT NULL
);
INSERT INTO laid_stage (began_at) VALUES (now());

CREATE FUNCTION deployment_tuple_laid_follows_the_pairing() RETURNS trigger AS $$
BEGIN
  NEW.laid_follows := NOT EXISTS (
    SELECT 1 FROM agent_setup s, laid_stage l
    WHERE s.setup_id = NEW.setup_id AND s.paired_at < l.began_at
  );
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER deployment_tuple_sets_laid_follows
  BEFORE INSERT ON deployment_tuple
  FOR EACH ROW EXECUTE FUNCTION deployment_tuple_laid_follows_the_pairing();
