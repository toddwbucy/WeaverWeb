-- **A turn's provenance** (Spec 2.16, 6.3; the operator's decisions of
-- 2026-12-05, `brief-2026-12-05-claude-code-development-mode.md`): beside
-- the mode (`0054`) and the app prompt's digest (`0053`), what Claude Code
-- knew when the turn was sent, as `weaver-claude` took it at the send:
-- the SHA-256 of its user-level memory, the SHA-256 of a manifest of its
-- memory of the agent's folder, and each source copy's commit, in
-- development mode alone (app mode loads no memory and reads no copy). A
-- turn written before this migration, or one whose service named none,
-- holds none. The row is written once, at the send's commit.
--
-- **Each CHECK is false, never unknown, on the value it checks**, 0014's
-- rule: a digest is none or 64 lowercase hex; the commits are none or a
-- JSON array of at most eight objects, each a name and a commit or null.
ALTER TABLE claude_turn
  ADD COLUMN shared_memory_sha256 TEXT
    CHECK (shared_memory_sha256 IS NULL OR shared_memory_sha256 ~ '^[0-9a-f]{64}$'),
  ADD COLUMN agent_memory_sha256 TEXT
    CHECK (agent_memory_sha256 IS NULL OR agent_memory_sha256 ~ '^[0-9a-f]{64}$'),
  ADD COLUMN source_commits JSONB
    CHECK (
      source_commits IS NULL
      OR (jsonb_typeof(source_commits) = 'array' AND jsonb_array_length(source_commits) <= 8)
    );
