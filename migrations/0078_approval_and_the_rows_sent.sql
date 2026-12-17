-- **Approval, and the rows an install sent** (Spec 6.4 and 7.9).
--
-- **A row's version written by Approve** carries the source `approve`: a
-- person holding `operator` on the agent gave the row's approval, and the
-- version holds `approved_by` (their `pe-` identity) and `approved_at`
-- among its values. A typed or imported version never carries one, so
-- Install state sends a row of `routes`, `supervisory` or `tools` only
-- where its head is an approval. Rows stored before this migration keep
-- their sources, `typed` or `import`, and read as not approved: nothing
-- shows who typed an approval into them.
ALTER TABLE state_row DROP CONSTRAINT state_row_source_check;
ALTER TABLE state_row ADD CONSTRAINT state_row_source_check
  CHECK (source IS NOT NULL AND source IN ('typed', 'import', 'approve'));

-- **Each row an install sent, by its table and its place** in that
-- table's list as sent, counted from 0 across the table's parts: the row's
-- identity and the version sent. An agent's refusal names a row by its
-- place, so the page finds the row as it was sent, even after a restart
-- and after the row has changed. Append-only, as the install's other
-- records. An install recorded before this migration has no rows here,
-- and a refusal of one is said by its place alone.
CREATE TABLE state_install_row (
  first_record audit_id NOT NULL REFERENCES state_install (first_record),
  table_name TEXT NOT NULL CHECK (
    table_name IS NOT NULL AND table_name ~ '^[a-z][a-z0-9_]{0,62}$'
  ),
  place INTEGER NOT NULL CHECK (place IS NOT NULL AND place >= 0),
  row_id TEXT NOT NULL CHECK (row_id IS NOT NULL AND row_id ~ '^sr-[0-9a-f]{16}$'),
  row_version BIGINT NOT NULL CHECK (row_version IS NOT NULL AND row_version >= 1),
  PRIMARY KEY (first_record, table_name, place),
  CONSTRAINT state_install_row_names_a_sent_table
    FOREIGN KEY (first_record, table_name) REFERENCES state_install_entry (first_record, key),
  CONSTRAINT state_install_row_names_a_row_version
    FOREIGN KEY (row_id, row_version) REFERENCES state_row (row_id, version)
);

CREATE TRIGGER state_install_row_refuses_update_and_delete
  BEFORE UPDATE OR DELETE ON state_install_row
  FOR EACH ROW EXECUTE FUNCTION state_is_append_only();
CREATE TRIGGER state_install_row_refuses_truncate
  BEFORE TRUNCATE ON state_install_row
  FOR EACH STATEMENT EXECUTE FUNCTION state_is_append_only();
