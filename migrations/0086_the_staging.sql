-- **A session stages, and a person installs** (Spec 2.17; the operator's
-- ruling of 2026-12-24). A coding session through the hooks' door saves a
-- loop and stages its install or its removal as a request; a person's
-- Install or Remove on the agent page carries it out, or a person dismisses
-- it. One row per request: its kind, the loop's name, for an install the cap
-- and the saved version, the person the uid mapped, the session's claim and
-- the staging's first record; and its one end, written once with its time
-- and what ended it. **One request of an agent and a loop name is open at a
-- time, whatever its kind**, held by the partial unique index below. Every
-- request ends exactly once and is kept; it holds no text, an install's
-- text being the saved version's.
--
-- **What it does to stored rows.** Nothing stored is a request, since none
-- stands before this migration. `loop_install` and `laid_loop_removal` each
-- gain `request_id`, null on every row kept before, so a stored try reads as
-- one from the loops' forms, which name no request. No stored row is
-- rewritten. **Each CHECK is false, never unknown, on a missing value**,
-- 0014's rule.

CREATE DOMAIN loop_request_id AS TEXT CHECK (VALUE ~ '^lq-[0-9a-f]{16}$');

CREATE TABLE loop_request (
  request_id loop_request_id PRIMARY KEY CHECK (request_id IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  kind TEXT NOT NULL CHECK (kind IS NOT NULL AND kind IN ('install', 'removal')),
  name TEXT NOT NULL CHECK (
    name IS NOT NULL AND name ~ '^[a-z0-9-]{1,64}$' AND name <> 'wires'
  ),
  -- An install's cap and saved version; a removal names neither.
  max_decodes INTEGER CHECK (max_decodes BETWEEN 1 AND 63),
  loop_id TEXT CHECK (loop_id ~ '^lp-[0-9a-f]{16}$'),
  person_id person_id NOT NULL REFERENCES person (person_id),
  claimed_session TEXT NOT NULL CHECK (
    claimed_session IS NOT NULL AND claimed_session ~ '^[A-Za-z0-9-]{1,128}$'
  ),
  -- The staging's first record in the audit, by its identity's shape alone,
  -- as `loop_install` names its own: no key into the audit.
  first_record audit_id NOT NULL UNIQUE CHECK (first_record IS NOT NULL),
  staged_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  -- Its one end. `ended_by` is the first record of what ended it: the try
  -- recorded `ok`, the Dismiss, the withdrawal, the switch or the
  -- retirement; `replaced_by` the request that replaced it.
  ended TEXT CHECK (
    ended IN ('installed', 'removed', 'dismissed', 'withdrawn', 'replaced', 'dropped')
  ),
  ended_at TIMESTAMPTZ,
  ended_by audit_id,
  replaced_by loop_request_id REFERENCES loop_request (request_id)
    DEFERRABLE INITIALLY DEFERRED,
  CHECK (
    (kind IS NOT NULL AND kind = 'install' AND max_decodes IS NOT NULL AND loop_id IS NOT NULL)
    OR (kind IS NOT NULL AND kind = 'removal' AND max_decodes IS NULL AND loop_id IS NULL)
  ),
  CHECK (
    (ended IS NULL AND ended_at IS NULL AND ended_by IS NULL AND replaced_by IS NULL)
    OR (ended IS NOT NULL AND ended = 'replaced' AND ended_at IS NOT NULL
        AND ended_by IS NULL AND replaced_by IS NOT NULL)
    OR (ended IS NOT NULL AND ended <> 'replaced' AND ended_at IS NOT NULL
        AND ended_by IS NOT NULL AND replaced_by IS NULL)
  ),
  -- An install ends `installed` and a removal `removed`, never the other.
  CHECK (
    ended IS NULL
    OR (ended <> 'installed' AND ended <> 'removed')
    OR (kind IS NOT NULL AND ended = 'installed' AND kind = 'install')
    OR (kind IS NOT NULL AND ended = 'removed' AND kind = 'removal')
  )
);

CREATE UNIQUE INDEX loop_request_one_open ON loop_request (agent_id, name)
  WHERE ended IS NULL;
CREATE INDEX loop_request_of_agent ON loop_request (agent_id, staged_at DESC);
CREATE INDEX loop_request_ended ON loop_request (agent_id, ended_at)
  WHERE ended IS NOT NULL;

-- **An install request names a saved version of its agent's**, as an
-- install's record does (migration `0045`).
CREATE FUNCTION loop_request_names_a_saved_version() RETURNS trigger AS $$
BEGIN
  IF NEW.kind = 'install' AND NOT EXISTS (
    SELECT 1 FROM agent_loop WHERE loop_id = NEW.loop_id AND agent_id = NEW.agent_id
  ) THEN
    RAISE EXCEPTION 'an install request names a saved version: % is no version of %',
      NEW.loop_id, NEW.agent_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_request_names_a_saved_version
  BEFORE INSERT ON loop_request
  FOR EACH ROW EXECUTE FUNCTION loop_request_names_a_saved_version();

-- **A request is written once and ended once**: no delete and no truncate,
-- and an update only of an open request's end, every other member kept.
CREATE FUNCTION loop_request_ends_once() RETURNS trigger AS $$
BEGIN
  IF TG_OP <> 'UPDATE' THEN
    RAISE EXCEPTION 'a staged request is kept: % on loop_request is refused', TG_OP;
  END IF;
  IF OLD.ended IS NOT NULL THEN
    RAISE EXCEPTION 'request % ended % already, and its end is never written again',
      OLD.request_id, OLD.ended;
  END IF;
  IF NEW.ended IS NULL
     OR NEW.request_id IS DISTINCT FROM OLD.request_id
     OR NEW.agent_id IS DISTINCT FROM OLD.agent_id
     OR NEW.kind IS DISTINCT FROM OLD.kind
     OR NEW.name IS DISTINCT FROM OLD.name
     OR NEW.max_decodes IS DISTINCT FROM OLD.max_decodes
     OR NEW.loop_id IS DISTINCT FROM OLD.loop_id
     OR NEW.person_id IS DISTINCT FROM OLD.person_id
     OR NEW.claimed_session IS DISTINCT FROM OLD.claimed_session
     OR NEW.first_record IS DISTINCT FROM OLD.first_record
     OR NEW.staged_at IS DISTINCT FROM OLD.staged_at THEN
    RAISE EXCEPTION 'an update of request % writes its end and nothing else', OLD.request_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_request_ends_once
  BEFORE UPDATE OR DELETE ON loop_request
  FOR EACH ROW EXECUTE FUNCTION loop_request_ends_once();

CREATE TRIGGER loop_request_refuses_truncate
  BEFORE TRUNCATE ON loop_request
  FOR EACH STATEMENT EXECUTE FUNCTION loop_request_ends_once();

-- **Every try names its request** (Spec 2.17): an install's record and a
-- removal's record gain the request a person's Install or Remove was asked
-- from, written with the try's first record before its frame. Null on every
-- row kept before and on a try from the loops' forms. **A try names a
-- request of its own agent and kind whose stored fields it asks**: an
-- install the request's version, name and cap; a removal its name.
ALTER TABLE loop_install ADD COLUMN request_id loop_request_id REFERENCES loop_request (request_id);
ALTER TABLE laid_loop_removal
  ADD COLUMN request_id loop_request_id REFERENCES loop_request (request_id);

-- One function a table, since PL/pgSQL plans each expression against the
-- row type of the table that fired it, and the removal's row has no version.
CREATE FUNCTION an_install_asks_its_requests_fields() RETURNS trigger AS $$
BEGIN
  IF NEW.request_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM loop_request
    WHERE request_id = NEW.request_id AND agent_id = NEW.agent_id AND kind = 'install'
      AND loop_id = NEW.loop_id AND name = NEW.name AND max_decodes = NEW.max_decodes
  ) THEN
    RAISE EXCEPTION 'an install from request % asks its stored version, name and cap',
      NEW.request_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE FUNCTION a_removal_asks_its_requests_fields() RETURNS trigger AS $$
BEGIN
  IF NEW.request_id IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM loop_request
    WHERE request_id = NEW.request_id AND agent_id = NEW.agent_id AND kind = 'removal'
      AND name = NEW.name
  ) THEN
    RAISE EXCEPTION 'a removal from request % asks its stored name', NEW.request_id;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_install_asks_its_requests_fields
  BEFORE INSERT ON loop_install
  FOR EACH ROW EXECUTE FUNCTION an_install_asks_its_requests_fields();

CREATE TRIGGER laid_loop_removal_asks_its_requests_fields
  BEFORE INSERT ON laid_loop_removal
  FOR EACH ROW EXECUTE FUNCTION a_removal_asks_its_requests_fields();

CREATE INDEX loop_install_of_request ON loop_install (request_id) WHERE request_id IS NOT NULL;
CREATE INDEX laid_loop_removal_of_request ON laid_loop_removal (request_id)
  WHERE request_id IS NOT NULL;

-- **A retirement drops the agent's open requests in its own write** (Spec
-- 2.17), the host's and the web's alike: an update that leaves a row with
-- no live plane, where it had one, ends every open request of the agent
-- `dropped`, naming the retirement's first record, which the write names in
-- its transaction as `weaver.retiring_record`. **A retirement that names no
-- record and would leave a request open is refused**, so no writer of the
-- register can retire an agent past its requests unnamed.
CREATE FUNCTION loop_request_dropped_at_retirement() RETURNS trigger AS $$
DECLARE
  named TEXT := NULLIF(current_setting('weaver.retiring_record', true), '');
BEGIN
  IF EXISTS (SELECT 1 FROM loop_request WHERE agent_id = NEW.agent_id AND ended IS NULL) THEN
    IF named IS NULL THEN
      RAISE EXCEPTION 'the retirement of % names no first record, so its staged requests would stay open',
        NEW.agent_id;
    END IF;
    UPDATE loop_request
    SET ended = 'dropped', ended_at = clock_timestamp(), ended_by = named::audit_id
    WHERE agent_id = NEW.agent_id AND ended IS NULL;
  END IF;
  RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER loop_request_dropped_at_retirement
  AFTER UPDATE OF gate_state, admin_state ON agent
  FOR EACH ROW
  WHEN ((OLD.gate_state = 'live' OR OLD.admin_state = 'live')
        AND NEW.gate_state <> 'live' AND NEW.admin_state <> 'live')
  EXECUTE FUNCTION loop_request_dropped_at_retirement();
