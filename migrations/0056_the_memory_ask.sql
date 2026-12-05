-- **The `memory` ask** (Spec 2.16; the operator's decisions of 2026-12-05,
-- `brief-2026-12-05-claude-code-development-mode.md`): Claude Code's memory,
-- read only, asked by the two views (the agent's beside the Loop page's
-- column, the shared on IAM's Claude Code page) through the ask core, so
-- each is recorded as every ask is. It carries no member the table keeps:
-- the agent named is in the view's path, not a column of its own.
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.
ALTER TABLE claude_ask DROP CONSTRAINT claude_ask_ask_check;
ALTER TABLE claude_ask
  ADD CONSTRAINT claude_ask_ask_check CHECK (
    ask IS NOT NULL AND ask IN (
      'send', 'run', 'read', 'missing', 'memory', 'stop', 'credential_set',
      'credential_check', 'credential_clear', 'credential_status', 'test'
    )
  );
