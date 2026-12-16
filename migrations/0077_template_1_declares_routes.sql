-- **Template 1's second version** (WeaverAgent's `weaver-types-Spec`
-- section 2.1, as read at 9fcf159f): template 1 and the `routes` table in
-- its fixed shape, each column said. Every laid schema declares `routes`,
-- and the lay refuses a file without it, so a new agent starts from this
-- version. The first version is kept: no version ever changes, and a version
-- saved before `routes` stays to be read, based on or discarded. Its text is
-- `schema_file::TEMPLATE_1_V2` byte for byte, which a test holds. Its number
-- is the template's newest plus one, since a person may have saved version
-- 2 of template 1 already, and two rows never hold one number.
INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, based_on, source)
SELECT 'sv-0000000000000002', 'sc-0000000000000001',
       (SELECT max(version) + 1 FROM schema_version WHERE schema_id = 'sc-0000000000000001'), t,
       encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), 'sv-0000000000000001',
       'template'
FROM (SELECT $template$about = "Template 1: one entries table, a value under each key, and the routes every laid schema declares."

[[table]]
name = "entries"
about = "One value under each key."
key = "key"

[[table.column]]
name = "key"
type = "text"
required = true
about = "The entry's name."

[[table.column]]
name = "value"
type = "json"
required = true
about = "The entry's value, in its compact spelling."

[[table]]
name = "routes"
about = "Which laid loop serves each caller. The rules are read in position order, and the first match wins."
key = "position"

[[table.column]]
name = "position"
type = "integer"
required = true
about = "The rule's place: unique, and read in ascending order."

[[table.column]]
name = "caller_kind"
type = "text"
required = true
about = "uid or group."

[[table.column]]
name = "caller"
type = "integer"
required = true
about = "The caller's uid, or the gid of a group it holds."

[[table.column]]
name = "loop"
type = "text"
required = true
about = "The laid loop that serves the caller."

[[table.column]]
name = "approved_by"
type = "text"
required = true
about = "The person who approved the rule, by their identity."

[[table.column]]
name = "approved_at"
type = "text"
required = true
about = "When they approved it, UTC to the second."

[election]
all-kinds = true
keys = [
  { kind = "message.user", paths = ["content"] },
  { kind = "message.assistant", paths = ["content"] },
]

[[query]]
name = "entry"
about = "The value under one key."
sql = "SELECT value FROM entries WHERE key = :key"
parameters = [{ name = "key", type = "text" }]
$template$::text AS t) template;
