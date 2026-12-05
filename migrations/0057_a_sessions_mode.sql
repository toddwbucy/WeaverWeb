-- **A session's mode, recorded on the session when it is opened** (Spec
-- 2.16). A send resumes the conversation's latest session only where that
-- session's mode is the send's own and is known; otherwise it opens the
-- next. Read from a session's turns, a session with no turn (its send
-- refused, or its answer lost after Claude Code wrote the session) had no
-- mode, and a send in either mode resumed it, so a run could carry the
-- other mode's context.
--
-- A session opened before this migration takes the one mode its turns
-- ran in (a turn before `0054` read as app), and none where it has no
-- turn: a session of no known mode is never resumed. The rows are append
-- only (`0052`), so the append-only trigger stands aside for this one
-- write and only here. Every session opened after it carries its mode,
-- which the last check holds without reading the older rows.

ALTER TABLE claude_session ADD COLUMN mode TEXT
  CHECK (mode IS NULL OR mode IN ('app', 'development'));

ALTER TABLE claude_session DISABLE TRIGGER claude_session_refuses_update_and_delete;

UPDATE claude_session s SET mode = ran.mode
  FROM (SELECT conversation_id, session_ordinal, MIN(COALESCE(mode, 'app')) AS mode
          FROM claude_turn GROUP BY conversation_id, session_ordinal
        HAVING COUNT(DISTINCT COALESCE(mode, 'app')) = 1) ran
 WHERE ran.conversation_id = s.conversation_id AND ran.session_ordinal = s.ordinal;

ALTER TABLE claude_session ENABLE TRIGGER claude_session_refuses_update_and_delete;

ALTER TABLE claude_session ADD CONSTRAINT claude_session_mode_recorded
  CHECK (mode IS NOT NULL) NOT VALID;
