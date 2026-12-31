//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//! conforms: web-the-schema-is-edited-in-place-as-its-next-version
//!
//! **The schema's save, stage and version logic** (Spec 6.4, 6.5 act c):
//! the data cycle's left column (`surfaces::cycle_schema`), the one page
//! that edits a schema, writes through this module, and the Workbench's
//! State step stages through it. The page of a table's rows
//! (`surfaces::prepare_schema`) reads its identity shapes and a table's
//! words from here.
//!
//! - **The forms**: each form's fields read strictly, every field at most
//!   once ([`fields`]); the whole file's ([`parse_file`]), the Structure
//!   form's ([`parse_structure`], [`table_of`]), Stage's ([`parse_stage`]),
//!   New template's ([`parse_new`]) and Add's ([`parse_fixed`]).
//! - **A save's steps** in the admin writes' order (Spec 2.13): [`ready`]
//!   reads the session, mints the new version's identity, checks the grant
//!   (none 404 as an unknown agent, no `seed` 403, each with one refusal
//!   record) and resolves the version shown (unknown 404, no record); the
//!   page judges its content (422, no record); [`save_next`] writes the
//!   first record and the save over the newest number the page read, in a
//!   task bounded until its commit is sent.
//! - **A new template's steps**: [`new_asked`].
//! - **A staging's steps**: [`stage_asked`], and [`stage_said`] for what a
//!   staging that did not land answers.
//! - **The table's form's view** ([`structure_view`]), which the column's
//!   template draws.

use std::collections::BTreeMap;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::schema_file::{self, COLUMNS_BOUND, Column, ColumnType, SchemaFile, Table, TableKey};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::schema::{
    NEW, SAVE, STAGE, SchemaVersion, SchemaWrote, StageWrote, VersionSource, WRITE_LINE, name_fits,
};
use crate::store::{AgentId, Store};
use crate::surfaces::gate::Session;
use crate::surfaces::prompt_box::{strict, version_of};
use crate::surfaces::reading::{Seams, fault, not_found, session_of};

/// The form posted is not one of this page's, or names a field twice.
pub const NOT_THE_FORM: &str = "The form is not one of the schema's forms.";

/// A file whose queries cannot be proved, where the build carries no
/// engine.
pub const NOT_PROVED_HERE: &str = "not proved: this build carries no engine";

/// The grant lacks `seed`.
pub const NOT_GRANTED: &str = "Your grants lack seed.";
/// The session or the grant ended before the write.
pub const GONE: &str =
    "Your session or the grant carrying seed ended before the write, so nothing was written.";

// ---------------------------------------------------------------- forms

/// **A form's fields**, each decoded strictly and given at most once, every
/// name admitted by `admit`; else none.
pub(crate) fn fields(
    body: &[u8],
    admit: impl Fn(&str) -> bool,
) -> Option<BTreeMap<String, String>> {
    let mut found = BTreeMap::new();
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &b""[..]),
        };
        let key = strict(key)?;
        if !admit(&key) || found.contains_key(&key) {
            return None;
        }
        found.insert(key, strict(value)?);
    }
    Some(found)
}

/// Whether `id` is of a version's identity's shape, `sv-` and 16 hex
/// digits.
pub fn is_version_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("sv-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **A textarea's text as the person saw it**: a browser sends a
/// textarea's line breaks as CR LF whatever the field held, so they are
/// read back as the line feeds the field showed.
pub(crate) fn as_shown(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// **The whole file's form**: `version` (the version shown), `read` (the
/// template's newest number the page read) and `text`, each once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileForm {
    pub version: String,
    pub read: i64,
    pub text: String,
}

pub fn parse_file(body: &[u8]) -> Result<FileForm, &'static str> {
    let mut f = fields(body, |k| matches!(k, "version" | "read" | "text")).ok_or(NOT_THE_FORM)?;
    let version = f
        .remove("version")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_FORM)?;
    let read = f
        .remove("read")
        .as_deref()
        .and_then(version_of)
        .filter(|r| *r >= 1)
        .ok_or(NOT_THE_FORM)?;
    let text = as_shown(&f.remove("text").ok_or(NOT_THE_FORM)?);
    Ok(FileForm {
        version,
        read,
        text,
    })
}

/// Which table the table's form edits: one of the file's, or a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableAt {
    Index(usize),
    New,
}

impl TableAt {
    pub(crate) fn of(raw: &str) -> Option<TableAt> {
        if raw == "new" {
            return Some(TableAt::New);
        }
        (!raw.is_empty() && raw.len() <= 3 && raw.bytes().all(|b| b.is_ascii_digit()))
            .then(|| raw.parse().ok().map(TableAt::Index))
            .flatten()
    }

    pub(crate) fn word(self) -> String {
        match self {
            TableAt::Index(n) => n.to_string(),
            TableAt::New => "new".to_owned(),
        }
    }
}

/// **One column as the table's form posts it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnForm {
    pub name: String,
    pub column_type: String,
    pub required: bool,
    pub about: String,
    pub remove: bool,
}

/// **A table's form**: `version`, `read`, `table`, the table's
/// `name`, `about`, `key` (a column's number) and `key2` (a second key
/// column's number, empty for none), and for each column `n`
/// from 0, `cN_name`, `cN_type`, `cN_about`, and where checked
/// `cN_required` and `cN_remove`; the last numbered column is the empty row
/// Add column offers, taken where its name is filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureForm {
    pub version: String,
    pub read: i64,
    pub table: TableAt,
    pub name: String,
    pub about: String,
    pub key: Option<usize>,
    /// **The key's second column**, where the key has two.
    pub key2: Option<usize>,
    pub columns: Vec<ColumnForm>,
    /// **The Add column row's number**, which the form names (`add`), so
    /// that only that row is left out when it is left empty, and a column
    /// whose name was cleared is judged, never dropped (CodeRabbit on #443).
    pub add: Option<usize>,
}

impl StructureForm {
    /// Whether column `n` is the Add column row, left empty.
    pub(crate) fn untouched_add(&self, n: usize) -> bool {
        self.add == Some(n)
            && self
                .columns
                .get(n)
                .is_some_and(|c| c.name.trim().is_empty() && c.about.trim().is_empty())
    }
}

/// A column member's name, `cN_member`, as its number and member.
fn column_member(key: &str) -> Option<(usize, &str)> {
    let rest = key.strip_prefix('c')?;
    let (n, member) = rest.split_once('_')?;
    let n: usize = (!n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()))
        .then(|| n.parse().ok())
        .flatten()?;
    (n <= COLUMNS_BOUND && matches!(member, "name" | "type" | "about" | "required" | "remove"))
        .then_some((n, member))
}

pub fn parse_structure(body: &[u8]) -> Result<StructureForm, &'static str> {
    let mut f = fields(body, |k| {
        matches!(
            k,
            "version" | "read" | "table" | "name" | "about" | "key" | "key2" | "add"
        ) || column_member(k).is_some()
    })
    .ok_or(NOT_THE_FORM)?;
    let version = f
        .remove("version")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_FORM)?;
    let read = f
        .remove("read")
        .as_deref()
        .and_then(version_of)
        .filter(|r| *r >= 1)
        .ok_or(NOT_THE_FORM)?;
    let table = f
        .remove("table")
        .as_deref()
        .and_then(TableAt::of)
        .ok_or(NOT_THE_FORM)?;
    let name = f.remove("name").ok_or(NOT_THE_FORM)?;
    let about = f.remove("about").unwrap_or_default();
    let key = match f.remove("key") {
        None => None,
        Some(k) => Some(
            version_of(&k)
                .and_then(|k| usize::try_from(k).ok())
                .ok_or(NOT_THE_FORM)?,
        ),
    };
    let key2 = match f.remove("key2") {
        None => None,
        Some(k) if k.is_empty() => None,
        Some(k) => Some(
            version_of(&k)
                .and_then(|k| usize::try_from(k).ok())
                .ok_or(NOT_THE_FORM)?,
        ),
    };
    let add = match f.remove("add") {
        None => None,
        Some(a) => Some(
            version_of(&a)
                .and_then(|a| usize::try_from(a).ok())
                .ok_or(NOT_THE_FORM)?,
        ),
    };
    let mut columns = Vec::new();
    for n in 0..=COLUMNS_BOUND {
        let Some(name) = f.remove(&format!("c{n}_name")) else {
            break;
        };
        let column_type = f.remove(&format!("c{n}_type")).ok_or(NOT_THE_FORM)?;
        let flag = |f: &mut BTreeMap<String, String>, member: &str| {
            f.remove(&format!("c{n}_{member}"))
                .map(|v| v == "on")
                .unwrap_or(false)
        };
        let required = flag(&mut f, "required");
        let remove = flag(&mut f, "remove");
        let about = f.remove(&format!("c{n}_about")).unwrap_or_default();
        columns.push(ColumnForm {
            name,
            column_type,
            required,
            about,
            remove,
        });
    }
    // A member of a column past the first gap is not the form's.
    if !f.is_empty() {
        return Err(NOT_THE_FORM);
    }
    Ok(StructureForm {
        version,
        read,
        table,
        name,
        about,
        key,
        key2,
        columns,
        add,
    })
}

/// **The table the table's form describes**: each column kept unless
/// removed, the Add column row left out where it is left empty, the key the
/// column of its number (empty where none is marked, which the parse
/// refuses with its words), and two columns where a second is marked, in
/// that order (one column twice where both marks name it, which the parse
/// refuses). A column whose name was cleared is kept with
/// its empty name, which the parse refuses: clearing a name never removes
/// a column; Remove does.
pub fn table_of(form: &StructureForm) -> Result<Table, &'static str> {
    let name_at = |k: Option<usize>| {
        k.and_then(|k| form.columns.get(k))
            .map(|c| c.name.trim().to_owned())
            .unwrap_or_default()
    };
    let key = match form.key2 {
        None => TableKey::One(name_at(form.key)),
        Some(_) => TableKey::Two([name_at(form.key), name_at(form.key2)]),
    };
    let mut columns = Vec::new();
    for (n, c) in form.columns.iter().enumerate() {
        if c.remove || form.untouched_add(n) {
            continue;
        }
        columns.push(Column {
            name: c.name.trim().to_owned(),
            column_type: ColumnType::parse(&c.column_type).ok_or(NOT_THE_FORM)?,
            required: c.required,
            about: (!c.about.is_empty()).then(|| c.about.clone()),
        });
    }
    Ok(Table {
        name: form.name.trim().to_owned(),
        about: (!form.about.is_empty()).then(|| form.about.clone()),
        key,
        columns,
        // The form holds no search index and no `access`: `with_table` keeps
        // the saved ones.
        search: None,
        access: None,
    })
}

/// **The Stage form**: `version`, the version to stage, and `read`, the
/// version staged as the page showed it (empty for none).
pub fn parse_stage(body: &[u8]) -> Result<(String, Option<String>), &'static str> {
    let mut f = fields(body, |k| matches!(k, "version" | "read")).ok_or(NOT_THE_FORM)?;
    let version = f
        .remove("version")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_FORM)?;
    let read = match f.remove("read").ok_or(NOT_THE_FORM)? {
        r if r.is_empty() => None,
        r if is_version_id(&r) => Some(r),
        _ => return Err(NOT_THE_FORM),
    };
    Ok((version, read))
}

/// **The New template form**: `name` and `from`, the version it starts
/// from.
pub fn parse_new(body: &[u8]) -> Result<(String, String), &'static str> {
    let mut f = fields(body, |k| matches!(k, "name" | "from")).ok_or(NOT_THE_FORM)?;
    let name = f.remove("name").ok_or(NOT_THE_FORM)?;
    let from = f
        .remove("from")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_FORM)?;
    Ok((name, from))
}

/// **Which fixed tables an Add writes**: `routes`, or the eight
/// vocabulary tables, each the one not yet declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixed {
    Routes,
    Vocabulary,
}

impl Fixed {
    /// **What a version that declares them already is said to do**: why an
    /// Add of them is refused.
    pub fn held(self) -> &'static str {
        match self {
            Fixed::Routes => "This version declares routes already.",
            Fixed::Vocabulary => "This version declares the eight vocabulary tables already.",
        }
    }
}

/// **The Add form**: `version`, the version shown, `read`, the newest
/// read, and `which`, `routes` or `vocabulary`.
pub fn parse_fixed(body: &[u8]) -> Result<(String, i64, Fixed), &'static str> {
    let mut f = fields(body, |k| matches!(k, "version" | "read" | "which")).ok_or(NOT_THE_FORM)?;
    let version = f
        .remove("version")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_FORM)?;
    let read = f
        .remove("read")
        .as_deref()
        .and_then(version_of)
        .ok_or(NOT_THE_FORM)?;
    let which = match f.remove("which").as_deref() {
        Some("routes") => Fixed::Routes,
        Some("vocabulary") => Fixed::Vocabulary,
        _ => return Err(NOT_THE_FORM),
    };
    Ok((version, read, which))
}

/// **The tables an Add writes into `file`**: `routes` with each column
/// said, as template 1's second version says it, or each of the eight not
/// declared yet; none where the file declares them already.
pub fn fixed_tables(file: &SchemaFile, which: Fixed) -> Vec<Table> {
    match which {
        Fixed::Routes if file.declares_routes() => Vec::new(),
        Fixed::Routes => schema_file::parse(schema_file::TEMPLATE_1_V2.as_bytes())
            .ok()
            .and_then(|t| t.table(schema_file::fixed::ROUTES).cloned())
            .into_iter()
            .collect(),
        Fixed::Vocabulary => schema_file::fixed::vocabulary_tables()
            .iter()
            .filter(|shape| file.table(shape.name).is_none())
            .map(schema_file::fixed::Shape::table)
            .collect(),
    }
}

// ---------------------------------------------------------------- the table's form's view

/// One column row of the table's form.
pub(crate) struct ColumnRow {
    pub(crate) n: usize,
    pub(crate) name: String,
    pub(crate) column_type: String,
    pub(crate) required: bool,
    pub(crate) key: bool,
    /// Whether the column is the key's second.
    pub(crate) key2: bool,
    pub(crate) about: String,
}

/// **The table's form's view**: the selected table as its form draws it.
pub(crate) struct StructureView {
    pub(crate) table: String,
    pub(crate) is_new: bool,
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) rows: Vec<ColumnRow>,
    /// The empty row Add column offers, its number; none past the bound.
    pub(crate) add: Option<usize>,
    /// Whether no column is marked the key's second.
    pub(crate) one_key: bool,
    /// The table's search index as saved, said, where it carries one.
    pub(crate) search: Option<String>,
    /// What a running agent may do to the saved table, said; none on a new
    /// one.
    pub(crate) access: Option<&'static str>,
}

/// **What the table's form keeps of a table's search index.**
pub(crate) const SEARCH_KEPT: &str =
    "This form keeps the search index as saved; the whole file changes it.";

/// **What the table's form keeps of a table's `access`.**
pub(crate) const ACCESS_KEPT: &str = "This form keeps that as saved; the whole file changes it.";

/// **A table's search index, said** on the parts' lists and the form: its
/// name and its columns.
pub(crate) fn searched_by(table: &Table) -> Option<String> {
    table
        .search
        .as_ref()
        .map(|s| format!("searched by {} over {}", s.name, s.columns.join(", ")))
}

/// **A trace filter rule, said** on the parts' lists: the kind it catches,
/// the conditions, the table it fills and each member it copies.
pub(crate) fn rule_said(rule: &schema_file::rule::Rule) -> String {
    use schema_file::rule::Equals;
    let mut said = format!("each {}", rule.kind);
    for (n, c) in rule.conditions.iter().enumerate() {
        let equals = match &c.equals {
            Equals::Text(text) => schema_file::write::quoted(text),
            Equals::Integer(n) => n.to_string(),
            Equals::Boolean(flag) => flag.to_string(),
        };
        said.push_str(if n == 0 { " whose " } else { " and " });
        said.push_str(&format!("{} is {equals}", c.path));
    }
    said.push_str(&format!(" fills {}", rule.table));
    for (n, c) in rule.copies.iter().enumerate() {
        said.push_str(if n == 0 { ": " } else { ", " });
        said.push_str(&format!("{} from {}", c.column, c.path));
    }
    said
}

/// **The table's form's view** for `selected`, or the form as typed where a
/// save was refused.
pub(crate) fn structure_view(
    file: &SchemaFile,
    selected: TableAt,
    kept: Option<&StructureForm>,
) -> StructureView {
    let (table, name, about, rows) = match kept {
        Some(form) => {
            let rows: Vec<ColumnRow> = form
                .columns
                .iter()
                .enumerate()
                // Kept as typed, an incomplete row among them; only a
                // removed column and the Add column row left empty go.
                .filter(|(n, c)| !c.remove && !form.untouched_add(*n))
                .map(|(n, c)| ColumnRow {
                    n,
                    name: c.name.clone(),
                    column_type: c.column_type.clone(),
                    required: c.required,
                    key: form.key == Some(n),
                    key2: form.key2 == Some(n),
                    about: c.about.clone(),
                })
                .collect();
            (form.table, form.name.clone(), form.about.clone(), rows)
        }
        None => match selected {
            TableAt::Index(i) if i < file.tables.len() => {
                let t = &file.tables[i];
                let rows = t
                    .columns
                    .iter()
                    .map(|c| ColumnRow {
                        n: 0,
                        name: c.name.clone(),
                        column_type: c.column_type.as_str().to_owned(),
                        required: c.required,
                        key: t.key.columns().first() == Some(&c.name),
                        key2: t.key.columns().get(1) == Some(&c.name),
                        about: c.about.clone().unwrap_or_default(),
                    })
                    .collect();
                (
                    selected,
                    t.name.clone(),
                    t.about.clone().unwrap_or_default(),
                    rows,
                )
            }
            _ => (TableAt::New, String::new(), String::new(), Vec::new()),
        },
    };
    // The rows numbered again from 0, so the form posts them without a
    // gap.
    let rows: Vec<ColumnRow> = rows
        .into_iter()
        .enumerate()
        .map(|(n, row)| ColumnRow { n, ..row })
        .collect();
    let add = (rows.len() < COLUMNS_BOUND).then_some(rows.len());
    let one_key = !rows.iter().any(|r| r.key2);
    let search = match table {
        TableAt::Index(n) => file.tables.get(n).and_then(searched_by),
        TableAt::New => None,
    };
    let access = match table {
        TableAt::Index(n) => file.tables.get(n).map(|t| file.access(&t.name).said()),
        TableAt::New => None,
    };
    StructureView {
        table: table.word(),
        is_new: table == TableAt::New,
        name,
        about,
        rows,
        add,
        one_key,
        search,
        access,
    }
}

// ---------------------------------------------------------------- a write's steps

/// **The grant on a write, before any reference is resolved**: none answers
/// as an unknown agent, one not carrying `seed` is refused, each with one
/// refusal record naming the write's target.
pub(crate) async fn granted(
    store: &Store,
    person: &str,
    id: &AgentId,
    target: Target<'_>,
    action: &str,
) -> Result<(), Response> {
    let verbs = store.verbs_on(person, id).await.map_err(fault)?;
    let (status, why) = if verbs.is_empty() {
        (StatusCode::NOT_FOUND, "no grant on the agent")
    } else if !verbs.contains(WRITE_LINE) {
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    } else {
        return Ok(());
    };
    let principal = Principal::Person {
        person_id: person,
        method: PersonMethod::Session,
    };
    Err(
        match store.audit_refusal(principal, target, action, why).await {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// **A write's answer, its first record closed**: a write that did not
/// land answers its first record as failed; an error whose commit is in
/// doubt leaves it for the sweep, as every write's does.
pub(crate) async fn closed<W>(
    store: &Store,
    first: &str,
    wrote: anyhow::Result<W>,
    landed: impl Fn(&W) -> bool,
) -> Result<W, Response> {
    let unknown = crate::store::commit::outcome_unknown(&wrote);
    match wrote {
        Ok(w) => {
            if !landed(&w) {
                let _ = store.audit_outcome(first, false).await;
            }
            Ok(w)
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(first, false).await;
            }
            Err(fault(e))
        }
    }
}

/// The agent's identity, parsed once its shape is checked.
pub(crate) fn agent_of(agent: &str) -> Option<AgentId> {
    crate::store::identity::is_agent_id(agent)
        .then(|| agent.parse().ok())
        .flatten()
}

/// An agent asked for that is not of its identity's shape.
pub(crate) fn not_an_agent() -> Response {
    (
        StatusCode::BAD_REQUEST,
        "the agent asked for is not of its identity's shape",
    )
        .into_response()
}

/// **What a save's write answered**, in the column's words: the status, the
/// sentence, and where it landed the version's identity and number.
pub(crate) fn save_said(wrote: &SchemaWrote, version_id: &str, name: &str) -> (StatusCode, String) {
    match wrote {
        SchemaWrote::Done(n) => (
            StatusCode::SEE_OTHER,
            format!("Saved {name} v{n} ({version_id})."),
        ),
        SchemaWrote::Refused(r) => (StatusCode::UNPROCESSABLE_ENTITY, format!("Refused: {r}.")),
        SchemaWrote::Stale(n) => (
            StatusCode::CONFLICT,
            format!(
                "{name} has a newer version since the page was read: v{n} is the newest now. Load it, or read the page again, to save over it."
            ),
        ),
        SchemaWrote::Unchanged => (
            StatusCode::CONFLICT,
            format!("Nothing changed: the text is {name}'s newest version's, byte for byte."),
        ),
        SchemaWrote::BadName => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "A template's name is one line of 1 to 100 bytes.".to_owned(),
        ),
        SchemaWrote::NameTaken => (
            StatusCode::CONFLICT,
            "Another template has that name, without regard to case.".to_owned(),
        ),
        SchemaWrote::Unknown => (
            StatusCode::NOT_FOUND,
            "The version shown is no longer known, so nothing was written.".to_owned(),
        ),
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE.to_owned()),
    }
}

/// **A refusal of a file, with its line**: the parse's words, and the line
/// of `text` holding the field it names.
pub(crate) fn refused_at(text: &str, r: &schema_file::Refused) -> String {
    let line = schema_file::lines::line_of(text, &r.field);
    if r.field.is_empty() {
        format!("Refused at line {line}: {}: {}.", r.word.as_str(), r.why)
    } else {
        format!(
            "Refused at line {line} ({}): {}: {}.",
            r.field,
            r.word.as_str(),
            r.why
        )
    }
}

/// A template's name, or its identity where it cannot be read.
pub(crate) async fn schema_name(store: &Store, schema_id: &str) -> String {
    match store.schema_templates().await {
        Ok(templates) => templates
            .into_iter()
            .find(|t| t.schema_id == schema_id)
            .map_or_else(|| schema_id.to_owned(), |t| t.name),
        Err(_) => schema_id.to_owned(),
    }
}

/// The most misfits a refused staging names; the rest are counted.
pub const MISFITS_NAMED: usize = 10;

/// The most characters of a row's key a misfit shows.
const KEY_SHOWN: usize = 64;

/// **A staging refused for rows the version does not take**, in words: a
/// table refused whole (its key column changed while it holds rows) said
/// as a table to empty, apart from the rows the version refuses one by one
/// (CodeRabbit on #443); the first [`MISFITS_NAMED`] of each said by table
/// and key, and how many more.
pub fn misfits_said(misfits: &[crate::store::state_row::Misfit]) -> String {
    let (tables, rows): (Vec<_>, Vec<_>) = misfits.iter().partition(|m| m.key.is_none());
    let mut said =
        "This version does not fit what the agent holds, so nothing is staged.".to_owned();
    if !tables.is_empty() {
        said.push_str(&format!(
            " {} its key column while {} rows: empty {} first, or keep the key column as it is.",
            match tables.len() {
                1 => "One table changes".to_owned(),
                n => format!("{n} tables change"),
            },
            if tables.len() == 1 {
                "it holds"
            } else {
                "they hold"
            },
            if tables.len() == 1 { "it" } else { "them" },
        ));
        for m in tables.iter().take(MISFITS_NAMED) {
            said.push_str(&format!(" Table {}: {}.", m.table, m.why));
        }
        if tables.len() > MISFITS_NAMED {
            said.push_str(&format!(
                " And {} more tables.",
                tables.len() - MISFITS_NAMED
            ));
        }
    }
    if !rows.is_empty() {
        said.push_str(&format!(
            " {} the version refuses: remove {} or import {} again, or stage a version that takes {}.",
            match rows.len() {
                1 => "One row held is a row".to_owned(),
                n => format!("{n} rows held are rows"),
            },
            if rows.len() == 1 { "it" } else { "them" },
            if rows.len() == 1 { "it" } else { "them" },
            if rows.len() == 1 { "it" } else { "them" },
        ));
        for m in rows.iter().take(MISFITS_NAMED) {
            let key = m.key.as_deref().unwrap_or_default();
            let shown: String = key.chars().take(KEY_SHOWN).collect();
            let cut = if shown.len() < key.len() { "..." } else { "" };
            said.push_str(&format!(" Table {}, key {shown}{cut}: {}.", m.table, m.why));
        }
        if rows.len() > MISFITS_NAMED {
            said.push_str(&format!(" And {} more rows.", rows.len() - MISFITS_NAMED));
        }
    }
    said
}

// ---------------------------------------------------------------- the shared steps

/// **A save made ready**: the session, the agent, the identity minted for
/// the version the save makes, and the version the page showed.
pub(crate) struct Ready {
    pub(crate) session: Session,
    pub(crate) id: AgentId,
    pub(crate) version_id: String,
    pub(crate) shown: SchemaVersion,
}

/// **A save's steps before its content is judged** (Spec 2.13, 6.4): the
/// session; the identity of
/// the version the save would make, minted so that a refusal names it; the
/// grant ([`SAVE`]: none answers as an unknown agent, one not carrying
/// `seed` 403, each with one refusal record); then the version shown
/// resolved, an unknown one 404 with no record.
pub(crate) async fn ready(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    id: AgentId,
    shown: &str,
) -> Result<Ready, Response> {
    let session = session_of(store, &seams.policy, headers).await?;
    let version_id = store.mint_key("sv").await.map_err(fault)?;
    granted(
        store,
        &session.person_id,
        &id,
        Target::SchemaVersion(&version_id),
        SAVE,
    )
    .await?;
    let shown = match store.schema_version(shown).await {
        Ok(Some(shown)) => shown,
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    };
    Ok(Ready {
        session,
        id,
        version_id,
        shown,
    })
}

/// **A saved version's file**, read by the rules of its day
/// ([`schema_file::parse_saved`]); a post asks [`not_a_base`] first, so one
/// that does not read here is the server's fault.
pub(crate) fn saved_file(shown: &SchemaVersion) -> Result<SchemaFile, Box<Response>> {
    schema_file::parse_saved(shown.text.as_bytes()).map_err(|_| {
        Box::new(fault(anyhow::anyhow!(
            "a saved schema version does not parse: {}",
            shown.version_id
        )))
    })
}

/// **Why a stored version that today's rules for a saved version refuse is
/// no base** (Spec 6.4), with the reader's reason: said wherever an act
/// that would start from it is drawn or posted. None for a version that
/// reads.
pub(crate) fn not_a_base(shown: &SchemaVersion) -> Option<String> {
    schema_file::parse_saved(shown.text.as_bytes())
        .err()
        .map(|r| {
            format!(
                "This version was saved under an older rule and does not read under today's, so it cannot be staged or be the base of a new version: {r}. Its text can be corrected in the whole file and saved as the next version."
            )
        })
}

/// **Why no row is written under a staged version that does not read** (Spec
/// 6.4), with the reader's reason: the answer to an import from a page drawn
/// before the rule that refuses it.
pub(crate) fn staged_unread(why: &schema_file::Refused) -> Response {
    let said = format!(
        "The schema staged for this agent was saved under an older rule and does not read under today's: {why}. Stage a version that reads, then load the page of rows again."
    );
    (StatusCode::CONFLICT, said).into_response()
}

/// [`staged_unread`] for a row's form, which names the version its page was
/// drawn from. That one may not be staged any more.
pub(crate) fn posted_unread(why: &schema_file::Refused) -> Response {
    let said = format!(
        "The schema version that this page was drawn from was saved under an older rule and does not read under today's: {why}. Load the page of rows again. Where it still shows that version, stage one that reads."
    );
    (StatusCode::CONFLICT, said).into_response()
}

/// **The version shown with one table edited, written afresh**
/// ([`schema_file::write`]): the table at `at` replaced by `edited`, or
/// `edited` appended as a new table; its place and the file's text. **The
/// form holds no search index and no `access`, so the table's saved ones are
/// kept**; an edit they no longer fit, a searched column removed for one, is
/// refused by the parse naming it. A place the version does not hold is not the form's (400).
pub(crate) fn with_table(
    shown: &SchemaVersion,
    at: TableAt,
    mut edited: Table,
) -> Result<(usize, String), Box<Response>> {
    let mut file = saved_file(shown)?;
    let at = match at {
        TableAt::Index(n) if n < file.tables.len() => {
            edited.search = file.tables[n].search.take();
            edited.access = file.tables[n].access;
            file.tables[n] = edited;
            n
        }
        TableAt::Index(_) => {
            return Err(Box::new(
                (StatusCode::BAD_REQUEST, NOT_THE_FORM).into_response(),
            ));
        }
        TableAt::New => {
            file.tables.push(edited);
            file.tables.len() - 1
        }
    };
    Ok((at, schema_file::write::write(&file)))
}

/// **The first record and the save** (Spec 2.13, 6.4): `text` saved as
/// the next version of the template the version shown belongs to, based on
/// it, over `read`, the newest number the page read; from its first record
/// to its outcome in a task bounded until its commit is sent, a save that
/// did not land answering its record failed. The caller judged `text`
/// first; the store judges it again under its lock.
pub(crate) async fn save_next(
    store: &Store,
    seams: &Seams,
    ready: &Ready,
    text: &str,
    source: VersionSource,
    read: i64,
) -> Result<SchemaWrote, Response> {
    let store = store.clone();
    let (session_id, person) = (ready.session.session_id, ready.session.person_id.clone());
    let (id, version_id) = (ready.id.clone(), ready.version_id.clone());
    let (schema_id, based_on) = (
        ready.shown.schema_id.clone(),
        ready.shown.version_id.clone(),
    );
    let text = text.to_owned();
    super::admin::step_four_with(&seams.policy, async move {
        let first = store
            .state_first(&person, Target::SchemaVersion(&version_id), SAVE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .save_schema_version(
                session_id,
                &person,
                &id,
                &schema_id,
                &version_id,
                &text,
                source,
                &based_on,
                read,
                &first,
            )
            .await;
        closed(&store, &first, wrote, |w| matches!(w, SchemaWrote::Done(_))).await
    })
    .await
}

/// **A new template's steps** (Spec 2.13, 6.4): the session, the grant
/// ([`NEW`], target the new template), the version `from` resolved (unknown
/// 404, no record), a version that is no base ([`not_a_base`]) and the name
/// judged (no record), then the first record and the template, its version 1
/// `from`'s bytes. What came of it, with the identity of that version, or
/// why `from` is no base.
pub(crate) async fn new_asked(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    id: &AgentId,
    from: &str,
    name: &str,
) -> Result<Result<(SchemaWrote, String), String>, Response> {
    let session = session_of(store, &seams.policy, headers).await?;
    let schema_id = store.mint_key("sc").await.map_err(fault)?;
    let version_id = store.mint_key("sv").await.map_err(fault)?;
    granted(
        store,
        &session.person_id,
        id,
        Target::Schema(&schema_id),
        NEW,
    )
    .await?;
    let source = match store.schema_version(from).await {
        Ok(Some(source)) => source,
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    };
    if let Some(said) = not_a_base(&source) {
        return Ok(Err(said));
    }
    if !name_fits(name) {
        return Ok(Ok((SchemaWrote::BadName, version_id)));
    }
    let (store, id, name) = (store.clone(), id.clone(), name.to_owned());
    let made = version_id.clone();
    let wrote = super::admin::step_four_with(&seams.policy, async move {
        let first = store
            .state_first(&session.person_id, Target::Schema(&schema_id), NEW)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .new_schema(
                session.session_id,
                &session.person_id,
                &id,
                &schema_id,
                &name,
                &version_id,
                &source.text,
                VersionSource::File,
                Some(&source.version_id),
                &first,
            )
            .await;
        closed(&store, &first, wrote, |w| matches!(w, SchemaWrote::Done(_))).await
    })
    .await?;
    Ok(Ok((wrote, made)))
}

/// **A staging's steps** (Spec 2.13, 6.4): the session,
/// the grant ([`STAGE`], target the agent), the version resolved (unknown
/// 404, no record), one that is no base ([`not_a_base`], no record), then
/// the first record and the staging over `read`, the version staged as the
/// page showed it. What came of it, or why the version is no base.
pub(crate) async fn stage_asked(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    id: &AgentId,
    version: &str,
    read: Option<&str>,
) -> Result<Result<StageWrote, String>, Response> {
    let session = session_of(store, &seams.policy, headers).await?;
    granted(
        store,
        &session.person_id,
        id,
        Target::Agent(id.as_str()),
        STAGE,
    )
    .await?;
    let shown = match store.schema_version(version).await {
        Ok(Some(shown)) => shown,
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    };
    if let Some(said) = not_a_base(&shown) {
        return Ok(Err(said));
    }
    let store = store.clone();
    let (id, version, read) = (id.clone(), version.to_owned(), read.map(str::to_owned));
    let wrote = super::admin::step_four_with(&seams.policy, async move {
        let first = store
            .state_first(&session.person_id, Target::Agent(id.as_str()), STAGE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .stage_schema(
                session.session_id,
                &session.person_id,
                &id,
                &version,
                read.as_deref(),
                &first,
            )
            .await;
        closed(&store, &first, wrote, |w| matches!(w, StageWrote::Done(_))).await
    })
    .await?;
    Ok(Ok(wrote))
}

/// **What a staging that did not land answers**, in the column's words: a
/// staging that moved, the version staged already, rows the version does
/// not take, or another version laid. None for a staging that landed, one
/// whose authority ended and an unknown version, which the page answers
/// without redrawing itself.
pub(crate) async fn stage_said(
    store: &Store,
    id: &AgentId,
    wrote: &StageWrote,
) -> Option<(StatusCode, String)> {
    Some(match wrote {
        StageWrote::Done(_) | StageWrote::AuthorityGone | StageWrote::Unknown => return None,
        StageWrote::Stale(now) => {
            let now = match now {
                Some(v) => match store.staged_schema(id).await {
                    Ok(Some(s)) if s.version.version_id == *v => {
                        format!("{} v{} is staged now", s.schema_name, s.version.version)
                    }
                    _ => format!("{v} is staged now"),
                },
                None => "none is staged now".to_owned(),
            };
            (
                StatusCode::CONFLICT,
                format!(
                    "The staged version moved since the page was read: {now}. Read the page again to stage over it."
                ),
            )
        }
        StageWrote::Unchanged => (
            StatusCode::CONFLICT,
            "That version is the one staged already.".to_owned(),
        ),
        StageWrote::Misfits(misfits) => (StatusCode::CONFLICT, misfits_said(misfits)),
        StageWrote::Laid(laid) => (
            StatusCode::CONFLICT,
            format!(
                "{laid} is laid on the agent, so no other version is staged: a changed schema is a new agent."
            ),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The schema column's forms are read strictly.**
    ///
    /// Perturbation: keep a `%` not before two hex digits as it stands, in
    /// `prompt_box::strict`, and the about `a%QZb` is read.
    #[test]
    fn the_structure_form_is_read_strictly() {
        let body = b"version=sv-0000000000000001&read=1&table=0&name=entries&about=&key=0&c0_name=key&c0_type=text&c0_required=on&c0_about=&c1_name=value&c1_type=json&c1_required=on&c1_about=x&c2_name=&c2_type=text&c2_about=&add=2";
        let form = parse_structure(body).expect("the form");
        assert_eq!(form.columns.len(), 3);
        assert_eq!(form.key, Some(0));
        assert_eq!(form.add, Some(2));
        let table = table_of(&form).unwrap();
        assert_eq!(
            table.columns.len(),
            2,
            "the Add column row left empty is left out"
        );
        assert_eq!(table.key, schema_file::TableKey::from("key"));
        // A field twice, a field not the form's, a column past a gap.
        assert!(
            parse_structure(b"version=sv-0000000000000001&read=1&read=2&table=0&name=t").is_err()
        );
        assert!(
            parse_structure(b"version=sv-0000000000000001&read=1&table=0&name=t&sql=x").is_err()
        );
        assert!(
            parse_structure(
                b"version=sv-0000000000000001&read=1&table=0&name=t&c1_name=a&c1_type=text"
            )
            .is_err()
        );
        assert!(parse_structure(b"version=sv-1&read=1&table=0&name=t").is_err());
        let about =
            |a: &str| format!("version=sv-0000000000000001&read=1&table=0&name=t&about={a}");
        assert!(parse_structure(about("a%25QZ").as_bytes()).is_ok());
        assert!(parse_structure(about("a%QZb").as_bytes()).is_err());
    }

    /// **The free text of the file form and of the New template form** is
    /// refused with a `%` not before two hex digits.
    ///
    /// Perturbation: keep such a `%` as it stands, in `prompt_box::strict`,
    /// and both forms are read.
    #[test]
    fn a_malformed_escape_refuses_the_file_and_the_new_template_forms() {
        let file = |t: &str| format!("version=sv-0000000000000001&read=1&text={t}");
        assert_eq!(parse_file(file("a%25QZ").as_bytes()).unwrap().text, "a%QZ");
        assert!(parse_file(file("a%QZb").as_bytes()).is_err());
        let new = |n: &str| format!("name={n}&from=sv-0000000000000001");
        assert_eq!(parse_new(new("a%25QZ").as_bytes()).unwrap().0, "a%QZ");
        assert!(parse_new(new("a%QZb").as_bytes()).is_err());
    }

    #[test]
    fn a_textareas_line_breaks_are_read_as_shown() {
        let form = parse_file(b"version=sv-0000000000000001&read=1&text=a%0D%0Ab%0D%0A").unwrap();
        assert_eq!(form.text, "a\nb\n");
    }

    #[test]
    fn the_stage_form_names_none_staged_by_an_empty_read() {
        assert_eq!(
            parse_stage(b"version=sv-0000000000000001&read=").unwrap(),
            ("sv-0000000000000001".to_owned(), None)
        );
        assert!(parse_stage(b"version=sv-0000000000000001").is_err());
        assert!(parse_stage(b"version=sv-0000000000000001&read=x").is_err());
    }

    /// **Clearing a column's name never removes it** (CodeRabbit on #443):
    /// a cleared name on a column that is not the Add column row is kept,
    /// empty, for the parse to refuse; an Add column row with an about but
    /// no name is kept too; only Remove and the Add column row left empty
    /// leave a column out.
    ///
    /// Perturbation (measured 2026-12-14): leave out every row with an empty
    /// name and about, and the cleared column is dropped.
    #[test]
    fn clearing_a_columns_name_never_removes_it() {
        let body = b"version=sv-0000000000000001&read=1&table=0&name=entries&about=&key=0&c0_name=key&c0_type=text&c0_required=on&c0_about=&c1_name=&c1_type=json&c1_about=&c2_name=&c2_type=text&c2_about=&add=2";
        let table = table_of(&parse_structure(body).unwrap()).unwrap();
        assert_eq!(
            table
                .columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            ["key", ""],
            "the cleared column is kept, for the parse to refuse"
        );
        let body = b"version=sv-0000000000000001&read=1&table=0&name=entries&about=&key=0&c0_name=key&c0_type=text&c0_required=on&c0_about=&c1_name=&c1_type=text&c1_about=what+it+holds&add=1";
        let table = table_of(&parse_structure(body).unwrap()).unwrap();
        assert_eq!(
            table.columns.len(),
            2,
            "an Add column row with an about is kept"
        );
    }

    /// **A table refused whole is said apart from rows refused one by one**
    /// (CodeRabbit on #443): a changed key column asks for the table to be
    /// emptied, never for its rows to be imported again.
    #[test]
    fn a_table_refused_whole_is_said_apart_from_its_rows() {
        use crate::store::state_row::Misfit;
        let table = Misfit {
            table: "node".into(),
            key: None,
            why:
                "its key column changes from id to label while it holds rows; remove its rows first"
                    .into(),
        };
        let said = misfits_said(std::slice::from_ref(&table));
        assert!(
            said.contains("One table changes its key column while it holds rows: empty it first"),
            "{said}"
        );
        assert!(!said.contains("import"), "{said}");
        let row = Misfit {
            table: "edge".into(),
            key: Some("7".into()),
            why: "rank: is required".into(),
        };
        let said = misfits_said(&[table, row]);
        assert!(
            said.contains("One row held is a row the version refuses"),
            "{said}"
        );
        assert!(
            said.contains("Table edge, key 7: rank: is required."),
            "{said}"
        );
    }

    /// **A refused save redraws an incomplete column as typed** (CodeRabbit
    /// on #443): an Add column row given an about but no name stays on the
    /// page to be finished, and a new Add column row follows it.
    ///
    /// Perturbation (measured 2026-12-14): leave out every row with no name
    /// in the redraw, and the about is lost.
    #[test]
    fn a_refused_save_redraws_an_incomplete_column() {
        let body = b"version=sv-0000000000000001&read=1&table=0&name=entries&about=&key=0&c0_name=key&c0_type=text&c0_required=on&c0_about=&c1_name=&c1_type=text&c1_about=what+it+holds&add=1";
        let form = parse_structure(body).unwrap();
        let file = crate::schema_file::parse(crate::schema_file::TEMPLATE_1.as_bytes()).unwrap();
        let view = structure_view(&file, TableAt::Index(0), Some(&form));
        assert_eq!(view.rows.len(), 2);
        assert_eq!(view.rows[1].about, "what it holds");
        assert_eq!(view.add, Some(2));
    }
}
