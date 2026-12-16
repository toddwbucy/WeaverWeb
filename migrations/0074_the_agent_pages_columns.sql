-- **The agent page's columns, kept per person** (Spec 6.3, act 3a; the
-- Planner's rulings of 2026-12-15 under the plan the operator approved).
--
-- One row per change a person makes to the agent page's columns: the
-- order of the ring and its two side columns, each side column's width
-- and whether it is folded, and the order the side columns were last
-- opened in, the most recent last, which sets the order they give way in
-- on a narrow window (the floorplan-weaver hub's pattern, the operator's
-- word of 2026-12-15). **The latest row of a person and page is the
-- layout drawn**; an earlier row is never changed. The page is named so a
-- later page may keep its own columns here; `agent` is the one today.
--
-- The table is new, so no stored row is read under a new rule. It is
-- append-only by trigger, under 0068's function. **Each CHECK is false,
-- never unknown, on a missing value**, 0014's rule; a width is the one
-- member that may be absent, where the column keeps its default.

CREATE TABLE agent_page_columns (
  layout_seq BIGSERIAL PRIMARY KEY,
  person_id person_id NOT NULL REFERENCES person (person_id),
  page TEXT NOT NULL CHECK (page IS NOT NULL AND page = 'agent'),
  arrangement TEXT NOT NULL CHECK (
    arrangement IS NOT NULL AND arrangement IN (
      'ring,tables,chat', 'ring,chat,tables', 'tables,ring,chat',
      'chat,ring,tables', 'tables,chat,ring', 'chat,tables,ring'
    )
  ),
  tables_width INTEGER CHECK (tables_width IS NULL OR tables_width BETWEEN 320 AND 4096),
  chat_width INTEGER CHECK (chat_width IS NULL OR chat_width BETWEEN 320 AND 4096),
  tables_folded BOOLEAN NOT NULL CHECK (tables_folded IS NOT NULL),
  chat_folded BOOLEAN NOT NULL CHECK (chat_folded IS NOT NULL),
  opened TEXT NOT NULL CHECK (
    opened IS NOT NULL AND opened IN ('', 'tables', 'chat', 'tables,chat', 'chat,tables')
  ),
  written_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX agent_page_columns_of_person
  ON agent_page_columns (person_id, page, layout_seq DESC);

CREATE TRIGGER agent_page_columns_refuse_update_and_delete
  BEFORE UPDATE OR DELETE ON agent_page_columns
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER agent_page_columns_refuse_truncate
  BEFORE TRUNCATE ON agent_page_columns
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
