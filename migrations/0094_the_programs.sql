-- **A program that talks to an agent** (Spec 2.18; the operator's approval of
-- 2026-12-30). A person's program sends messages to one agent and reads the
-- replies, by a key of its own, and does nothing else.
--
-- **What it does to stored rows.** Two tables are new. The audit's checks take
-- one more principal, one more target kind and one more column, and refuse
-- nothing they took, so every stored record still meets them. **Each CHECK is
-- false, never unknown, on a missing value**, 0014's rule.
CREATE DOMAIN program_id AS TEXT CHECK (VALUE ~ '^pg-[0-9a-f]{16}$');

-- **A program's entry.** Its key is kept as its digest alone, and a new key
-- takes the old one's place, so one key at most is known. An ended entry
-- stays, with its numbers, and never works again.
CREATE TABLE program (
  program_id program_id PRIMARY KEY CHECK (program_id IS NOT NULL),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  owner person_id NOT NULL REFERENCES person (person_id),
  name TEXT NOT NULL CHECK (name IS NOT NULL AND length(name) BETWEEN 1 AND 64),
  name_key TEXT NOT NULL CHECK (name_key IS NOT NULL AND length(name_key) >= 1),
  key_digest TEXT NOT NULL UNIQUE
    CHECK (key_digest IS NOT NULL AND key_digest ~ '^[0-9a-f]{64}$'),
  -- How many messages it may send in one day in UTC.
  day_most INTEGER NOT NULL
    CHECK (day_most IS NOT NULL AND day_most BETWEEN 1 AND 100000),
  made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  key_made_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  ended_at TIMESTAMPTZ,
  ended_by person_id REFERENCES person (person_id),
  version BIGINT NOT NULL DEFAULT 1 CHECK (version IS NOT NULL AND version >= 1),
  CONSTRAINT program_an_end_names_who CHECK ((ended_at IS NULL) = (ended_by IS NULL))
);
-- Two that stand on one agent never share a name, since a talk's page names a
-- program by it.
CREATE UNIQUE INDEX program_one_of_a_name ON program (agent_id, name_key)
  WHERE ended_at IS NULL;

-- **A message of a program**, by the number it gave: the run it was meant for,
-- its text's digest and length, and what came of it. **Neither the text nor
-- the reply is kept here**: both are read from the agent's trace. `why` is a
-- sentence for a person.
CREATE TABLE program_message (
  program_id program_id NOT NULL REFERENCES program (program_id),
  number BIGINT NOT NULL
    CHECK (number IS NOT NULL AND number BETWEEN 1 AND 9007199254740991),
  run TEXT NOT NULL CHECK (
    run IS NOT NULL AND octet_length(run) BETWEEN 1 AND 256
    AND run !~ '[\x01-\x1f\x7f-\x9f]'
  ),
  text_sha256 TEXT NOT NULL
    CHECK (text_sha256 IS NOT NULL AND text_sha256 ~ '^[0-9a-f]{64}$'),
  text_bytes INTEGER NOT NULL CHECK (text_bytes IS NOT NULL AND text_bytes >= 1),
  first_record audit_id NOT NULL UNIQUE,
  turn TEXT CHECK (
    turn IS NULL
    OR (octet_length(turn) BETWEEN 1 AND 256 AND turn !~ '[\x01-\x1f\x7f-\x9f]')
  ),
  state TEXT NOT NULL DEFAULT 'waiting' CHECK (
    state IS NOT NULL
    AND state IN ('waiting', 'answered', 'no_reply', 'stopped', 'refused', 'not_known')
  ),
  why TEXT CHECK (why IS NULL OR length(why) BETWEEN 1 AND 1024),
  -- What cut the reply short, by the gate's own word, none for a whole one.
  cut TEXT CHECK (cut IS NULL OR (cut IN ('length', 'capacity') AND state = 'answered')),
  sent_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  ended_at TIMESTAMPTZ,
  PRIMARY KEY (program_id, number),
  -- A state that can still change has no end.
  CONSTRAINT program_message_an_end_has_its_time CHECK (
    (state IN ('waiting', 'not_known')) = (ended_at IS NULL)
  )
);
-- **One message at a time.**
CREATE UNIQUE INDEX program_message_one_under_way ON program_message (program_id)
  WHERE state = 'waiting';
-- The day's count, and a turn's program for the pages that say who typed.
CREATE INDEX program_message_by_day ON program_message (program_id, sent_at);
CREATE INDEX program_message_by_turn ON program_message (run, turn) WHERE turn IS NOT NULL;
-- The few whose turn is not known, which each of those pages asks for too.
CREATE INDEX program_message_open ON program_message (program_id)
  WHERE turn IS NULL AND state IN ('waiting', 'not_known');

-- **The audit's fourth principal, `program`**: a message through its key. Its
-- owner is the record's person, and the program stands beside. An outcome
-- names its first, which holds the program, as a hooks ask's claim is held.
ALTER TABLE audit ADD COLUMN program_id program_id;
ALTER TABLE audit DROP CONSTRAINT audit_principal_and_method_agree;
ALTER TABLE audit ADD CONSTRAINT audit_principal_and_method_agree CHECK (
  principal IS NOT NULL AND method IS NOT NULL AND (
    (principal = 'person' AND person_id IS NOT NULL
      AND method IN ('session', 'enrollment token', 'passkey assertion', 'sign-in token',
                     'hooks'))
    OR (principal = 'program' AND person_id IS NOT NULL AND method = 'program key'
      AND (program_id IS NOT NULL OR answers IS NOT NULL))
    OR (principal = 'server' AND person_id IS NULL AND method = 'server')
    OR (principal = 'host' AND person_id IS NULL AND method = 'host')
  )
);
ALTER TABLE audit ADD CONSTRAINT audit_only_a_program_names_a_program CHECK (
  program_id IS NULL OR (principal IS NOT NULL AND principal = 'program')
);

-- **`program` joins the target kinds**: its making, its new key, its day's
-- count and its end, each a person's act.
ALTER TABLE audit
  DROP CONSTRAINT audit_a_target_is_a_known_kind,
  ADD CONSTRAINT audit_a_target_is_a_known_kind CHECK (
    target_kind IS NOT NULL
    AND target_kind IN (
      'authority', 'agent', 'person', 'grant', 'role', 'passkey', 'alert', 'declaration',
      'hugging_face', 'model_pull', 'setup', 'ssh_key', 'ask', 'loop', 'object', 'sketch',
      'place', 'turn', 'app_prompt', 'claude_mode', 'wire', 'removal', 'undo', 'proposal',
      'system_prompt', 'state_entry', 'state_draft', 'state_held', 'schema',
      'schema_version', 'state_row', 'state_import', 'program'
    )
  ),
  ADD CONSTRAINT audit_a_program_target_names_its_row CHECK (
    target_kind IS NOT NULL AND (
      target_kind <> 'program'
      OR (target_id IS NOT NULL AND target_id ~ '^pg-[0-9a-f]{16}$')
    )
  );
