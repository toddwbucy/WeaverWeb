-- **The trace's two settings for each agent** (Spec 7.11, sub-act D1 of the
-- catch's settings): the operator's values, which the server asks of the
-- agent's service as `trace_full`, and what the service last answered,
-- kept beside them. One row per agent, made by its first ask or its first
-- change, and never removed. Each CHECK is false, never unknown, on a
-- missing value, 0014's rule.
CREATE TABLE trace_setting (
  agent_id agent_id PRIMARY KEY CHECK (agent_id IS NOT NULL) REFERENCES agent (agent_id),
  -- **The operator's values**, each none where no person set it: the
  -- setting when the buffer fills, and the size. `version` moves with each
  -- change a person writes, which names its author, time and first record,
  -- 0019's rule for an audit record: the identity's shape and no foreign
  -- key, so the audit's own guard answers a truncation.
  on_full TEXT CHECK (on_full IS NULL OR on_full IN ('hold', 'mark_gap')),
  buffer BIGINT CHECK (buffer IS NULL OR buffer >= 33554432),
  version BIGINT NOT NULL DEFAULT 0 CHECK (version IS NOT NULL AND version >= 0),
  set_by person_id REFERENCES person (person_id),
  set_at TIMESTAMPTZ,
  set_record audit_id,
  -- **The last ask**: its first record and its time.
  asked_record audit_id,
  asked_at TIMESTAMPTZ,
  -- **The last answer**, kept through a refusal or an ask not confirmed:
  -- the setting in force, the size held for the next run and the ceiling.
  answered_on_full TEXT CHECK (answered_on_full IS NULL OR answered_on_full IN ('hold', 'mark_gap')),
  answered_buffer BIGINT CHECK (answered_buffer IS NULL OR answered_buffer >= 33554432),
  answered_ceiling BIGINT CHECK (answered_ceiling IS NULL OR answered_ceiling >= 33554432),
  answered_at TIMESTAMPTZ,
  -- **The last ask's outcome**: answered, refused (with the word and the
  -- ceiling a `buffer_refused` names), or not confirmed (no answer came),
  -- with the ask it was of and its time.
  outcome TEXT CHECK (outcome IS NULL OR outcome IN ('answered', 'refused', 'unconfirmed')),
  outcome_record audit_id,
  outcome_at TIMESTAMPTZ,
  refused_word TEXT CHECK (refused_word IS NULL OR refused_word ~ '^[a-z_]{1,64}$'),
  refused_ceiling BIGINT CHECK (refused_ceiling IS NULL OR refused_ceiling >= 0),
  CONSTRAINT trace_setting_a_change_names_its_author CHECK (
    (version = 0) = (set_at IS NULL)
    AND (set_at IS NULL) = (set_by IS NULL)
    AND (set_at IS NULL) = (set_record IS NULL)
  ),
  CONSTRAINT trace_setting_an_ask_names_its_record CHECK (
    (asked_at IS NULL) = (asked_record IS NULL)
  ),
  CONSTRAINT trace_setting_an_answer_is_whole CHECK (
    (answered_at IS NULL) = (answered_on_full IS NULL)
    AND (answered_at IS NULL) = (answered_buffer IS NULL)
    AND (answered_at IS NULL) = (answered_ceiling IS NULL)
    AND (answered_at IS NULL OR answered_buffer <= answered_ceiling)
  ),
  CONSTRAINT trace_setting_an_outcome_names_its_ask CHECK (
    (outcome IS NULL) = (outcome_at IS NULL)
    AND (outcome IS NULL) = (outcome_record IS NULL)
    AND (outcome IS NOT DISTINCT FROM 'refused') = (refused_word IS NOT NULL)
    AND (refused_ceiling IS NULL OR refused_word IS NOT NULL)
    AND (outcome IS DISTINCT FROM 'answered' OR answered_at IS NOT NULL)
  )
);

-- **No row is removed**, by 0080's own refusal.
CREATE TRIGGER trace_setting_refuses_delete
  BEFORE DELETE ON trace_setting
  FOR EACH ROW EXECUTE FUNCTION trace_catalog_keeps_its_rows();
CREATE TRIGGER trace_setting_refuses_truncate
  BEFORE TRUNCATE ON trace_setting
  FOR EACH STATEMENT EXECUTE FUNCTION trace_catalog_keeps_its_rows();
