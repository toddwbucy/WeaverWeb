-- **The hooks' door** (Spec 2.17; the operator's rulings of 2026-12-12 and of
-- 2026-12-22): an outside coding session, the operator's own Claude Code,
-- asks Weaver Web through one socket, as the person its uid maps to.
--
-- **The audit's fifth method for a person, `hooks`**: an ask through the
-- door, the person named by the peer's uid alone. The session's identifier
-- is Claude Code's claim, kept beside the person as an unverified claim in a
-- column of its own, `claimed_session`, as the host's `--author` is kept in
-- `claimed_author`; only a `hooks` record carries one. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule. Records written before
-- this migration carry no claim and stand under both checks.
ALTER TABLE audit ADD COLUMN claimed_session TEXT;
ALTER TABLE audit DROP CONSTRAINT audit_principal_and_method_agree;
ALTER TABLE audit ADD CONSTRAINT audit_principal_and_method_agree CHECK (
  principal IS NOT NULL AND method IS NOT NULL AND (
    (principal = 'person' AND person_id IS NOT NULL
      AND method IN ('session', 'enrollment token', 'passkey assertion', 'sign-in token',
                     'hooks'))
    OR (principal = 'server' AND person_id IS NULL AND method = 'server')
    OR (principal = 'host' AND person_id IS NULL AND method = 'host')
  )
);
ALTER TABLE audit ADD CONSTRAINT audit_only_a_hooks_ask_claims_a_session CHECK (
  claimed_session IS NULL
  OR (method IS NOT NULL AND method = 'hooks' AND length(claimed_session) BETWEEN 1 AND 128)
);
CREATE INDEX audit_by_claimed_session ON audit (claimed_session, target_id, at)
  WHERE claimed_session IS NOT NULL;

-- **One path holds an agent: `column` or `hooks`** (Spec 2.17; the Planner's
-- answer of 2026-12-12). One append-only row per switch, after its first
-- record in the audit, numbered within its agent; the newest holds, and an
-- agent with none is held by the column. Agents registered before this
-- migration have none, and so are the column's, as they were.
CREATE TABLE agent_path (
  agent_id TEXT NOT NULL REFERENCES agent (agent_id),
  version BIGINT NOT NULL CHECK (version IS NOT NULL AND version >= 1),
  path TEXT NOT NULL CHECK (path IS NOT NULL AND path IN ('column', 'hooks')),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  first_record audit_id NOT NULL UNIQUE,
  set_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (agent_id, version)
);

-- **A hooks turn's provenance is the server's own listing** (Spec 2.17; the
-- Planner's answer of 2026-12-12: "the session's word is never the record").
-- One append-only row per listing that differs from the agent's last one:
-- the files added, changed and removed, each a JSON array of
-- `{path, owner, size, sha256}` (`sha256` null where the file was named
-- unhashed or unreadable), and the whole listing it was taken as, which the
-- next listing is compared with. `cut` where the listing passed its bound.
-- `asked` is the ask the listing was taken at, `brief` or `turn_ended`; the
-- session's identifier is its claim, as on the audit.
CREATE TABLE hooks_turn (
  turn_id BIGSERIAL PRIMARY KEY,
  agent_id TEXT NOT NULL REFERENCES agent (agent_id),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  claimed_session TEXT NOT NULL
    CHECK (claimed_session IS NOT NULL AND length(claimed_session) BETWEEN 1 AND 128),
  asked TEXT NOT NULL CHECK (asked IS NOT NULL AND asked IN ('brief', 'turn_ended')),
  first_record audit_id NOT NULL,
  cut BOOLEAN NOT NULL,
  added JSONB NOT NULL CHECK (added IS NOT NULL AND jsonb_typeof(added) = 'array'),
  changed JSONB NOT NULL CHECK (changed IS NOT NULL AND jsonb_typeof(changed) = 'array'),
  removed JSONB NOT NULL CHECK (removed IS NOT NULL AND jsonb_typeof(removed) = 'array'),
  listing JSONB NOT NULL CHECK (listing IS NOT NULL AND jsonb_typeof(listing) = 'array'),
  listed_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX hooks_turn_by_agent ON hooks_turn (agent_id, turn_id);

CREATE FUNCTION hooks_rows_are_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'the hooks'' rows are append-only: % on % is refused',
    TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER agent_path_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON agent_path
  FOR EACH ROW EXECUTE FUNCTION hooks_rows_are_append_only();
CREATE TRIGGER agent_path_refuses_truncate
  BEFORE TRUNCATE ON agent_path
  FOR EACH STATEMENT EXECUTE FUNCTION hooks_rows_are_append_only();
CREATE TRIGGER hooks_turn_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON hooks_turn
  FOR EACH ROW EXECUTE FUNCTION hooks_rows_are_append_only();
CREATE TRIGGER hooks_turn_refuses_truncate
  BEFORE TRUNCATE ON hooks_turn
  FOR EACH STATEMENT EXECUTE FUNCTION hooks_rows_are_append_only();
