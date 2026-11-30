-- **The base an adapter was picked with** (Spec 6.2; the fix round of
-- 2026-11-29 on the setup's queue). An adapter's row names the decoder
-- its setup held when it was picked, and the adapters offered for a base
-- are matched on that, never on the setup's current decoder, which a
-- decoder re-pick changes while the adapter's row stays. A row picked
-- before this migration takes its setup's decoder as it stands, the one
-- the read matched it on until now. A decoder's row names none.
--
-- **A confirmed setup's rows are left as they stand**, with no base:
-- 0029's trigger refuses any change to them, and a confirmed setup's
-- adapter is offered to no setup, since the cached adapters' read
-- matches on the base, and no re-pick reaches a confirmed setup.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.
ALTER TABLE agent_setup_model ADD COLUMN base_repository TEXT;
ALTER TABLE agent_setup_model ADD COLUMN base_commit TEXT;
ALTER TABLE agent_setup_model ADD COLUMN base_choice TEXT;
UPDATE agent_setup_model a
SET base_repository = d.repository, base_commit = d.commit_id, base_choice = d.choice
FROM agent_setup_model d
WHERE a.role = 'adapter' AND d.setup_id = a.setup_id AND d.role = 'decoder'
  AND NOT EXISTS (
    SELECT 1 FROM agent_setup s WHERE s.setup_id = a.setup_id AND s.state = 'confirmed'
  );
ALTER TABLE agent_setup_model ADD CONSTRAINT agent_setup_model_base CHECK (
  (base_repository IS NULL AND base_commit IS NULL AND base_choice IS NULL)
  OR (
    role IS NOT NULL AND role = 'adapter'
    AND base_repository IS NOT NULL AND base_commit IS NOT NULL AND base_choice IS NOT NULL
  )
);
