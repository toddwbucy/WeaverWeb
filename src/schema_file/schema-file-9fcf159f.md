Read from toddwbucy/WeaverAgent at 9fcf159fabd457f208b49c36f75433b8eeb37c2a, docs/crates/weaver-types/weaver-types-Spec.md, section 2.1, byte for byte from its heading to the next section's.

### 2.1 The schema file

**The agent owns its schema, and nothing on the agent's side changes it**, on the
operator's ruling of 2026-12-11: "the agent owns it own schema. HOWEVER that schema is
created by weaverweb and is stored in weaver web as a versioned number file that can be
reused for other agents ... we do not allow the agent to edit its own schema". Weaver
Web writes the file, admin lays it in the agent's territory once, and no verb replaces
it. **A changed schema is a new agent**, on the operator's ruling of the same date ("a
changed schema makes a new agent"): no schema migrates in place, and a fork is
always a new agent, with the schema and the state brought into it. **The tee's filter
is part of the schema**, on the operator's ruling of the same date ("changing what the
tee filters are is a change to the schema, so yeah, a new agent"), so the election is
the file's `[election]` and not the declaration's (section 2). The loop supplies no part
of the schema: it supplies no table and no SQL, and its `write` and `read` land where
`weaver-harness-loop-contract` section 2.2 lands them.

**The declaration binds the file by digest, and admin writes the binding.** Weaver Web
writes no agent file, on the planning seat's note of 2026-12-11 on a measurement of
Weaver Web: it hands over the file's bytes and names their sha256, version and origin.
So the declaration's `[state-schema]` is written on the agent's side, and admin is its
one writer: `lay-schema` writes both the laid file and the table, or refuses
(`weaver-admin-Spec` section 4, the schema, laid). A new agent's declaration carries no
table, and its absence means no schema is laid yet (section 2). The table is
`StateSchema`, closed at three members, every one required where the table stands:

```rust
pub struct StateSchema {
    pub sha256: String,
    pub version: u64,
    pub origin: String,
}
```

`sha256` is the SHA-256 of the file's bytes as laid, 64 lowercase hexadecimal
characters. **There is no canonical form**: no party reformats, re-renders or
normalizes the file before digesting it, so Weaver Web digests the bytes it wrote and
admin digests the bytes it reads, and the two agree exactly where the bytes do (Weaver
Web's seventh ask). `version` is Weaver Web's number for the file, an integer from 1 to
2^63 - 1, the largest TOML holds, recorded and never ordered by the agent. `origin`
names the producer's template, a string of 1 to 255 bytes, each a printable ASCII byte
(0x20 to 0x7E), recorded and never resolved: Weaver Web's identity for a template with
its numbered version is one such string, so an agent's declaration names the template
its schema came from and a fork can find it (Weaver Web's sixth ask). The lay's frame
carries the three under the same rules (`weaver-admin-operator-contract` section 8.16),
and admin writes them as the frame names them. A key outside the three refuses
`UnknownField` naming `state-schema.<key>`, a missing member refuses `MissingField`
naming `state-schema.<member>`, and a value outside its rule refuses `BadValue` naming
`state-schema.<member>` as well. A serving declaration may carry the table or not, and a diagnostic one
carrying it refuses (section 2). This crate holds no digest (section 1), so whether the
laid bytes match `sha256` is admin's judgment, made at the lay and at every serving and
`Seeding` inventory (`weaver-admin-Spec` section 4), and the `load` event names the
three members (`weaver-trace-Spec` section 3).

**The file is `schema.toml`: TOML in the declaration's 1.0 grammar, UTF-8, at most 65536
bytes.** Its parse takes the bytes, so the bound and the encoding are judged before the
grammar is, and returns the whole file or a typed error, as `parse` does:

```rust
pub fn parse_schema(source: &[u8]) -> Result<SchemaFile, ConfigError>

pub struct SchemaFile {
    pub about: Option<String>,
    #[serde(default)]
    pub table: Vec<DeclaredTable>,
    pub election: Option<StateElection>,
    #[serde(default)]
    pub query: Vec<NamedQuery>,
    #[serde(default)]
    pub append: Vec<NamedAppend>,
}

pub struct DeclaredTable {
    pub name: String,
    pub about: Option<String>,
    pub key: TableKey,
    pub column: Vec<DeclaredColumn>,
}

#[serde(untagged)]
pub enum TableKey {
    One(String),
    Two([String; 2]),
}

pub struct DeclaredColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub column_type: ColumnType,
    pub required: bool,
    pub about: Option<String>,
}

pub enum ColumnType {
    Text,
    Integer,
    Boolean,
    Json,
}

pub struct NamedQuery {
    pub name: String,
    pub about: Option<String>,
    pub sql: String,
    #[serde(default)]
    pub parameters: Vec<QueryParameter>,
    #[serde(default)]
    pub translate_returns: bool,
}

pub struct NamedAppend {
    pub name: String,
    pub about: Option<String>,
    pub table: String,
    pub binding: Vec<AppendBinding>,
}

pub struct AppendBinding {
    pub column: String,
    pub input: AppendInput,
}

pub enum AppendInput {
    Received,
    Noun,
    Turn,
    Time,
    Origin,
}

pub struct QueryParameter {
    pub name: String,
    #[serde(rename = "type")]
    pub parameter_type: ParameterType,
}

pub enum ParameterType {
    Text,
    Integer,
    Boolean,
}
```

The file's keys are kebab-case and its enums' spellings lowercase, as the declaration's
are, and `StateElection` and `ElectedKindConfig` are section 2's types unchanged, parsed
here from `[election]` rather than from the declaration. A file past 65536 bytes, or
whose bytes are not UTF-8, refuses `Malformed` naming no field. A key no member names
refuses `UnknownField` naming it, at the top level and inside every table alike. Every
refusal inside a list names its place by index from zero, as `identity.<n>.role` does:
`table.<n>.column.<m>.type`, `query.<n>.parameters.<m>.name`,
`append.<n>.binding.<m>.column`.

**A name is an identifier**: a lowercase ASCII letter, then at most 62 lowercase ASCII
letters, digits or underscores, `[a-z][a-z0-9_]{0,62}`. The rule holds every table,
column, query, append and parameter name, and a name outside it refuses `BadValue`
naming the member. Table names are unique in the file, column names unique in their
table, parameter names unique in their query, and query and append names unique in the
file together, since a behaviour row's `action` names either
(`state-management-spec-15` section 3). A second use refuses `BadValue` naming the
second. **A table never takes a name the store holds
for itself**: `event`, `field`, `message`, `part`, `measurement`, `series` and
`turn`, the store's own tables, `event_run_turn`, `event_kind_sequence`, `part_event`
and `series_event`, its indexes, which share the tables' namespace, and any name
beginning `sqlite_`, the engine's, or `field_elected_`, the election's indexes
(`weaver-state-Spec` section 3). **Nor `json_each` or `json_tree`**: a declared table of
either name shadows the table-valued function a named query may read, so a query that
calls it no longer prepares and the agent could not open. **Nor `file`**: the member
answers `schema-refused: file` where the file itself does not stand and
`schema-refused: <table>` where a table does not (`weaver-state-Spec` section 3), so
a table named `file` would give the first two meanings. **Nor a name the cutover
engine's catalog creates**:
state-content/1's tables `store_meta`, `content_block`, `statement_binding`,
`binding_noun`, `pair_event`, `tool_pair`, `span`, `span_prefix`, `span_member`,
`observation_run`, `operation_observation`, `plan_revision`, `plan_category`,
`plan_group`, `plan_step` and `plan_group_step`, its indexes `binding_verb`,
`binding_condition`, `noun_value`, `pair_statement`, `pair_open`, `span_open_root`,
`span_open_child`, `span_task_prompt`, `span_parent`, `plan_one_unfinished` and
`plan_one_active`, and state-content/2's tables `governing_version` and
`governing_current` (the state-management `weaver-state-Spec-amendment`, STATE-SCHEMA,
STATE-OBSERVATION-SCHEMA, STATE-PLAN-SCHEMA and STATE-GOVERNING). **They are reserved
before the cutover lands** because a changed schema is a new agent and nothing
migrates: a schema laid today is the one the agent stands after the cutover too, so a
template must not collide with the cutover's catalog, where no rename could ever reach
it. Each refuses `BadValue` naming `table.<n>.name`. A
name that is an SQL keyword is not refused here, and the member stands every declared
name quoted.

**A key read as a table's part** is the floor's, so admin and the member read it alike
(`weaver-admin-Spec` section 4, step 2, the operator's ruling of 2026-12-14). A key that
is a declared table's name is that table's first part. One that is a declared table's
name, a `.` and a number from `2`, in decimal with no leading zero and within 2^32 - 1, is
a further part. One that is a declared table's name, a `.` and any other digits is
malformed, which admin refuses. Every other key is no part. A name holds no `.`, so no
key is both a table's name and a part.
**A part's value read for its count** is the floor's too, on the operator's pick of
2026-12-15. A value that is an object is exactly `parts`, a non-negative integer, and
`rows`, the rows as written, and an object of any other members is refused. Any other
value is the part's rows, stating no count. Admin judges whether a count may stand and
what it must be, and the member takes a count on a table's first part alone.

**A table is a name, an `about`, one key and its columns**, from 0 to 32 tables a file.
Each table has 1 to 32 columns. A column has a `name`, a `type`, a `required` flag and
an `about`. `type` is one of four, any other value refusing `BadValue` naming
`table.<n>.column.<m>.type`: `text`, a UTF-8 string, `integer`, a signed 64-bit integer
from -2^63 to 2^63 - 1, the engine's range, narrower than the write grammar's -2^63 to
2^64 - 1, `boolean`, true or false, and `json`, a value under the loop's write grammar
(`weaver-harness-loop-contract` section 2.2) held as its compact spelling, the spelling
that section names, so a value of any shape the loop could write is carried whole
(Weaver Web's second ask). `required` is a plain flag and nothing else: where it is true
the column is `NOT NULL`, and where it is false a row may leave the column without a
value, so a reader draws "required" without parsing an expression (Weaver Web's third
ask). It is itself required: an absent `required` refuses `MissingField` naming it, the
flag defaulting to neither. **`key` names one of the table's columns, or two**, which
are the table's key, unique in it and the one index it carries. A key of two columns is
a list of two names, `key = ["verb", "noun_kind"]`, on the operator's design of
2026-12-14 for the tables of `state-management-spec-15`, which key five of them by two
columns (that Spec's section 8). It is added by addition: a file whose keys are each one
name reads as before. A key naming no column of the table, a column whose `required` is
false, or one column twice, refuses `BadValue` naming `table.<n>.key`, and so does a
list of any length but two (Weaver Web's first ask, widened by two). The grammar holds
no check expression, default, foreign key, trigger, view or index beyond the key, and a
later act
adds any of them by addition. The store stands each table `STRICT`, with a check holding
a `boolean` column to 0 and 1 and one holding a `json` column to well-formed JSON, its
own spelling of the four types and not a check expression of the file's
(`weaver-state-Spec` section 3).

**`[election]` is `[state-election]`'s grammar unchanged**: `all-kinds` and `keys`, each
`keys` entry a `kind` and its `paths`, both members required where the table stands, and
its absence the default election (section 2). A declaration's former `[state-election]`
moves into the file without translation and reads the same there (Weaver Web's fifth
ask). **Its rendering is at most `SCHEMA_ELECTION_BOUND`, 8192 bytes** of the compact
JSON the enter carries (`weaver-admin-harness-contract` section 3), refusing `BadValue`
naming `election` past it: the election rides every serving and `Seeding` enter under
the 64 KiB envelope, whose widest form without it measured 34003 bytes, and a laid
schema is never replaced, so the bound is judged at the lay and keeps every enter
inside the envelope with room.

**A query is a name, an `about`, one statement and its parameters**, from 0 to 32
queries a file. `sql` is one `SELECT` statement, which the member proves below, its text
1 to 8192 bytes, carrying no control character but tab, line feed and carriage return.
`parameters` lists the named parameters the statement takes, each a `name` under the
identifier rule and a `type`, `text`, `integer` or `boolean`, and the statement
references each as `:name` and holds no other parameter: an anonymous `?`, a numbered
`?N`, an `@name` or a `$name` fails the member's proof below. Absent, `parameters` is
the empty list, a query that takes none. The loop names a declared query and never
supplies SQL. The loop's `query` ask runs one and states what it answers
(`weaver-harness-loop-contract` section 2.2, row 10).

**A query's `translate_returns` is a boolean, `false` where the query does not state
it**, on the operator's pick of 2026-12-16 at 16:38 UTC: whether a named query's answer
marked `external` is put into STE before the lookup reads it, where a behaviour row runs
the query as its action (`state-management-spec-15` VB-ORIGIN and VB-TOOLS). The parse
judges it a boolean and nothing more, and a loop's `query` ask never reads it.

**An append is a name, an `about`, one declared table and its bindings**, from 0 to 32
appends a file, on the operator's approval of 2026-12-16 at 01:06 UTC that an action
row may append to the agent's own declared tables through a pre-written action
(`state-management-spec-15` VB-APPEND). It is no free SQL: the file carries no
statement, and the member builds the one `INSERT` from the bindings
(`weaver-state-Spec` section 3).
- `table` names a declared table of the file, else `BadValue` naming
  `append.<n>.table`. It names none of the nine tables below, else `BadValue` naming
  it, so a running agent never changes its own vocabulary, rules, tools, settings or
  routes.
- `binding` lists, for each column the append fills, the input it binds: `received`,
  the action's received text; `noun`, the matched noun; `turn`, the turn's identity;
  `time`, the UTC time of the append; and `origin`, the origin the harness computes
  (`state-management-spec-15` VB-ORIGIN). Each input is a string, so each bound column
  is a `text` column, and a column of another type refuses `BadValue` naming
  `append.<n>.binding.<m>.column`. A column bound twice, or naming no column of the
  table, refuses the same way. An input may be bound to more than one column.
- **The table carries a required `text` column named `origin`, and the append binds
  it to the input `origin`**, else `BadValue` naming `append.<n>.binding`. Every other
  required column of the table but its key is bound too, else the same refusal, so no
  append can fail for a column it leaves empty.
- **The table's key is one `integer` column that no append binds**, else `BadValue`
  naming `append.<n>.table`: the store assigns it, as the engine's rowid
  (`weaver-state-Spec` section 3), so two appends in one turn never collide on a key,
  as they would on a key bound from the turn's identity.
- **Which appends a supervisory rule may name** is the laying's, not the parse's: a rule
  has no single matched noun and receives no text but the turn, so `install-state`
  refuses a rule whose append binds `noun`, or binds `received` where the rule's
  `receives` is not `turn` (`state-management-spec-15` VB-APPEND and section 4).

**A named query that reads a table some append names selects that table's `origin`
column**, so the origin comes back out with every row a running agent appended
(`state-management-spec-15` VB-APPEND). The column is for the reader: the answer's
trust is the mark the member names beside it, since a compound, a join or an aggregate
can put other text under that column (`weaver-state-Spec` section 4). The parse cannot
read a statement, so this is the member's proof at open (`weaver-state-Spec` section 3),
and admin refuses the
laying before the member opens where its own reading of the statement finds the table
named and the column not selected (`weaver-admin-Spec` section 4).

**The nine tables have one shape in every agent**, on the operator's rulings of
2026-12-16 that they are ordinary declared tables the harness reads at load
(`state-management-spec-15` VB-TABLES): `vocabulary`, `gate_input`, `state_output`,
`model_output`, `supervisory`, `risky_words`, `tools` and `settings`, the eight
vocabulary tables, and `routes`. The parse holds each one a file declares to exactly
these columns, in any order, with these types, these keys and these `required` flags
(a column marked `?` may be left without a value, and every other is required), a key
of two columns in the order the table names them, `word` then `part`, `verb` then
`noun_kind`, and `word` then `risky_verb`, so the store builds the same key in every
agent, and
refuses any other column, type, key or flag with `BadValue` naming the table's member
that differs:

| Table | Key | Columns |
| --- | --- | --- |
| `vocabulary` | `word`, `part` | `word` text, `part` text, `forms` json `?`, `sense` text `?`, `kind` text `?`, `rule_id` text `?`, `disposition` text `?`, `scheme` text `?` |
| `gate_input`, `state_output`, `model_output` | `verb`, `noun_kind` | `verb` text, `noun_kind` text, `action_kind` text, `action` text `?`, `receives` text, `window` integer `?`, `saves` text `?`, `side_effects` json, `chains_to` json |
| `supervisory` | `id` | `id` text, `conditions` json, `action_kind` text, `action` text `?`, `receives` text, `saves` text `?`, `side_effects` json, `approved_by` text, `approved_at` text |
| `risky_words` | `word`, `risky_verb` | `word` text, `risky_verb` text, `source` text |
| `tools` | `name` | `name` text, `script` text, `sha256` text, `side_effects` json, `placement` text, `translate_returns` boolean, `timeout_ms` integer, `approved_by` text, `approved_at` text |
| `settings` | `name` | `name` text, `value` integer |
| `routes` | `position` | `position` integer, `caller_kind` text, `caller` integer, `loop` text, `approved_by` text, `approved_at` text |

- **The eight vocabulary tables stand together or not at all.** A file that declares
  some of them and not all refuses `BadValue` naming `table`, and the message names the
  first one missing. A file with none of them reads, and its loops' lookups find no row.
- **The parse does not refuse a file that declares no `routes`.** Every laid schema
  declares it (`state-management-spec-15` VB-ROUTE), but a laid file is parsed at every
  inventory, and a file laid before `routes` must still read so that its agent can be
  replaced as a new one. Admin's `lay-schema` and its serving inventory refuse such a
  file, naming `routes` (`weaver-admin-Spec` section 4). The floor holds that judgement
  too, so both read it alike: `SchemaFile::declares_routes`.
- **The values in their rows are the laying's checks**, not the parse's
  (`state-management-spec-15` sections 1, 2, 3, 4 and 7). The floor holds those checks
  as one pure module, so admin at the laying and the harness at load run the same ones
  and no organ links another.
- **They count among the 32 tables a file may declare.** A file of the nine leaves 23
  for the agent's own.

**Every `about` is ignored by the agent and kept by the file** (Weaver Web's fourth
ask). The file's top-level `about` and each table's, column's and query's are optional
strings, absent meaning no sentence, and the parse judges each a string and nothing
more. No organ reads one: none reaches a table, a record or a prompt. The file keeps
them because the file is its bytes as laid and the digest covers them, so a copied file
carries its sentences, which Weaver Web shows.

**The parse judges the grammar, the bounds and the names, and the state member judges
what needs an engine.** Admin links no engine, so its judgment at the lay and at every
serving and `Seeding` inventory is this parse beside the digest. What the parse cannot
see is the member's at open, against the tables it stood (`weaver-state-Spec` section
3): each query prepares against the stood schema as exactly one statement under an
authorizer that allows only the `SQLITE_SELECT`, `SQLITE_FUNCTION` and
`SQLITE_RECURSIVE` actions and `SQLITE_READ` only of a table the laid schema declares or
the eponymous `json_each` and `json_tree`, or of the store's own `turn`, `event`,
`message` and `part` (the operator's ruling of 2026-12-16 at 18:43 UTC), never of its
other tables or the engine's,
the engine reports it writes nothing and is no `EXPLAIN`, and the parameters it names
are exactly the declared ones, each spelled `:name`. So a recursive common table
expression, for which the engine raises `SQLITE_RECURSIVE`, proves, the table-valued
functions `json_each` and
`json_tree` are admitted as an `SQLITE_READ` of a table of that name, and a scalar
function such as `json_extract` as `SQLITE_FUNCTION`. Every other read is denied,
SQLite's `pragma_*` eponymous virtual tables among them (`pragma_table_info`,
`pragma_database_list`, `pragma_compile_options`), whose inner `PRAGMA` runs only when
the statement steps and so passes a proof that denies `SQLITE_PRAGMA` alone. The
authorizer is what holds a query to a `SELECT`, since the engine reports `ATTACH`,
`DETACH`, `BEGIN` and `SAVEPOINT` read-only. A query that fails any of these
refuses the open, naming the query. Admin judges a table's Install
state entry against the table's columns and its bound (`weaver-admin-operator-contract`
section 8.16).

**The bounds Weaver Web shows are five**, each of which it refuses before Install state
(Weaver Web's eighth ask): at most 32 tables a file, 32 columns a table and 32 queries a
file (and 32 appends a file, beside them), each refusing `BadValue` naming the list, a
file of at most 65536 bytes, and a table's Install state entry of at most 61440 bytes
spelled, which is admin's
(`weaver-admin-operator-contract` section 8.16) and the same number as a `state.write`
value's bound, since the `Seeding` run writes the entry as one `state.write`
(`weaver-trace-Spec` section 3). Admin judges the first four at the lay and at every
serving and `Seeding` inventory, by this parse, and the fifth at Install state. The
statement's 8192 bytes is a sixth bound, and the election's rendering of 8192 bytes a
seventh, both held by the same parse.

**Template 1 is the one entries table**, on the operator's ruling of 2026-12-11 that
existing agents' entries carry into a schema with one entries table: one table,
`entries`, keyed by `key`, with `value` a required `json`. An existing agent is
recreated under it. **Which kind of entry its entries are installed as waits on the
query ask.** A row of a declared table is not found by a loop's `read`, which answers
from `event` and `field` by the write's key (`weaver-state-Spec` section 4), and a loop
finds a row by the named query ask (`weaver-harness-loop-contract` section 2.2). So
until that ask lands, the recreated agent's entries are installed as keyed entries, keys
that name no table, which `read` finds as today, and once it lands they may be installed
as rows of `entries`, found by the query `entry` below. **An existing entry whose key is
a declared table's name is that table's rows**: Install state judges its value as the
table's rows, so under template 1 admin refuses an existing entry keyed `entries` whose
value is not an array of rows of `entries`, `PromptRefused` naming `entries`, before any
lock (`weaver-admin-Spec` section 4). So an agent holding such an entry is not carried
under template 1 until the query ask lands, since a loop that reads that key by `read`
would lose it. Choosing another template, or another key for the entry, is the
operator's and Weaver Web's. The file in full, with the election
`deploy/create-agent.sh` writes and one query:

```toml
about = "Template 1: one entries table, a value under each key."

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
```

Once admin lays it, the declaration carries its digest beside Weaver Web's two names for
it, the table admin appended:

```toml
[state-schema]
sha256 = "<64 lowercase hex of schema.toml as laid>"
version = 1
origin = "<the template's identity>"
```

