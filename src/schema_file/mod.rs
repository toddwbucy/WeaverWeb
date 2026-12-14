//! conforms: web-a-schema-file-is-the-agents-grammar-as-read
//!
//! **The schema file** (Spec 6.4; WeaverAgent's `weaver-types-Spec`
//! section 2.1, held beside this module as read, `schema-file-a0510f87.md`):
//! `schema.toml`, the tables, the election and the named queries an agent's
//! state stands under. Weaver Web writes the file, keeps every version of it,
//! and hands its bytes over at the move; admin lays it and the state member
//! stands it. **No canonical form**: the file is its bytes as written, and
//! its digest is the SHA-256 of those bytes, so nothing here reformats it.
//!
//! [`parse`] judges what the agent's parse judges, with the same words
//! (`Malformed`, `UnknownField`, `MissingField`, `BadValue`) and the same
//! field paths (`table.<n>.column.<m>.type`), so a file this server accepts
//! is one admin accepts at the lay. What needs an engine, each named query
//! prepared under the state member's authorizer, is [`prove`]'s, behind the
//! `schema` feature.
//!
//! This crate links no crate of the agent (Spec 1). The passage is held as
//! read, and a test fails where the reserved names, the bounds or template 1
//! here and in the copy differ.

pub mod csv;
pub mod lines;
#[cfg(feature = "schema")]
pub mod prove;
pub mod row;
pub mod write;

use serde_json::{Map, Value};
use toml::Value as Toml;

/// **The WeaverAgent commit the schema file's grammar was read at.**
pub const SCHEMA_FILE_READ_AT: &str = "a0510f877f8dea45f8c4f68e40b227642fcbb13e";

/// The most bytes a schema file holds.
pub const FILE_BOUND: usize = 65_536;
/// The most tables a file declares, columns a table and queries a file.
pub const TABLES_BOUND: usize = 32;
pub const COLUMNS_BOUND: usize = 32;
pub const QUERIES_BOUND: usize = 32;
/// The most bytes one query's statement holds.
pub const SQL_BOUND: usize = 8_192;
/// The most bytes a table's Install state entry holds, spelled: admin's
/// bound, shown here and judged on the rows (Spec 6.4).
pub const ENTRY_BOUND: usize = 61_440;

/// **The names no table takes**, each with why: the store's own tables and
/// indexes, the table-valued functions a query may read, and the cutover
/// engine's catalog (state-content/1 and /2). A name beginning `sqlite_` or
/// `field_elected_` is refused besides.
pub const RESERVED: [&str; 42] = [
    // The store's tables and indexes.
    "event",
    "field",
    "message",
    "part",
    "measurement",
    "series",
    "event_run_turn",
    "event_kind_sequence",
    "part_event",
    "series_event",
    // The table-valued functions a query may read.
    "json_each",
    "json_tree",
    // The name the agent's refusal of the file itself takes.
    "file",
    // state-content/1's tables.
    "store_meta",
    "content_block",
    "statement_binding",
    "binding_noun",
    "pair_event",
    "tool_pair",
    "span",
    "span_prefix",
    "span_member",
    "observation_run",
    "operation_observation",
    "plan_revision",
    "plan_category",
    "plan_group",
    "plan_step",
    "plan_group_step",
    // state-content/1's indexes.
    "binding_verb",
    "binding_condition",
    "noun_value",
    "pair_statement",
    "pair_open",
    "span_open_root",
    "span_open_child",
    "span_task_prompt",
    "span_parent",
    "plan_one_unfinished",
    "plan_one_active",
    // state-content/2's tables.
    "governing_version",
    "governing_current",
];

/// **The reserved names ahead of the copy read**: `file`, which
/// WeaverAgent's C2 act reserves so that its `schema-refused: file` names the
/// file alone, is not yet in the passage read at [`SCHEMA_FILE_READ_AT`]. It
/// is refused now, and its test fails once the copy carries it, so it is
/// taken off this list when the copy moves.
pub const RESERVED_AHEAD_OF_THE_COPY: [&str; 1] = ["file"];

/// The prefixes no table name takes: the engine's, and the election's
/// indexes.
pub const RESERVED_PREFIXES: [&str; 2] = ["sqlite_", "field_elected_"];

/// **Template 1**, as the agent's Spec writes it in full: one table,
/// `entries`, keyed by `key`, a required `json` value, the election
/// `create-agent.sh` writes, and the query `entry`. Today's Prepare entries
/// are its rows (Spec 6.4).
pub const TEMPLATE_1: &str = r#"about = "Template 1: one entries table, a value under each key."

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
"#;

/// **The word a refusal carries**, the agent's `ConfigError` variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    Malformed,
    UnknownField,
    MissingField,
    BadValue,
}

impl Word {
    pub fn as_str(self) -> &'static str {
        match self {
            Word::Malformed => "Malformed",
            Word::UnknownField => "UnknownField",
            Word::MissingField => "MissingField",
            Word::BadValue => "BadValue",
        }
    }
}

/// **Why a file is refused**: the word, the field it names (empty for the
/// whole file) and a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub word: Word,
    pub field: String,
    pub why: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}: {}", self.word.as_str(), self.why)
        } else {
            write!(f, "{} at {}: {}", self.word.as_str(), self.field, self.why)
        }
    }
}

fn refused(word: Word, field: impl Into<String>, why: impl Into<String>) -> Refused {
    Refused {
        word,
        field: field.into(),
        why: why.into(),
    }
}

/// A column's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    Text,
    Integer,
    Boolean,
    Json,
}

impl ColumnType {
    pub fn as_str(self) -> &'static str {
        match self {
            ColumnType::Text => "text",
            ColumnType::Integer => "integer",
            ColumnType::Boolean => "boolean",
            ColumnType::Json => "json",
        }
    }

    pub fn parse(text: &str) -> Option<ColumnType> {
        Some(match text {
            "text" => ColumnType::Text,
            "integer" => ColumnType::Integer,
            "boolean" => ColumnType::Boolean,
            "json" => ColumnType::Json,
            _ => return None,
        })
    }
}

/// A named query's parameter type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterType {
    Text,
    Integer,
    Boolean,
}

impl ParameterType {
    pub fn as_str(self) -> &'static str {
        match self {
            ParameterType::Text => "text",
            ParameterType::Integer => "integer",
            ParameterType::Boolean => "boolean",
        }
    }

    pub fn parse(text: &str) -> Option<ParameterType> {
        Some(match text {
            "text" => ParameterType::Text,
            "integer" => ParameterType::Integer,
            "boolean" => ParameterType::Boolean,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub column_type: ColumnType,
    pub required: bool,
    pub about: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub about: Option<String>,
    pub key: String,
    pub columns: Vec<Column>,
}

impl Table {
    /// The column of `name`, where the table has one.
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub parameter_type: ParameterType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub name: String,
    pub about: Option<String>,
    pub sql: String,
    pub parameters: Vec<Parameter>,
}

/// **A schema file, judged**: its parts as written. The election is the
/// declaration screen's type ([`crate::declaration::state_election`]),
/// since its grammar is `[state-election]`'s unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaFile {
    pub about: Option<String>,
    pub tables: Vec<Table>,
    pub election: Option<crate::declaration::state_election::StateElection>,
    pub queries: Vec<Query>,
}

impl SchemaFile {
    /// The table of `name`, where the file declares one.
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.name == name)
    }
}

/// **Whether `name` is an identifier**: a lowercase ASCII letter, then at
/// most 62 lowercase ASCII letters, digits or underscores.
pub fn is_identifier(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 63
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
}

/// **Whether a table may take `name`**: none the store, the engine, the
/// election or the cutover's catalog holds.
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name) || RESERVED_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// **The file judged**, or the first refusal, in the agent's order: the
/// bound and the encoding, then the grammar, then each list in turn.
pub fn parse(source: &[u8]) -> Result<SchemaFile, Refused> {
    if source.len() > FILE_BOUND {
        return Err(refused(
            Word::Malformed,
            "",
            format!("a schema file is at most {FILE_BOUND} bytes"),
        ));
    }
    let text = std::str::from_utf8(source)
        .map_err(|_| refused(Word::Malformed, "", "a schema file is UTF-8"))?;
    let top: toml::Table = toml::from_str(text)
        .map_err(|e| refused(Word::Malformed, "", format!("not TOML: {}", e.message())))?;
    only(&top, "", &["about", "table", "election", "query"])?;
    let about = about_of(&top, "about")?;

    let mut tables: Vec<Table> = Vec::new();
    let table_list = list(&top, "table")?;
    if table_list.len() > TABLES_BOUND {
        return Err(refused(
            Word::BadValue,
            "table",
            format!("a schema file declares at most {TABLES_BOUND} tables"),
        ));
    }
    for (n, value) in table_list.iter().enumerate() {
        let at = format!("table.{n}");
        let table = table_of(value, &at)?;
        if tables.iter().any(|t| t.name == table.name) {
            return Err(refused(
                Word::BadValue,
                format!("{at}.name"),
                "names a table an earlier one names",
            ));
        }
        tables.push(table);
    }

    let election = match top.get("election") {
        None => None,
        Some(value) => Some(election_of(value)?),
    };

    let mut queries: Vec<Query> = Vec::new();
    let query_list = list(&top, "query")?;
    if query_list.len() > QUERIES_BOUND {
        return Err(refused(
            Word::BadValue,
            "query",
            format!("a schema file declares at most {QUERIES_BOUND} queries"),
        ));
    }
    for (n, value) in query_list.iter().enumerate() {
        let at = format!("query.{n}");
        let query = query_of(value, &at)?;
        if queries.iter().any(|q| q.name == query.name) {
            return Err(refused(
                Word::BadValue,
                format!("{at}.name"),
                "names a query an earlier one names",
            ));
        }
        queries.push(query);
    }

    Ok(SchemaFile {
        about,
        tables,
        election,
        queries,
    })
}

fn join(at: &str, member: &str) -> String {
    if at.is_empty() {
        member.to_owned()
    } else {
        format!("{at}.{member}")
    }
}

/// Every key of `table` one of `allowed`, else `UnknownField` naming it.
fn only(table: &toml::Table, at: &str, allowed: &[&str]) -> Result<(), Refused> {
    match table.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(key) => Err(refused(
            Word::UnknownField,
            join(at, key),
            "is not a member the schema file's grammar holds",
        )),
        None => Ok(()),
    }
}

fn table_at<'a>(value: &'a Toml, at: &str) -> Result<&'a toml::Table, Refused> {
    value
        .as_table()
        .ok_or_else(|| refused(Word::BadValue, at, "is not a table"))
}

/// An optional `about`: a string where present.
fn about_of(table: &toml::Table, at: &str) -> Result<Option<String>, Refused> {
    let key = at.rsplit('.').next().unwrap_or(at);
    match table.get(key) {
        None => Ok(None),
        Some(Toml::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(refused(Word::BadValue, at, "is a string")),
    }
}

/// A list member, the empty list where absent.
fn list<'a>(table: &'a toml::Table, at: &str) -> Result<&'a [Toml], Refused> {
    let key = at.rsplit('.').next().unwrap_or(at);
    match table.get(key) {
        None => Ok(&[]),
        Some(Toml::Array(items)) => Ok(items),
        Some(_) => Err(refused(Word::BadValue, at, "is a list")),
    }
}

fn required_string(table: &toml::Table, at: &str, key: &str) -> Result<String, Refused> {
    match table.get(key) {
        None => Err(refused(Word::MissingField, join(at, key), "is required")),
        Some(Toml::String(s)) => Ok(s.clone()),
        Some(_) => Err(refused(Word::BadValue, join(at, key), "is a string")),
    }
}

fn name_of(table: &toml::Table, at: &str) -> Result<String, Refused> {
    let name = required_string(table, at, "name")?;
    if !is_identifier(&name) {
        return Err(refused(
            Word::BadValue,
            join(at, "name"),
            "is a lowercase ASCII letter, then at most 62 lowercase ASCII letters, digits or underscores",
        ));
    }
    Ok(name)
}

fn table_of(value: &Toml, at: &str) -> Result<Table, Refused> {
    let t = table_at(value, at)?;
    only(t, at, &["name", "about", "key", "column"])?;
    let name = name_of(t, at)?;
    if is_reserved(&name) {
        return Err(refused(
            Word::BadValue,
            join(at, "name"),
            "is a name the agent's store, its engine or its later catalog holds for itself",
        ));
    }
    let about = about_of(t, &join(at, "about"))?;
    let key = match t.get("key") {
        None => return Err(refused(Word::MissingField, join(at, "key"), "is required")),
        Some(Toml::String(s)) => s.clone(),
        Some(_) => {
            return Err(refused(
                Word::BadValue,
                join(at, "key"),
                "names one column: a composite key is not in the grammar",
            ));
        }
    };
    let column_at = join(at, "column");
    let column_list = match t.get("column") {
        None => return Err(refused(Word::MissingField, column_at, "is required")),
        Some(Toml::Array(items)) => items,
        Some(_) => return Err(refused(Word::BadValue, column_at, "is a list")),
    };
    if column_list.is_empty() || column_list.len() > COLUMNS_BOUND {
        return Err(refused(
            Word::BadValue,
            column_at,
            format!("a table has 1 to {COLUMNS_BOUND} columns"),
        ));
    }
    let mut columns: Vec<Column> = Vec::new();
    for (m, value) in column_list.iter().enumerate() {
        let at = format!("{column_at}.{m}");
        let c = table_at(value, &at)?;
        only(c, &at, &["name", "type", "required", "about"])?;
        let name = name_of(c, &at)?;
        if columns.iter().any(|x| x.name == name) {
            return Err(refused(
                Word::BadValue,
                join(&at, "name"),
                "names a column an earlier one of the table names",
            ));
        }
        let column_type = match c.get("type") {
            None => {
                return Err(refused(
                    Word::MissingField,
                    join(&at, "type"),
                    "is required",
                ));
            }
            Some(Toml::String(s)) => ColumnType::parse(s).ok_or_else(|| {
                refused(
                    Word::BadValue,
                    join(&at, "type"),
                    "is text, integer, boolean or json",
                )
            })?,
            Some(_) => {
                return Err(refused(
                    Word::BadValue,
                    join(&at, "type"),
                    "is text, integer, boolean or json",
                ));
            }
        };
        let required = match c.get("required") {
            None => {
                return Err(refused(
                    Word::MissingField,
                    join(&at, "required"),
                    "is required: the flag defaults to neither",
                ));
            }
            Some(Toml::Boolean(b)) => *b,
            Some(_) => {
                return Err(refused(
                    Word::BadValue,
                    join(&at, "required"),
                    "is true or false",
                ));
            }
        };
        let about = about_of(c, &join(&at, "about"))?;
        columns.push(Column {
            name,
            column_type,
            required,
            about,
        });
    }
    match columns.iter().find(|c| c.name == key) {
        Some(c) if c.required => {}
        _ => {
            return Err(refused(
                Word::BadValue,
                join(at, "key"),
                "names a column of the table whose required is true",
            ));
        }
    }
    Ok(Table {
        name,
        about,
        key,
        columns,
    })
}

fn query_of(value: &Toml, at: &str) -> Result<Query, Refused> {
    let q = table_at(value, at)?;
    only(q, at, &["name", "about", "sql", "parameters"])?;
    let name = name_of(q, at)?;
    let about = about_of(q, &join(at, "about"))?;
    let sql = required_string(q, at, "sql")?;
    if sql.is_empty() || sql.len() > SQL_BOUND {
        return Err(refused(
            Word::BadValue,
            join(at, "sql"),
            format!("a query's statement is 1 to {SQL_BOUND} bytes"),
        ));
    }
    if sql
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    {
        return Err(refused(
            Word::BadValue,
            join(at, "sql"),
            "carries no control character but tab, line feed and carriage return",
        ));
    }
    let parameters_at = join(at, "parameters");
    let mut parameters: Vec<Parameter> = Vec::new();
    for (m, value) in list(q, &parameters_at)?.iter().enumerate() {
        let at = format!("{parameters_at}.{m}");
        let p = table_at(value, &at)?;
        only(p, &at, &["name", "type"])?;
        let name = name_of(p, &at)?;
        if parameters.iter().any(|x| x.name == name) {
            return Err(refused(
                Word::BadValue,
                join(&at, "name"),
                "names a parameter an earlier one of the query names",
            ));
        }
        let parameter_type = match p.get("type") {
            None => {
                return Err(refused(
                    Word::MissingField,
                    join(&at, "type"),
                    "is required",
                ));
            }
            Some(Toml::String(s)) => ParameterType::parse(s),
            Some(_) => None,
        }
        .ok_or_else(|| {
            refused(
                Word::BadValue,
                join(&at, "type"),
                "is text, integer or boolean",
            )
        })?;
        parameters.push(Parameter {
            name,
            parameter_type,
        });
    }
    Ok(Query {
        name,
        about,
        sql,
        parameters,
    })
}

/// **`[election]`**, `[state-election]`'s grammar unchanged: judged by the
/// declaration screen's parse, its members' kebab-case read as that parse's
/// names and its refusals named as this file names them.
fn election_of(value: &Toml) -> Result<crate::declaration::state_election::StateElection, Refused> {
    let t = table_at(value, "election")?;
    only(t, "election", &["all-kinds", "keys"])?;
    let mut map = Map::new();
    for (key, value) in t {
        let json = serde_json::to_value(value)
            .map_err(|e| refused(Word::BadValue, join("election", key), e.to_string()))?;
        map.insert(key.replace('-', "_"), json);
    }
    crate::declaration::state_election::parse(&Value::Object(map)).map_err(|r| {
        let field = r
            .field
            .replacen(crate::declaration::state_election::FIELD, "election", 1)
            .replace("all_kinds", "all-kinds")
            .replace('[', ".")
            .replace(']', "");
        let word = match r.kind {
            crate::declaration::Kind::Missing => Word::MissingField,
            crate::declaration::Kind::Unknown => Word::UnknownField,
            _ => Word::BadValue,
        };
        refused(word, field, r.why)
    })
}

#[cfg(test)]
mod tests;
