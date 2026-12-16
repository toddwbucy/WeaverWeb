-- **The agent page's Details column** (Spec 6.3, act 3b; the Planner's
-- word of 2026-12-15 on the plan: the selected row's form opens in a
-- column of its own, the floorplan-weaver hub's Details).
--
-- The layout gains a fourth column, `details`, beside the ring, the tables
-- column and the chat: its width and whether it is folded, and its place in
-- the order and in the columns last opened.
--
-- **What it does to stored rows.** The rule widens and refuses nothing it
-- took before: a row kept under 0074 names three columns, which the CHECKs
-- still take, and holds no Details width (absent, so the default) and no
-- fold (false, the default the new column gives every row already kept).
-- The surface reads such a row with the Details column placed just after the
-- tables column (`surfaces::agent_columns::Layout::from_stored`). A new
-- row names the four. No row is changed: adding a column with a constant
-- default writes no row, so 0074's append-only trigger is not met. **Each
-- CHECK is false, never unknown, on a missing value**, 0014's rule, a width
-- the one member that may be absent.

ALTER TABLE agent_page_columns
  ADD COLUMN details_width INTEGER
    CHECK (details_width IS NULL OR details_width BETWEEN 320 AND 4096),
  ADD COLUMN details_folded BOOLEAN NOT NULL DEFAULT false
    CHECK (details_folded IS NOT NULL);

ALTER TABLE agent_page_columns DROP CONSTRAINT agent_page_columns_arrangement_check;
ALTER TABLE agent_page_columns ADD CONSTRAINT agent_page_columns_arrangement_check CHECK (
  arrangement IS NOT NULL AND arrangement IN (
      'ring,tables,chat', 'ring,chat,tables', 'tables,ring,chat',
      'tables,chat,ring', 'chat,ring,tables', 'chat,tables,ring',
      'ring,tables,details,chat', 'ring,tables,chat,details', 'ring,details,tables,chat',
      'ring,details,chat,tables', 'ring,chat,tables,details', 'ring,chat,details,tables',
      'tables,ring,details,chat', 'tables,ring,chat,details', 'tables,details,ring,chat',
      'tables,details,chat,ring', 'tables,chat,ring,details', 'tables,chat,details,ring',
      'details,ring,tables,chat', 'details,ring,chat,tables', 'details,tables,ring,chat',
      'details,tables,chat,ring', 'details,chat,ring,tables', 'details,chat,tables,ring',
      'chat,ring,tables,details', 'chat,ring,details,tables', 'chat,tables,ring,details',
      'chat,tables,details,ring', 'chat,details,ring,tables', 'chat,details,tables,ring'
  )
);

ALTER TABLE agent_page_columns DROP CONSTRAINT agent_page_columns_opened_check;
ALTER TABLE agent_page_columns ADD CONSTRAINT agent_page_columns_opened_check CHECK (
  opened IS NOT NULL AND opened IN (
      '', 'tables', 'details',
      'chat', 'tables,details', 'tables,chat',
      'details,tables', 'details,chat', 'chat,tables',
      'chat,details', 'tables,details,chat', 'tables,chat,details',
      'details,tables,chat', 'details,chat,tables', 'chat,tables,details',
      'chat,details,tables'
  )
);
