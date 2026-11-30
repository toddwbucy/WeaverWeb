-- **A blob's check, remembered by blob** (Spec 2.15; the operator's walk
-- notes of 2026-11-29: "Cut the reads ... once per blob and remembered by
-- blob, not once per pull"). A pull's step 2 read every byte of a found
-- blob to hash it, once per pull, so a second setup of a large model read
-- the whole model again. The check of a blob is kept here with the file's
-- fingerprint as the check read it (its device, inode, size, modification
-- time and change time); a later step 2 that reads the same fingerprint
-- takes the kept SHA-256 and reads no byte, and any other fingerprint
-- hashes the blob again and keeps the new one. A download's step 6 keeps
-- its blob's check too, after the rename. It is the server's own write,
-- about a pull an audited pick began, and carries no audit record.
--
-- **Each CHECK is false, never unknown, on a missing value**, 0014's rule.

CREATE TABLE blob_check (
  repository TEXT NOT NULL CHECK (
    repository IS NOT NULL
    AND repository ~ '^[A-Za-z0-9_]([A-Za-z0-9._-]{0,94}[A-Za-z0-9_])?/[A-Za-z0-9_]([A-Za-z0-9._-]{0,94}[A-Za-z0-9_])?$'
    AND position('--' IN repository) = 0
    AND position('..' IN repository) = 0
  ),
  -- The blob's name: a large file's SHA-256, or a git-kept file's blob id.
  blob_id TEXT NOT NULL CHECK (
    blob_id IS NOT NULL AND (blob_id ~ '^[0-9a-f]{64}$' OR blob_id ~ '^[0-9a-f]{40}$')
  ),
  -- `<device>:<inode>:<size>:<mtime s>.<ns>:<ctime s>.<ns>`, as the check
  -- read it before hashing.
  fingerprint TEXT NOT NULL CHECK (
    fingerprint IS NOT NULL AND fingerprint ~ '^[0-9]+:[0-9]+:[0-9]+:-?[0-9]+\.[0-9]+:-?[0-9]+\.[0-9]+$'
  ),
  sha256 TEXT NOT NULL CHECK (sha256 IS NOT NULL AND sha256 ~ '^[0-9a-f]{64}$'),
  checked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (repository, blob_id)
);
