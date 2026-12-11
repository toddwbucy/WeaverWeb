-- **The page a turn of Claude Code was asked from** (Spec 2.16, 6.3, 6.4;
-- the Prepare console, child 2, 2026-12-11). The agent's one conversation
-- with Claude Code is drawn on the Loop page and on the Prepare state page,
-- and each turn's box says the page it was asked from, as Claude Code's
-- facts for the turn name it.
--
-- `loop` or `prepare`, written with the turn in the send's commit. **Rows
-- saved before this migration have none and are read as `loop`**, since
-- every turn before it was asked from the Loop page, where the console
-- stood alone; nothing refuses them, and no new write leaves it empty.
-- The column is new, so no stored row is read under a new rule.
ALTER TABLE claude_turn
  ADD COLUMN page TEXT CHECK (page IS NULL OR page IN ('loop', 'prepare'));
