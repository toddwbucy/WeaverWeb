-- **Where a fixture of the platform stands on the Loop page's board** (Spec
-- 6.3, the board as the agent's business process, child 8, of 2026-12-08;
-- Todd's ruling of 2026-12-08: "make the fixtures draggable").
--
-- A person holding `operator` may move a fixture or a connector of the
-- platform (the gate, the harness, the SPU and each of its connectors,
-- the tee and state) as they move a step, and the server's layout takes
-- that place over its fixed one. **A fixture's place is layout alone**: it
-- changes nothing the agent runs, and nobody adds or removes a fixture.
--
-- **A move of a fixture is a row of `loop_place`**, its `kind` `fixture`,
-- so it is append-only, audited and undone exactly as a step's move is. A
-- step's row keeps `kind` `step`, the default, and the board reads a
-- step's latest place and a fixture's latest place apart, since an object
-- may bear a word a fixture bears.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

ALTER TABLE loop_place
  ADD COLUMN kind TEXT NOT NULL DEFAULT 'step' CHECK (
    kind IS NOT NULL AND kind IN ('step', 'fixture')
  ),
  ADD CONSTRAINT loop_place_a_fixture_is_the_platforms CHECK (
    kind IS NOT NULL AND name IS NOT NULL AND (
      kind <> 'fixture'
      OR name IN (
        'gate', 'harness', 'spu', 'residency', 'decoder', 'classify', 'ste100', 'tee', 'state'
      )
    )
  );

CREATE INDEX loop_place_latest_of_kind ON loop_place (agent_id, kind, name, seq DESC);
