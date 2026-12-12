-- **A draft written by a person** (Spec 2.16, 6.3; the operator's ruling 3
-- of 2026-12-12): a person can open any drawn step's or object's draft pair
-- on the Loop page, edit one line or replace all of it, save it to the
-- agent's folder in the drafts folder, and run its test. Code written by
-- hand and code written by Claude Code are the same files.
--
-- **`write`, an ask of weaver-claude's**, is recorded as every ask is
-- (migration `0040`): its row names the agent, the path, what the page
-- showed (`expected`, a SHA-256 or `absent`), and the SHA-256 and size of
-- the text sent. The text itself is in no record, as a turn's is not. No
-- row stored before this migration is a write, and each reads as it did.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

ALTER TABLE claude_ask DROP CONSTRAINT claude_ask_ask_check;
ALTER TABLE claude_ask
  ADD CONSTRAINT claude_ask_ask_check CHECK (
    ask IS NOT NULL AND ask IN (
      'send', 'run', 'read', 'write', 'missing', 'memory', 'stop', 'credential_set',
      'credential_check', 'credential_clear', 'credential_status', 'test'
    )
  );

ALTER TABLE claude_ask
  ADD COLUMN agent_id agent_id REFERENCES agent (agent_id),
  ADD COLUMN expected TEXT CHECK (
    expected IS NULL OR expected = 'absent' OR expected ~ '^[0-9a-f]{64}$'
  ),
  ADD COLUMN text_sha256 TEXT CHECK (text_sha256 IS NULL OR text_sha256 ~ '^[0-9a-f]{64}$'),
  ADD COLUMN text_bytes INTEGER CHECK (text_bytes IS NULL OR text_bytes BETWEEN 0 AND 262144);

ALTER TABLE claude_ask
  ADD CONSTRAINT claude_ask_a_texts_digest_is_a_writes CHECK (
    ask IS NOT NULL AND (
      (ask = 'write') = (
        agent_id IS NOT NULL AND path IS NOT NULL AND expected IS NOT NULL
        AND text_sha256 IS NOT NULL AND text_bytes IS NOT NULL
      )
    )
  );

-- **A write's own facts, as one key** for `draft_write` to reference, so a
-- row there can name only a `write` ask's agent, path, digest, size and
-- person (the Planner's round on #440, 2026-12-12). The ask's identity is
-- its primary key already; this key adds nothing a write could not hold.
-- The key takes a write's path alone (`write_path`, none for any other
-- ask), and a write's path is at most 72 bytes, a draft pair's file: a
-- read's path may be 4096 bytes, past what one index entry holds, and a
-- read is never refused for the key (the self-check of 2026-12-12). No
-- stored row is a write, so every one meets the bound, its `write_path`
-- none.
ALTER TABLE claude_ask
  ADD COLUMN write_path TEXT GENERATED ALWAYS AS (CASE WHEN ask = 'write' THEN path END) STORED,
  ADD CONSTRAINT claude_ask_a_writes_path_is_a_pair_files CHECK (
    ask IS NOT NULL AND (ask <> 'write' OR (path IS NOT NULL AND octet_length(path) <= 72))
  );
ALTER TABLE claude_ask
  ADD CONSTRAINT claude_ask_a_writes_facts
  UNIQUE (ask_id, agent_id, write_path, text_sha256, text_bytes, person_id);

-- **What a person's write left in the file** (Spec 6.3): one row for each
-- `write` weaver-claude answered `written`, in the ask's own outcome step,
-- the file's SHA-256 now and before. The Loop page's draft page reads it
-- to say who last wrote a file: where the file's bytes are a person's
-- save's, that save; where they are a column turn's, that turn
-- (`claude_turn_end.files`); else that it changed outside Weaver Web.
-- Its facts are the ask's by the composite reference: a row names the
-- agent, path, digest, size and person of a `write` ask, the digest being
-- the text's the server sent, and no other ask's, since only a write
-- holds a text's digest. Append-only, as the asks are.
CREATE TABLE draft_write (
  ask_id TEXT PRIMARY KEY REFERENCES claude_ask (ask_id),
  agent_id agent_id NOT NULL REFERENCES agent (agent_id),
  path TEXT NOT NULL CHECK (path IS NOT NULL AND octet_length(path) BETWEEN 4 AND 72),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  previous TEXT CHECK (previous IS NULL OR previous ~ '^[0-9a-f]{64}$'),
  bytes INTEGER NOT NULL CHECK (bytes IS NOT NULL AND bytes BETWEEN 0 AND 262144),
  person_id TEXT NOT NULL REFERENCES person (person_id),
  written_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  FOREIGN KEY (ask_id, agent_id, path, sha256, bytes, person_id)
    REFERENCES claude_ask (ask_id, agent_id, write_path, text_sha256, text_bytes, person_id)
);

CREATE INDEX draft_write_by_file ON draft_write (agent_id, path, sha256);

CREATE TRIGGER draft_write_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON draft_write
  FOR EACH ROW EXECUTE FUNCTION claude_records_are_append_only();
CREATE TRIGGER draft_write_refuses_truncate
  BEFORE TRUNCATE ON draft_write
  FOR EACH STATEMENT EXECUTE FUNCTION claude_records_are_append_only();
