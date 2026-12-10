-- **The model's check, kept against the tuple, and the load it gates**
-- (Spec 6.2 and 7.6; the operator's ruling of 2026-12-10, Q2;
-- `weaver-admin-operator-contract` section 8.13 at WeaverAgent main
-- `29021b0f`, where pull request 750 merged).
--
-- Three parts: the check's line in the roles' vocabulary and in an
-- unedited `operator`; one append-only row per check's outcome; and the
-- agent row's record of its first load, which the load's gate reads.

-- **`check-model` joins the vocabulary**, and the seeded `operator` takes
-- it where it still holds exactly 0051's lines. An `operator` an admin has
-- edited is left as it stands, and `observer` never takes it: the check
-- reads every byte of the base as root, which is an operator's act.
ALTER TABLE role DROP CONSTRAINT role_verbs_are_the_vocabulary;
ALTER TABLE role ADD CONSTRAINT role_verbs_are_the_vocabulary CHECK (
  verbs IS NOT NULL
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points',
                     'check-model']::TEXT[]
);

UPDATE role
SET verbs = ARRAY['show', 'validate', 'load', 'unload', 'stop',
                  'save-point', 'restore', 'force-unload', 'turn',
                  'install-loop', 'read-loop',
                  'seed', 'read-prompt', 'list-save-points',
                  'check-model']::TEXT[],
    version = version + 1
WHERE name = 'operator'
  AND verbs @> ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points']::TEXT[]
  AND verbs <@ ARRAY['show', 'validate', 'load', 'unload', 'stop',
                     'save-point', 'restore', 'force-unload', 'turn',
                     'install-loop', 'read-loop',
                     'seed', 'read-prompt', 'list-save-points']::TEXT[];

-- **One row per check's outcome**, keyed by the ask's first record in the
-- audit, by its identity's shape alone, as `prompt_install` is (0051): a
-- key into the audit would make its TRUNCATE fail on the key before its
-- trigger refuses it. The tuple is named by its shape alone for the same
-- reason: `deployment_tuple`'s TRUNCATE is refused by its trigger (0029),
-- and a key into it would refuse it first. The latest row of a tuple
-- stands.
--
-- `kind` is admin's answer where admin answered, and the server's word
-- where it did not: `refused` for any other refusal of admin's or of
-- admin-con's (`busy`, `not_granted`, `not_started`, ...), named in
-- `refusal`; `fault` for a fault; `unknown` where the answer never came.
CREATE TABLE model_check (
  first_record audit_id PRIMARY KEY CHECK (first_record IS NOT NULL),
  tuple_id TEXT NOT NULL CHECK (tuple_id ~ '^dt-[0-9a-f]{16}$'),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  person_id person_id NOT NULL REFERENCES person (person_id),
  asked_at TIMESTAMPTZ NOT NULL,
  answered_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  exit_code INTEGER,
  kind TEXT NOT NULL CHECK (
    kind IS NOT NULL AND kind IN (
      'model_checked', 'model_mismatch', 'model_unread', 'refused', 'fault', 'unknown'
    )
  ),
  file_type TEXT CHECK (file_type IN ('bf16', 'f16', 'q8_0')),
  files BIGINT CHECK (files >= 1),
  artifact TEXT CHECK (octet_length(artifact) BETWEEN 1 AND 4096),
  mismatch TEXT CHECK (mismatch IN ('file-type', 'base-sha256')),
  declared TEXT CHECK (octet_length(declared) BETWEEN 1 AND 4096),
  found TEXT CHECK (octet_length(found) BETWEEN 1 AND 4096),
  path TEXT CHECK (octet_length(path) BETWEEN 1 AND 4096),
  reason TEXT CHECK (octet_length(reason) BETWEEN 1 AND 4096),
  refusal TEXT CHECK (octet_length(refusal) BETWEEN 1 AND 4096),
  CONSTRAINT model_check_members_are_its_kinds CHECK (
    kind IS NOT NULL AND (
      (kind = 'model_checked' AND exit_code IS NOT DISTINCT FROM 0
        AND num_nonnulls(file_type, files, artifact) = 3
        AND num_nonnulls(mismatch, declared, found, path, reason, refusal) = 0)
      OR (kind = 'model_mismatch' AND exit_code IS NOT DISTINCT FROM 1
        AND num_nonnulls(mismatch, declared, found, path) = 4
        AND num_nonnulls(file_type, files, artifact, reason, refusal) = 0)
      OR (kind = 'model_unread' AND exit_code IS NOT DISTINCT FROM 1
        AND num_nonnulls(path, reason) = 2
        AND num_nonnulls(file_type, files, artifact, mismatch, declared, found, refusal) = 0)
      OR (kind IN ('refused', 'fault', 'unknown')
        AND refusal IS NOT NULL
        AND num_nonnulls(file_type, files, artifact, mismatch, declared, found, path, reason) = 0)
    )
  )
);

CREATE INDEX model_check_by_tuple ON model_check (tuple_id, answered_at DESC);

CREATE FUNCTION model_check_is_append_only() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'a model check''s record is append-only: % on % is refused', TG_OP, TG_TABLE_NAME;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER model_check_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON model_check
  FOR EACH ROW EXECUTE FUNCTION model_check_is_append_only();
CREATE TRIGGER model_check_refuses_truncate
  BEFORE TRUNCATE ON model_check
  FOR EACH STATEMENT EXECUTE FUNCTION model_check_is_append_only();

-- **The agent row records its first load** (Spec 6.2, rule B): the first
-- `load` the gate admitted that admin answered at exit 0, as the audit's
-- outcome `ok` names it, kept and never cleared. A load state alone records
-- nothing: a load made at the box's console, standing when the server
-- reconnects or not, leaves the agent held until a check passes, and is not
-- stopped. The load's gate holds no agent whose row records one, so no
-- deployment that ran before this act, which the statement after the
-- triggers fills, is stopped by it.
ALTER TABLE agent ADD COLUMN first_loaded_at TIMESTAMPTZ;

CREATE FUNCTION agent_keeps_its_first_load() RETURNS trigger AS $$
BEGIN
  IF OLD.first_loaded_at IS NOT NULL THEN
    NEW.first_loaded_at := OLD.first_loaded_at;
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER agent_keeps_its_first_load
  BEFORE UPDATE ON agent
  FOR EACH ROW EXECUTE FUNCTION agent_keeps_its_first_load();

-- Only the server's held ask writes a `load` and its outcome: no other
-- writer of the audit names that action, and the ask passed the gate.
CREATE FUNCTION audit_records_an_agents_first_load() RETURNS trigger AS $$
BEGIN
  UPDATE agent SET first_loaded_at = NEW.at
  WHERE agent_id = NEW.target_id AND first_loaded_at IS NULL;
  RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER audit_records_an_agents_first_load
  AFTER INSERT ON audit
  FOR EACH ROW
  WHEN (NEW.action = 'load' AND NEW.outcome = 'ok' AND NEW.target_kind = 'agent')
  EXECUTE FUNCTION audit_records_an_agents_first_load();

-- **The rows standing now**: one whose state is loaded now, and one whose
-- `load` admin answered at exit 0 at any time, as the audit's outcome `ok`
-- names it, at the earlier of the two.
UPDATE agent a
SET first_loaded_at = least(
  CASE WHEN a.load_state IN ('idle', 'active') THEN COALESCE(a.load_state_at, now()) END,
  (SELECT min(o.at) FROM audit f JOIN audit o ON o.answers = f.audit_id
   WHERE f.target_kind = 'agent' AND f.target_id = a.agent_id
     AND f.action = 'load' AND o.outcome = 'ok')
)
WHERE a.load_state IN ('idle', 'active')
   OR EXISTS (
     SELECT 1 FROM audit f JOIN audit o ON o.answers = f.audit_id
     WHERE f.target_kind = 'agent' AND f.target_id = a.agent_id
       AND f.action = 'load' AND o.outcome = 'ok'
   );
