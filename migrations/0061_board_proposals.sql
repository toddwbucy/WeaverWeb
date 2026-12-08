-- **A diagram Claude Code proposes, and what a person does with it** (Spec
-- 2.16 and 6.3, the board as the agent's business process, child 7, of
-- 2026-12-08).
--
-- **A proposal is the turn's own**: where a turn's run wrote the one named
-- file of a proposed diagram (`proposed-diagram.json`, in the agent's
-- folder), the server reads it at the turn's end and, where it is of the
-- shape, keeps it here in its one spelling, one row for the turn, with the
-- turn's end in the same transaction (the follow's act). A file not of the
-- shape is kept as nothing. The board draws a standing proposal over the
-- drawing as a hatched layer marked as Claude Code's, never as a person's.
--
-- **A person's act on it** is a row of `loop_proposal_act`: the whole
-- proposal or one piece of it (a step by its name, a wire by its place in
-- the proposal) accepted, or the whole proposal discarded. What an accept
-- writes is the person's own acts, a drawn card, its place and each wire,
-- each row naming the proposal it came from in the new `proposal_id`
-- column, so an undo walks them back one by one as any other act.
--
-- **The audit holds the act** by its row's `pa-` identity, target kind
-- `proposal`.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE loop_proposal (
  proposal_id TEXT PRIMARY KEY CHECK (
    proposal_id IS NOT NULL AND proposal_id ~ '^pd-[0-9a-f]{16}$'
  ),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  turn_id TEXT NOT NULL UNIQUE REFERENCES claude_turn (turn_id),
  body TEXT NOT NULL CHECK (body IS NOT NULL AND octet_length(body) BETWEEN 2 AND 16384),
  body_sha256 TEXT NOT NULL,
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY,
  CONSTRAINT loop_proposal_body_digest CHECK (
    body_sha256 IS NOT NULL
    AND body_sha256 = encode(sha256(convert_to(body, 'UTF8')), 'hex')
  )
);

CREATE INDEX loop_proposal_of_agent ON loop_proposal (agent_id, seq DESC);

CREATE TABLE loop_proposal_act (
  act_id TEXT PRIMARY KEY CHECK (act_id IS NOT NULL AND act_id ~ '^pa-[0-9a-f]{16}$'),
  proposal_id TEXT NOT NULL REFERENCES loop_proposal (proposal_id),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  -- **What it took**: the whole, a step by its name, or a wire by its
  -- place in the proposal, from 1.
  piece TEXT NOT NULL CHECK (
    piece IS NOT NULL AND (
      piece = 'all'
      OR piece ~ '^step:[a-z][a-z0-9_]{0,63}$'
      OR piece ~ '^wire:[1-9][0-9]{0,1}$'
    )
  ),
  act TEXT NOT NULL CHECK (act IS NOT NULL AND act IN ('accepted', 'discarded')),
  acted_by TEXT NOT NULL REFERENCES person (person_id),
  acted_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  seq BIGINT GENERATED ALWAYS AS IDENTITY,
  CONSTRAINT loop_proposal_act_discards_the_whole CHECK (
    act IS NOT NULL AND piece IS NOT NULL AND (act <> 'discarded' OR piece = 'all')
  )
);

CREATE INDEX loop_proposal_act_of_proposal ON loop_proposal_act (proposal_id, seq);

-- **A proposal and an act on it are never changed or removed.**
CREATE FUNCTION loop_proposal_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the board''s proposals and the acts on them are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_proposal_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_proposal
  FOR EACH ROW EXECUTE FUNCTION loop_proposal_is_append_only();

CREATE TRIGGER loop_proposal_refuses_truncate
  BEFORE TRUNCATE ON loop_proposal
  FOR EACH STATEMENT EXECUTE FUNCTION loop_proposal_is_append_only();

CREATE TRIGGER loop_proposal_act_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON loop_proposal_act
  FOR EACH ROW EXECUTE FUNCTION loop_proposal_is_append_only();

CREATE TRIGGER loop_proposal_act_refuses_truncate
  BEFORE TRUNCATE ON loop_proposal_act
  FOR EACH STATEMENT EXECUTE FUNCTION loop_proposal_is_append_only();

-- **What an accept writes names the proposal it came from**; a person's
-- own drawing names none.
ALTER TABLE loop_sketch ADD COLUMN proposal_id TEXT REFERENCES loop_proposal (proposal_id);
ALTER TABLE loop_place ADD COLUMN proposal_id TEXT REFERENCES loop_proposal (proposal_id);
ALTER TABLE loop_wire ADD COLUMN proposal_id TEXT REFERENCES loop_proposal (proposal_id);

-- **The audit's targets gain the act on a proposal**, by its row's `pa-`
-- identity. The list keeps every kind it held, `0060`'s among them.
ALTER TABLE audit DROP CONSTRAINT audit_a_target_is_a_known_kind;
ALTER TABLE audit
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo', 'proposal'
    )
  ),
  ADD CONSTRAINT audit_a_proposal_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'proposal'
      OR (target_id IS NOT NULL AND target_id ~ '^pa-[0-9a-f]{16}$')
    )
  );
