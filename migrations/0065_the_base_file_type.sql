-- **The base's file type, and the tuple's** (Spec 6.2; the operator's
-- rulings of 2026-12-10 on the precision declared and confirmed, Q3 and Q4;
-- WeaverAgent #750's serving decode binding).
--
-- The console reads `general.file_type` from the header of a verified
-- decoder pull's own first part in its cache, never from Hugging Face's
-- listing, and keeps one row per repository, commit and choice, as the
-- base's identity is kept (0028): a file at a commit never changes, so
-- neither does its header. A header that names no file type, or that cannot
-- be read, is kept as `refused` with its reason, so Confirm names why and no
-- read runs again for it. It is the server's own write, about a pull an
-- audited pick began, and carries no audit record.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE base_file_type (
  repository TEXT NOT NULL CHECK (
    repository IS NOT NULL
    AND repository ~ '^[A-Za-z0-9_]([A-Za-z0-9._-]{0,94}[A-Za-z0-9_])?/[A-Za-z0-9_]([A-Za-z0-9._-]{0,94}[A-Za-z0-9_])?$'
    AND position('--' IN repository) = 0
    AND position('..' IN repository) = 0
  ),
  commit_id TEXT NOT NULL CHECK (commit_id IS NOT NULL AND commit_id ~ '^[0-9a-f]{40}$'),
  choice TEXT NOT NULL CHECK (
    choice IS NOT NULL AND octet_length(choice) BETWEEN 1 AND 1024
  ),
  -- llama.cpp's file type, a u32 in the header, where it was read.
  file_type BIGINT CHECK (file_type BETWEEN 0 AND 4294967295),
  -- Why it was not, where it was not.
  refused TEXT CHECK (octet_length(refused) BETWEEN 1 AND 1024),
  pull_id TEXT NOT NULL REFERENCES model_pull (pull_id),
  read_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (repository, commit_id, choice),
  CONSTRAINT base_file_type_is_read_or_refused CHECK (
    (file_type IS NOT NULL) <> (refused IS NOT NULL)
  )
);

CREATE FUNCTION base_file_type_is_fixed() RETURNS trigger AS $$
BEGIN
  RAISE EXCEPTION 'a base file type row never changes: % on base_file_type is refused', TG_OP;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER base_file_type_refuses_an_update_and_a_delete
  BEFORE UPDATE OR DELETE ON base_file_type
  FOR EACH ROW EXECUTE FUNCTION base_file_type_is_fixed();

CREATE TRIGGER base_file_type_refuses_truncate
  BEFORE TRUNCATE ON base_file_type
  FOR EACH STATEMENT EXECUTE FUNCTION base_file_type_is_fixed();

-- **The tuple's file type**, one of the closed list the serving decode
-- binding admits. A tuple confirmed before this migration holds none and
-- keeps none, since a tuple never changes (0029): its laying carries no
-- `file_type` and its page says it was confirmed before the precision was
-- declared (CLAUDE.md rule B). Adding the column fires no row trigger, so
-- those rows stand as they are. **Every tuple written from here names one**,
-- the insert trigger below refusing one that does not, so the column is
-- empty on the older rows alone.
ALTER TABLE deployment_tuple
  ADD COLUMN decoder_file_type TEXT
  CHECK (decoder_file_type IN ('bf16', 'f16', 'q8_0'));

CREATE FUNCTION deployment_tuple_names_its_file_type() RETURNS trigger AS $$
BEGIN
  IF NEW.decoder_file_type IS NULL THEN
    RAISE EXCEPTION 'a tuple written from migration 0065 names its decoder''s file type';
  END IF;
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER deployment_tuple_refuses_a_tuple_without_its_file_type
  BEFORE INSERT ON deployment_tuple
  FOR EACH ROW EXECUTE FUNCTION deployment_tuple_names_its_file_type();
