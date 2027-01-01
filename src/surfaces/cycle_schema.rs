//! conforms: web-the-schema-is-edited-in-place-as-its-next-version
//! conforms: web-a-rule-saved-says-first-it-makes-a-new-agent
//!
//! **The schema, edited in place** (Spec 6.5, act c, item 2; the operator's
//! rulings of 2026-12-11 and word of 2026-12-22). The State lane links "The
//! schema", which opens the left column (`open=schema`) on the version
//! staged for the agent, else template 1's newest, or on the version
//! `version` names: the library's templates with Load this version, a `GET`
//! that changes nothing; the loaded version's tables and named queries,
//! each a link, its named appends and its election, said; Stage this
//! version, New template from it, and Lay the schema on the version staged;
//! under the tables, Add routes and Add the vocabulary tables. Each part opens its
//! own form in the column: `open=schema-table:<n>` or `schema-table:new`
//! (a table's rules), `schema-query:<name>` (its SQL, proved
//! before it is saved) and `schema-file` (the whole file as one text box,
//! section 6.4's rules, which reaches what the forms do not: a named
//! append and the election, whose own forms are a later pull request's).
//! **Drawing the column asks nothing and writes nothing.**
//!
//! **A save makes the template's next version** over the newest number the
//! page read, and never changes a version; it writes Weaver Web's store and
//! reaches no agent. Above every Save stands the sentence the operator
//! ruled on 2026-12-11 ([`NEW_AGENT_SAID`]). **A lay asks the agent**, and
//! is answered only while the agent is down. A form that does not apply is
//! drawn disabled with its reason, never hidden.
//!
//! **Every write takes the shared steps** (`surfaces::schema_edit`,
//! `prepare_move::lay_asked`), in the admin writes' order (Spec 2.13): the
//! agent's and the form's shape (400, no record), the session, the grant
//! (none: as an unknown agent; a save or a staging without `seed`, a lay
//! without `lay-schema`: 403; each one refusal record), the version shown
//! (unknown 404) and the part named (a query the version does not hold
//! 404), the content judged (422, no record: the parse, and for a
//! query its proof), then the first record and the write. A save that
//! landed answers 303 to the column on the new version; a refusal at 409 or
//! 422 draws the page again at that status, the form as typed over the
//! number it read, its answer under the forms.

use std::collections::{BTreeMap, BTreeSet};

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;

use crate::link::register::Agent;
use crate::schema_file::{self, FILE_BOUND, QUERIES_BOUND, SchemaFile, TABLES_BOUND};
use crate::store::schema::{
    SchemaVersion, SchemaWrote, StageWrote, TEMPLATE_1_SCHEMA, VersionSource, WRITE_LINE,
};
use crate::store::{AgentId, Store};
use crate::surfaces::ask::{Came, Heads};
use crate::surfaces::cycle::CycleQuery;
use crate::surfaces::prepare_move::{LayRefused, carried, lay_asked, lay_prepared, why};
use crate::surfaces::prompt_box::version_of;
use crate::surfaces::reading::{Seams, fault, live_ceiling, not_found};
#[cfg(not(feature = "schema"))]
use crate::surfaces::schema_edit::NOT_PROVED_HERE;
use crate::surfaces::schema_edit::{
    Fixed, GONE, NOT_THE_FORM, Ready, StructureForm, StructureView, TableAt, agent_of, as_shown,
    fields, fixed_tables, is_version_id, new_asked, not_a_base, not_an_agent, parse_file,
    parse_fixed, parse_new, parse_stage, parse_structure, ready, refused_at, rule_said, save_next,
    save_said, saved_file, schema_name, searched_by, stage_asked, stage_said, structure_view,
    table_of, with_table,
};
use crate::surfaces::tables::thousands;

/// A table's save.
pub const TABLE_PATH: &str = "/agents/{agent}/cycle/schema/table";
/// A query's save.
pub const QUERY_PATH: &str = "/agents/{agent}/cycle/schema/query";
/// The whole file's save.
pub const FILE_PATH: &str = "/agents/{agent}/cycle/schema/file";
/// Stage this version.
pub const STAGE_PATH: &str = "/agents/{agent}/cycle/schema/stage";
/// The fixed tables' save.
pub const FIXED_PATH: &str = "/agents/{agent}/cycle/schema/fixed";
/// New template.
pub const NEW_PATH: &str = "/agents/{agent}/cycle/schema/new";
/// Lay the schema.
pub const LAY_PATH: &str = "/agents/{agent}/cycle/schema/lay";

/// **Above every Save** (Spec 6.5, act c; the operator's ruling of
/// 2026-12-11).
pub const NEW_AGENT_SAID: &str = "Saving makes the next version of this schema. A changed schema is a new agent: this agent keeps the schema laid on it.";
/// **Which of the two acts a save is** (Spec 6.5, act c).
pub const SAVE_ACT: &str = "A save writes Weaver Web's store and reaches no agent.";
/// **Which of the two acts a staging is.**
pub const STAGE_ACT: &str = "Staging writes Weaver Web's store and reaches no agent: it names the version this agent's rows are kept under, and the one Lay the schema sends.";
/// **Which of the two acts a lay is.**
pub const LAY_ACT: &str = "Lay the schema asks the agent, and is answered only while the agent is down. It hands the staged version's file to the agent once: no lay replaces a schema laid.";
/// Beside the Adds of the fixed tables: what they write, and what a lay
/// needs.
pub const FIXED_SAID: &str = "Every laid schema declares routes, and the eight vocabulary tables come together or not at all. An Add saves the next version with the tables in the one shape that every agent holds. It writes the whole file afresh, without the file's comments or layout.";
/// Beside New template: what it makes.
pub const NEW_ACT: &str = "A new template starts as version 1 with the bytes of the version loaded. It writes Weaver Web's store and reaches no agent.";
/// A form the person's grants do not carry.
pub const NOT_IN_ROLES: &str = "not in your roles";
/// A lay with no admin connection standing.
pub(crate) const NOT_CONNECTED: &str = crate::surfaces::ADMIN_CON_AWAY;
/// A lay of a running agent.
pub const LOADED: &str = "the agent is loaded; unload it first";
/// A lay, or a staging of another version, once a version is laid.
pub const LAID: &str = "this agent's schema is laid";
/// A staging of the version staged.
pub const STAGED_ALREADY: &str = "This version is the one staged.";
/// No version is staged for the agent.
pub const NONE_STAGED: &str = "No schema is staged for this agent.";
/// No version is laid, as this server knows it.
pub const NONE_LAID: &str =
    "No schema is laid on this agent, as this server's record of its lays says.";
/// **What the query form reaches.**
pub const QUERY_REACH: &str = "This form saves the query's SQL, proved before it is saved. Its name, its parameters, translate-returns, a new query and a removal are edited in the whole file.";
/// **What the forms do not reach yet**: a rule, a search index, a named
/// append and the election. A form's save keeps each as saved.
pub const RULES_IN_THE_FILE: &str = "A rule fills its table from the trace, and a named append adds a row when a behaviour row names it. A rule, a table's search index and what the running agent may do to it, a named append, a prepared write and the election are edited in the whole file; their own forms are not in this version.";
/// **A query that states `translate-returns`**, said on its form, which
/// keeps it as saved (where it changes).
pub const TRANSLATES: &str = "This query states translate-returns: its answer is put into STE before a lookup reads it. This form keeps that as saved; the whole file changes it.";
/// **What a form's save does not keep.**
pub const FORM_KEEPS: &str = "A form's save writes the whole file afresh, without the file's comments or layout; save from the whole file to keep them.";
/// **What the whole file's save keeps.**
pub const FILE_KEEPS: &str = "The whole file is saved as typed, its comments and layout kept. A refusal names the line that fails.";
/// A version today's rules do not read.
pub const UNREADABLE: &str = "This version was saved under an older rule and does not read under today's, so its parts are not drawn; the whole file shows its bytes.";
/// Why a version that reads as saved is no start of a new one: every write of
/// its text is judged by today's rules.
pub const REFUSED_NOW: &str = "This version was saved under an older rule, and today's rules refuse it as it stands. Mend it in the whole file and save that first.";
/// The part asked for is not in the version loaded.
pub const NO_SUCH_PART: &str = "The version loaded holds no such part.";
/// The answer's heading for a refusal before any ask, and for a save's.
pub const REFUSED_HERE: &str = "Refused here";
/// The lay's four headings, by what came of it.
const LAY_HEADS: Heads = Heads {
    landed: "The schema laid",
    answered: "The lay answered",
    unanswered: "The lay asked, its answer not read",
    not_asked: "The lay not asked",
};
// ---------------------------------------------------------------- what is opened

/// **What the column opens on** (`open=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Item {
    /// `schema`: the library, the version's parts, Stage and Lay.
    Overview,
    /// `schema-table:<n>` or `schema-table:new`.
    Table(TableAt),
    /// `schema-query:<name>`.
    Query(String),
    /// `schema-file`.
    File,
}

impl Item {
    /// The item `open` names, or none where it names no part of the
    /// schema's column.
    pub(crate) fn of(open: &str) -> Option<Item> {
        match open {
            "schema" => Some(Item::Overview),
            "schema-file" => Some(Item::File),
            _ => {
                if let Some(t) = open.strip_prefix("schema-table:") {
                    TableAt::of(t).map(Item::Table)
                } else if let Some(q) = open.strip_prefix("schema-query:") {
                    schema_file::is_identifier(q).then(|| Item::Query(q.to_owned()))
                } else {
                    None
                }
            }
        }
    }

    /// The `open` member that names it.
    pub(crate) fn word(&self) -> String {
        match self {
            Item::Overview => "schema".to_owned(),
            Item::Table(t) => format!("schema-table:{}", t.word()),
            Item::Query(q) => format!("schema-query:{q}"),
            Item::File => "schema-file".to_owned(),
        }
    }
}

/// The column's address on `item` of `version`.
pub(crate) fn href(agent: &str, item: &Item, version: &str) -> String {
    format!(
        "/agents/{agent}/cycle?open={}&version={version}",
        url::form_urlencoded::byte_serialize(item.word().as_bytes()).collect::<String>()
    )
}

/// **The column's address** on `item` of the version named, else on the
/// version the column opens on, the member left out.
pub(crate) fn column_href(agent: &str, item: &Item, version: Option<&str>) -> String {
    match version {
        Some(version) => href(agent, item, version),
        None => format!("/agents/{agent}/cycle?open={}", item.word()),
    }
}

// ---------------------------------------------------------------- forms

/// **The query form**: `version`, `read`, `query` (its name) and `sql`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryForm {
    pub version: String,
    pub read: i64,
    pub query: String,
    pub sql: String,
}

/// The fields every save form carries: the version shown and the newest
/// number read.
fn shown_and_read(f: &mut BTreeMap<String, String>) -> Result<(String, i64), &'static str> {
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
    Ok((version, read))
}

pub fn parse_query(body: &[u8]) -> Result<QueryForm, &'static str> {
    let mut f =
        fields(body, |k| matches!(k, "version" | "read" | "query" | "sql")).ok_or(NOT_THE_FORM)?;
    let (version, read) = shown_and_read(&mut f)?;
    let query = f
        .remove("query")
        .filter(|q| schema_file::is_identifier(q))
        .ok_or(NOT_THE_FORM)?;
    let sql = as_shown(&f.remove("sql").ok_or(NOT_THE_FORM)?);
    Ok(QueryForm {
        version,
        read,
        query,
        sql,
    })
}

// ---------------------------------------------------------------- views

/// **An answer, drawn under the column's forms** (Spec 6.5, act c).
#[derive(Clone)]
pub(crate) struct Answer {
    pub(crate) head: &'static str,
    /// Where the answer came from.
    pub(crate) source: &'static str,
    pub(crate) said: String,
    /// admin's object as it came, where admin answered.
    pub(crate) raw: Option<String>,
    /// Whether the act landed.
    pub(crate) landed: bool,
}

impl Answer {
    /// A refusal made here, before any ask or instead of a save.
    fn refused(said: String) -> Answer {
        Answer {
            head: REFUSED_HERE,
            source: "Weaver Web, nothing written",
            said,
            raw: None,
            landed: false,
        }
    }
}

/// **What a refused write keeps for the page drawn again**: its answer,
/// the form as typed and the number it read, so a second press meets the
/// same check and only a fresh read of the page moves it forward.
#[derive(Default)]
pub(crate) struct Kept {
    pub(crate) answer: Option<Answer>,
    pub(crate) read: Option<i64>,
    pub(crate) structure: Option<StructureForm>,
    pub(crate) sql: Option<String>,
    pub(crate) text: Option<String>,
    /// The staging a refused stage read, empty for none.
    pub(crate) staged_read: Option<String>,
    /// The name a refused New template was given.
    pub(crate) new_name: Option<String>,
    /// Whether a form holds what was typed and not saved.
    pub(crate) unsaved: bool,
    /// **Whether a post draws the page**: a refused save or staging, or a
    /// lay's answer. Such a page stands at the post's address, so it names
    /// the column's own for a turn drawn in place.
    pub(crate) posted: bool,
}

impl Kept {
    /// **What was typed and not saved, as one text**: the file's or the
    /// query's as it was typed, a table's fields a line each.
    fn typed(&self) -> Option<String> {
        self.text
            .clone()
            .or_else(|| self.sql.clone())
            .or_else(|| self.structure.as_ref().map(table_typed))
            .or_else(|| self.new_name.clone())
    }
}

/// A table's form as text, a line for each column it posted.
fn table_typed(form: &StructureForm) -> String {
    let mut text = format!("table: {}\nabout: {}\n", form.name, form.about);
    for (n, c) in form.columns.iter().enumerate() {
        if form.untouched_add(n) {
            continue;
        }
        text.push_str(&format!("column {n}: {}, {}", c.name, c.column_type));
        for (holds, word) in [
            (c.required, "required"),
            (form.key == Some(n), "key"),
            (form.key2 == Some(n), "second key"),
            (c.remove, "to remove"),
        ] {
            if holds {
                text.push_str(", ");
                text.push_str(word);
            }
        }
        if !c.about.is_empty() {
            text.push_str(", about: ");
            text.push_str(&c.about);
        }
        text.push('\n');
    }
    text
}

/// **A write's answer on a page of its own**, where the column could not
/// be drawn again: it reads nothing of the store.
#[derive(Template)]
#[template(path = "cycle_schema_alone.html")]
struct Alone {
    answer: Option<Answer>,
    typed: Option<String>,
    /// The status the page's read answered.
    read: u16,
    back: String,
}

/// One version in a template's picker.
pub(crate) struct VersionOption {
    pub(crate) version_id: String,
    pub(crate) version: i64,
    /// The one the picker opens on: the version loaded, else the
    /// template's newest. **Each picker marks one**, since the script
    /// reads a choice against the mark, and a browser picks the first
    /// where none is marked.
    pub(crate) selected: bool,
}

/// One template in the library.
pub(crate) struct LibraryRow {
    pub(crate) name: String,
    pub(crate) newest: i64,
    pub(crate) loaded: bool,
    pub(crate) versions: Vec<VersionOption>,
}

/// A part of the loaded version, as a link.
pub(crate) struct PartLink {
    pub(crate) href: String,
    pub(crate) name: String,
    pub(crate) said: String,
    /// What the file says the part is for; none for a table, whose form
    /// holds it.
    pub(crate) about: Option<String>,
    /// A query that does not prove: why.
    pub(crate) refused: Option<String>,
}

/// **The overview**: the library, the loaded version's parts, Stage and
/// Lay.
pub(crate) struct Overview {
    pub(crate) library: Vec<LibraryRow>,
    pub(crate) tables: Vec<PartLink>,
    pub(crate) new_table_href: String,
    /// Why Add routes is disabled, or none where it is offered.
    pub(crate) routes_why: Option<String>,
    /// Why Add the vocabulary tables is disabled, the same.
    pub(crate) vocabulary_why: Option<String>,
    pub(crate) fixed_said: &'static str,
    /// Why New template is disabled, the same.
    pub(crate) new_why: Option<String>,
    pub(crate) new_act: &'static str,
    /// The name a refused New template was given, else empty.
    pub(crate) new_name: String,
    /// **What the lay judges of a query** beside its proof (Spec 7.9),
    /// said where it can refuse what proves: where some table takes a
    /// running agent's rows, or is hidden.
    pub(crate) query_forms: Option<&'static str>,
    pub(crate) queries: Vec<PartLink>,
    pub(crate) appends: Vec<PartLink>,
    /// The prepared writes, each said.
    pub(crate) writes: Vec<PartLink>,
    pub(crate) rules: Vec<PartLink>,
    pub(crate) election_said: String,
    /// The version against the bounds of a schema file.
    pub(crate) bounds_said: String,
    /// The page of the tables' rows and the install.
    pub(crate) rows_href: String,
    pub(crate) file_href: String,
    /// The staged version's identity as the stage form carries it, empty
    /// for none.
    pub(crate) staged_read: String,
    /// Why Stage is disabled, or none where it is offered.
    pub(crate) stage_why: Option<String>,
    pub(crate) lay: LayForm,
}

/// **Lay the schema, as it draws**: the version staged and its digest, or
/// why it is disabled.
pub(crate) struct LayForm {
    /// The staged version's identity and the file's digest, where a lay
    /// can be made.
    pub(crate) staged: String,
    pub(crate) digest: String,
    /// What the lay sends, said.
    pub(crate) total: Option<String>,
    pub(crate) why: Option<&'static str>,
    /// Beside [`LOADED`], the words of the link to the page that can unload
    /// the agent, as the tables' install has them.
    pub(crate) unload_there: Option<&'static str>,
    /// Where nothing can be made, the sentence naming what fails.
    pub(crate) detail: Option<String>,
}

/// **The query form as it draws.**
pub(crate) struct QueryView {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) parameters: String,
    /// Whether the query states `translate-returns`: its answer is put
    /// into STE before a lookup reads it. The form keeps it as saved.
    pub(crate) translates: bool,
    pub(crate) sql: String,
    /// The saved query's proof: why it is refused, or the tables it reads.
    pub(crate) proof: Result<String, String>,
}

/// **The schema's column.**
pub(crate) struct SchemaColumn {
    pub(crate) crumb: &'static str,
    pub(crate) title: String,
    /// The column's own address, which a page drawn at a post's names for
    /// a turn drawn in place.
    pub(crate) address: String,
    pub(crate) run: Option<String>,
    pub(crate) turn: Option<String>,
    pub(crate) version_id: String,
    /// The newest number the save forms carry.
    pub(crate) read: i64,
    pub(crate) loaded: String,
    pub(crate) staged: String,
    pub(crate) laid: String,
    pub(crate) may_write: bool,
    pub(crate) overview_href: String,
    pub(crate) overview: Option<Overview>,
    pub(crate) table: Option<StructureView>,
    pub(crate) query: Option<QueryView>,
    pub(crate) file: Option<String>,
    /// The part asked for is not in the version: [`NO_SUCH_PART`].
    pub(crate) missing: Option<&'static str>,
    /// The version does not read under today's rules: [`UNREADABLE`].
    pub(crate) unreadable: Option<&'static str>,
    /// Then why no act starts from it, with the reader's reason
    /// (`schema_edit::not_a_base`): New table is no link, and Stage and every
    /// Save but the whole file's are disabled.
    pub(crate) no_base: Option<String>,
    pub(crate) answer: Option<Answer>,
    pub(crate) unsaved: bool,
    /// Whether a post drew the page ([`Kept::posted`]).
    pub(crate) posted: bool,
    pub(crate) types: [&'static str; 4],
    pub(crate) new_agent_said: &'static str,
    pub(crate) save_act: &'static str,
    pub(crate) stage_act: &'static str,
    pub(crate) lay_act: &'static str,
    pub(crate) not_in_roles: &'static str,
    pub(crate) query_reach: &'static str,
    pub(crate) translates_said: &'static str,
    pub(crate) rules_in_the_file: &'static str,
    pub(crate) form_keeps: &'static str,
    pub(crate) file_keeps: &'static str,
}

impl SchemaColumn {
    /// Why the open form's Save is disabled on a version that is no base. The
    /// whole file has none: its text replaces every part, so it is where such
    /// a version is corrected.
    pub(crate) fn no_save(&self) -> Option<&String> {
        self.no_base.as_ref().filter(|_| self.file.is_none())
    }
}

/// **Each named query's verdict**, by its name: why it is refused, or the
/// tables it reads.
#[cfg(feature = "schema")]
fn verdicts(file: &SchemaFile) -> BTreeMap<String, Result<String, String>> {
    let said = |reads: Vec<String>| {
        if reads.is_empty() {
            "proved; reads no table".to_owned()
        } else {
            format!("proved; reads {}", reads.join(", "))
        }
    };
    match schema_file::prove::prove(file) {
        Ok(verdicts) => verdicts
            .into_iter()
            .map(|v| {
                (
                    v.name,
                    match v.refused {
                        Some(why) => Err(why),
                        None => Ok(said(v.reads)),
                    },
                )
            })
            .collect(),
        Err(e) => file
            .queries
            .iter()
            .map(|q| (q.name.clone(), Err(format!("not proved: {e}"))))
            .collect(),
    }
}

/// A build without the proof names no verdict.
#[cfg(not(feature = "schema"))]
fn verdicts(file: &SchemaFile) -> BTreeMap<String, Result<String, String>> {
    file.queries
        .iter()
        .map(|q| (q.name.clone(), Err(NOT_PROVED_HERE.to_owned())))
        .collect()
}

/// **Why the query `name` of `file` does not prove**, or none where it
/// does (`schema_file::prove`): the one query the form saves is judged,
/// whatever the file's other queries prove.
#[cfg(feature = "schema")]
pub(crate) fn unproved(file: &SchemaFile, name: &str) -> Option<String> {
    match schema_file::prove::prove(file) {
        Ok(verdicts) => verdicts
            .into_iter()
            .find(|v| v.name == name)
            .and_then(|v| v.refused),
        Err(e) => Some(e),
    }
}

/// A build without the proof saves no query from this form.
#[cfg(not(feature = "schema"))]
pub(crate) fn unproved(_file: &SchemaFile, _name: &str) -> Option<String> {
    Some(NOT_PROVED_HERE.to_owned())
}

/// The election in words, as the overview names it.
fn election_said(file: &SchemaFile) -> String {
    match &file.election {
        None => "no election: the agent's default, every kind with its envelope".to_owned(),
        Some(e) => {
            let mut said = if e.all_kinds {
                "every kind with its envelope".to_owned()
            } else {
                "only the kinds named".to_owned()
            };
            for key in &e.keys {
                let paths = if key.paths.is_empty() {
                    "its presence".to_owned()
                } else {
                    key.paths.join(", ")
                };
                said.push_str(&format!("; {}: {paths}", key.kind));
            }
            said
        }
    }
}

/// **Why Lay the schema is disabled, in the page's words** (Spec 6.5, act
/// c), the first that holds: the grant, a schema laid, admin-con away, a
/// running agent; any other of the lay's reasons as the Move pane says
/// it. `takes` is whether the admin connection stated the move, none where
/// none stands.
pub(crate) fn lay_why(
    granted: &BTreeSet<String>,
    laid: bool,
    takes: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
) -> Option<&'static str> {
    if !granted.contains("lay-schema") {
        return Some(NOT_IN_ROLES);
    }
    if laid {
        return Some(LAID);
    }
    carried(
        "lay-schema",
        granted,
        takes,
        ceiling,
        load_state,
        in_transition,
    )
    .map(|said| {
        if said == why::NOT_CONNECTED {
            NOT_CONNECTED
        } else if said == why::NOT_UNLOADED {
            LOADED
        } else {
            said
        }
    })
}

/// What the column reads of the page around it.
pub(crate) struct Around<'a> {
    pub(crate) agent: &'a str,
    /// The run of `turn`.
    pub(crate) run: Option<&'a str>,
    pub(crate) turn: Option<&'a str>,
    pub(crate) granted: &'a BTreeSet<String>,
    pub(crate) row: &'a Agent,
}

/// **The column, read for the page** (drawing it asks nothing and writes
/// nothing): `Err` an answer of its own, a version not of its identity's
/// shape (400) or unknown (404), as the page of rows answers them.
pub(crate) async fn column(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    around: Around<'_>,
    item: &Item,
    version: Option<&str>,
    kept: Kept,
) -> anyhow::Result<Result<SchemaColumn, Response>> {
    let Around {
        agent,
        run,
        turn,
        granted,
        row,
    } = around;
    if version.is_some_and(|v| !is_version_id(v)) {
        return Ok(Err((
            StatusCode::BAD_REQUEST,
            "the version asked for is not of its identity's shape",
        )
            .into_response()));
    }
    let templates = store.schema_templates().await?;
    let staged = store.staged_schema(id).await?;
    let laid = store.schema_laid(id).await?;
    let loaded: Option<SchemaVersion> = match version {
        Some(v) => store.schema_version(v).await?,
        None => match &staged {
            Some(s) => Some(s.version.clone()),
            None => {
                let first = templates
                    .iter()
                    .find(|t| t.schema_id == TEMPLATE_1_SCHEMA)
                    .or(templates.first());
                match first {
                    Some(t) => store
                        .schema_versions(&t.schema_id)
                        .await?
                        .into_iter()
                        .next(),
                    None => None,
                }
            }
        },
    };
    let Some(loaded) = loaded else {
        return Ok(Err(
            (StatusCode::NOT_FOUND, "no such schema version").into_response()
        ));
    };
    let template = templates.iter().find(|t| t.schema_id == loaded.schema_id);
    let schema_name = template.map_or_else(|| loaded.schema_id.clone(), |t| t.name.clone());
    let newest = template.map_or(loaded.version, |t| t.newest);
    let parsed = schema_file::parse_saved(loaded.text.as_bytes());
    let unreadable = parsed.is_err().then_some(UNREADABLE);
    let today = schema_file::parse(loaded.text.as_bytes());
    let no_base = not_a_base(&loaded);
    let not_now = no_base
        .clone()
        .or_else(|| today.is_err().then(|| REFUSED_NOW.to_owned()));
    let file = parsed.unwrap_or(SchemaFile {
        about: None,
        tables: Vec::new(),
        election: None,
        queries: Vec::new(),
        appends: Vec::new(),
        writes: Vec::new(),
        rules: Vec::new(),
    });
    let may_write = granted.contains(WRITE_LINE);
    let staged_said = match &staged {
        Some(s) => format!(
            "Staged for this agent: {} v{} ({}).",
            s.schema_name, s.version.version, s.version.version_id
        ),
        None => NONE_STAGED.to_owned(),
    };
    let laid_said = match &laid {
        Some(l) => match store.schema_version(&l.version_id).await? {
            Some(v) => format!(
                "Laid on this agent: version {} ({}), digest {}, as Weaver Web's record of the lay says.",
                v.version, l.version_id, l.sha256
            ),
            None => format!("Laid on this agent: {}.", l.version_id),
        },
        None => NONE_LAID.to_owned(),
    };
    let based = match &loaded.based_on {
        // A template's first version made from another template's names
        // that template.
        Some(b) => store
            .schema_version(b)
            .await?
            .map(
                |b| match templates.iter().find(|t| t.schema_id == b.schema_id) {
                    Some(t) if t.schema_id != loaded.schema_id => {
                        format!(", based on {} v{}", t.name, b.version)
                    }
                    _ => format!(", based on v{}", b.version),
                },
            )
            .unwrap_or_default(),
        None => ", the first version".to_owned(),
    };
    let loaded_said = format!(
        "Loaded: {schema_name} v{} ({}), Weaver Web's saved version, saved {}{based}; the newest is v{newest}.",
        loaded.version,
        loaded.version_id,
        loaded.saved_at.format("%Y-%m-%d %H:%M:%S UTC")
    );
    let at = |item: &Item| {
        let mut link = href(agent, item, &loaded.version_id);
        if let Some(turn) = turn {
            link.push('&');
            link.push_str(&crate::surfaces::cycle::turn_members(run, turn));
        }
        link
    };
    let mut column = SchemaColumn {
        crumb: "The schema",
        title: format!("{schema_name} v{}", loaded.version),
        address: href(agent, item, &loaded.version_id),
        run: run.map(str::to_owned),
        turn: turn.map(str::to_owned),
        version_id: loaded.version_id.clone(),
        read: kept.read.unwrap_or(newest),
        loaded: loaded_said,
        staged: staged_said,
        laid: laid_said,
        may_write,
        overview_href: at(&Item::Overview),
        overview: None,
        table: None,
        query: None,
        file: None,
        missing: None,
        unreadable,
        no_base,
        unsaved: kept.unsaved,
        posted: kept.posted,
        types: ["text", "integer", "boolean", "json"],
        new_agent_said: NEW_AGENT_SAID,
        save_act: SAVE_ACT,
        stage_act: STAGE_ACT,
        lay_act: LAY_ACT,
        not_in_roles: NOT_IN_ROLES,
        query_reach: QUERY_REACH,
        translates_said: TRANSLATES,
        rules_in_the_file: RULES_IN_THE_FILE,
        form_keeps: FORM_KEEPS,
        file_keeps: FILE_KEEPS,
        answer: None,
    };
    match item {
        Item::Overview => {
            let mut library = Vec::with_capacity(templates.len());
            for t in &templates {
                let versions = store.schema_versions(&t.schema_id).await?;
                let opens_on = if t.schema_id == loaded.schema_id {
                    Some(loaded.version_id.clone())
                } else {
                    versions.first().map(|v| v.version_id.clone())
                };
                library.push(LibraryRow {
                    name: t.name.clone(),
                    newest: t.newest,
                    loaded: t.schema_id == loaded.schema_id,
                    versions: versions
                        .iter()
                        .map(|v| VersionOption {
                            version_id: v.version_id.clone(),
                            version: v.version,
                            selected: opens_on.as_ref() == Some(&v.version_id),
                        })
                        .collect(),
                });
            }
            let proved = verdicts(&file);
            let loaded_staged = staged
                .as_ref()
                .is_some_and(|s| s.version.version_id == loaded.version_id);
            let stage_why = if !may_write {
                Some(NOT_IN_ROLES.to_owned())
            } else if column.no_base.is_some() {
                column.no_base.clone()
            } else if loaded_staged {
                Some(STAGED_ALREADY.to_owned())
            } else if laid
                .as_ref()
                .is_some_and(|l| l.version_id != loaded.version_id)
            {
                Some(LAID.to_owned())
            } else {
                None
            };
            let lay = match lay_why(
                granted,
                laid.is_some(),
                seams.asker.takes_moves(id),
                &live_ceiling(row),
                row.load_state.as_deref(),
                row.in_transition_at.is_some(),
            ) {
                // A reason of the person's or the agent's stands before the
                // store's lay is read: the queries are proved only where a
                // lay could be asked.
                Some(why) => LayForm {
                    staged: String::new(),
                    digest: String::new(),
                    total: None,
                    why: Some(why),
                    unload_there: (why == LOADED).then_some(super::cycle_tables::UNLOAD_THERE),
                    detail: None,
                },
                None => match lay_prepared(store, id).await? {
                    Ok((lay, named)) => LayForm {
                        staged: lay.version_id().to_owned(),
                        digest: lay.sha256().to_owned(),
                        total: Some(format!(
                            "Lay the schema sends {named} ({}), {} of 65,536 bytes, every named query proved.",
                            lay.version_id(),
                            thousands(lay.size())
                        )),
                        why: None,
                        unload_there: None,
                        detail: None,
                    },
                    Err((why, detail)) => LayForm {
                        staged: String::new(),
                        digest: String::new(),
                        total: None,
                        why: Some(why),
                        unload_there: None,
                        detail,
                    },
                },
            };
            let fixed_why = |which: Fixed| {
                if !may_write {
                    Some(NOT_IN_ROLES.to_owned())
                } else if not_now.is_some() {
                    not_now.clone()
                } else if fixed_tables(&file, which).is_empty() {
                    Some(which.held().to_owned())
                } else {
                    None
                }
            };
            column.overview = Some(Overview {
                library,
                tables: file
                    .tables
                    .iter()
                    .enumerate()
                    .map(|(n, t)| PartLink {
                        href: at(&Item::Table(TableAt::Index(n))),
                        name: t.name.clone(),
                        said: {
                            let search = searched_by(t)
                                .map_or(String::new(), |search| format!(", {search}"));
                            format!(
                                "{} columns, key {}{search}. {}",
                                t.columns.len(),
                                t.key,
                                file.access(&t.name).said()
                            )
                        },
                        about: None,
                        refused: None,
                    })
                    .collect(),
                new_table_href: at(&Item::Table(TableAt::New)),
                routes_why: fixed_why(Fixed::Routes),
                vocabulary_why: fixed_why(Fixed::Vocabulary),
                fixed_said: FIXED_SAID,
                new_why: (!may_write)
                    .then(|| NOT_IN_ROLES.to_owned())
                    .or_else(|| not_now.clone()),
                new_act: NEW_ACT,
                new_name: kept.new_name.clone().unwrap_or_default(),
                query_forms: file
                    .tables
                    .iter()
                    .any(|t| file.takes_rows(&t.name) || !file.access(&t.name).reads())
                    .then_some(crate::surfaces::tables_refused::QUERY_FORMS),
                queries: file
                    .queries
                    .iter()
                    .map(|q| {
                        let verdict = proved.get(&q.name).cloned();
                        PartLink {
                            href: at(&Item::Query(q.name.clone())),
                            name: q.name.clone(),
                            said: match &verdict {
                                Some(Ok(said)) => said.clone(),
                                _ => String::new(),
                            },
                            about: q.about.clone(),
                            refused: verdict.and_then(Result::err),
                        }
                    })
                    .collect(),
                appends: file
                    .appends
                    .iter()
                    .map(|a| PartLink {
                        href: String::new(),
                        name: a.name.clone(),
                        said: format!(
                            "into {}: {}",
                            a.table,
                            a.binding
                                .iter()
                                .map(|b| format!("{} from {}", b.column, b.input.as_str()))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        about: a.about.clone(),
                        refused: None,
                    })
                    .collect(),
                writes: file
                    .writes
                    .iter()
                    .map(|w| PartLink {
                        href: String::new(),
                        name: w.name.clone(),
                        said: w.said(),
                        about: w.about.clone(),
                        refused: None,
                    })
                    .collect(),
                rules: file
                    .rules
                    .iter()
                    .map(|r| PartLink {
                        href: String::new(),
                        name: r.name.clone(),
                        said: rule_said(r),
                        about: r.about.clone(),
                        refused: None,
                    })
                    .collect(),
                election_said: election_said(&file),
                bounds_said: format!(
                    "This version holds {} of {TABLES_BOUND} tables and {} of {QUERIES_BOUND} named queries, in {} of {FILE_BOUND} bytes.",
                    file.tables.len(),
                    file.queries.len(),
                    loaded.text.len()
                ),
                rows_href: format!("/agents/{agent}/prepare/schema"),
                file_href: at(&Item::File),
                staged_read: kept.staged_read.clone().unwrap_or_else(|| {
                    staged
                        .as_ref()
                        .map(|s| s.version.version_id.clone())
                        .unwrap_or_default()
                }),
                stage_why,
                lay,
            });
        }
        Item::Table(t) => match (t, kept.structure.as_ref()) {
            (TableAt::Index(n), None) if *n >= file.tables.len() => {
                column.missing = Some(NO_SUCH_PART);
            }
            (t, kept) => column.table = Some(structure_view(&file, *t, kept)),
        },
        Item::Query(name) => match file.queries.iter().find(|q| q.name == *name) {
            Some(q) => {
                column.query = Some(QueryView {
                    name: q.name.clone(),
                    about: q.about.clone().unwrap_or_default(),
                    parameters: q
                        .parameters
                        .iter()
                        .map(|p| format!(":{} {}", p.name, p.parameter_type.as_str()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    translates: q.translate_returns,
                    sql: kept.sql.clone().unwrap_or_else(|| q.sql.clone()),
                    proof: verdicts(&file)
                        .remove(&q.name)
                        .unwrap_or_else(|| Err("not proved".to_owned())),
                });
            }
            None => column.missing = Some(NO_SUCH_PART),
        },
        Item::File => {
            column.file = Some(kept.text.clone().unwrap_or_else(|| loaded.text.clone()));
        }
    }
    column.answer = kept.answer;
    Ok(Ok(column))
}

// ---------------------------------------------------------------- writes

/// The column's routes, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    type Handler = fn(Store, Seams, HeaderMap, String, Bytes) -> Posted;
    type Posted = std::pin::Pin<Box<dyn std::future::Future<Output = Response> + Send>>;
    let writes: [(&str, Handler); 7] = [
        (TABLE_PATH, |s, m, h, a, b| {
            Box::pin(save_table(s, m, h, a, b))
        }),
        (QUERY_PATH, |s, m, h, a, b| {
            Box::pin(save_query(s, m, h, a, b))
        }),
        (FILE_PATH, |s, m, h, a, b| {
            Box::pin(save_file(s, m, h, a, b))
        }),
        (FIXED_PATH, |s, m, h, a, b| {
            Box::pin(save_fixed(s, m, h, a, b))
        }),
        (STAGE_PATH, |s, m, h, a, b| Box::pin(stage(s, m, h, a, b))),
        (NEW_PATH, |s, m, h, a, b| {
            Box::pin(new_template(s, m, h, a, b))
        }),
        (LAY_PATH, |s, m, h, a, b| Box::pin(lay(s, m, h, a, b))),
    ];
    let mut router = Router::new();
    for (path, handler) in writes {
        let seams = seams.clone();
        router = router.route(
            path,
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    handler(store, seams.clone(), headers, agent, body)
                },
            ),
        );
    }
    router
}

/// **The page drawn again at `status`**, the column on `item` of `version`
/// with what the write kept: a refused save or staging, or a lay's answer.
/// The page is marked as drawn by a post, so it names the column's own
/// address and a turn drawn in place reads the page from there, never
/// from the post's address, which answers no `GET`.
///
/// **Where the page cannot be drawn, the answer is not lost**: whatever
/// stopped the draw, a store read or a session or a grant that ended since,
/// the answer goes out at its own status on a page of its own, with what
/// was typed and not saved and a link back, since a lay the agent answered
/// is done whatever this server reads after it.
#[allow(clippy::too_many_arguments)]
async fn redrawn(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    item: &Item,
    version: Option<&str>,
    kept: Kept,
) -> Response {
    let mut alone = Alone {
        answer: kept.answer.clone(),
        typed: kept.typed(),
        read: 0,
        back: match version {
            Some(version) => column_href(agent, item, Some(version)),
            None => column_href(agent, &Item::Overview, None),
        },
    };
    // Every page this draws stands at a post's address.
    let kept = Kept {
        posted: true,
        ..kept
    };
    let query = CycleQuery::opening_version(&item.word(), version);
    let drawn = super::cycle::page_said(
        store.clone(),
        seams,
        headers.clone(),
        agent.to_owned(),
        query,
        None,
        Some(kept),
    )
    .await;
    if drawn.status().is_success() {
        return (status, drawn).into_response();
    }
    alone.read = drawn.status().as_u16();
    match alone.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **A post from a version that is no base** (`schema_edit::not_a_base`,
/// Spec 6.4): the column drawn again at 409 with `said`, no record written.
#[allow(clippy::too_many_arguments)]
async fn refused_base(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    item: &Item,
    version: &str,
    said: String,
    kept: Kept,
) -> Response {
    let kept = Kept {
        answer: Some(Answer::refused(said)),
        ..kept
    };
    redrawn(
        store,
        seams,
        headers,
        agent,
        StatusCode::CONFLICT,
        item,
        Some(version),
        kept,
    )
    .await
}

/// **A save, its content made**: what the shared steps made ready, the
/// file's text, and where its answer is drawn.
struct Saving {
    ready: Ready,
    /// The part the form was drawn on, where a refusal draws it again.
    typed: Item,
    /// The part the saved version is shown on.
    saved: Item,
    text: String,
    source: VersionSource,
    read: i64,
    /// Whether a refusal of the file names its line, as the whole file's does.
    by_line: bool,
    /// The form as typed.
    kept: Kept,
}

/// **The save's content judged, then its first record and the save** (Spec
/// 2.13, 6.4): `judged` the form's own refusal (422, no record), else the
/// parse's; then [`save_next`] over the newest number read. Landed, 303 to
/// the column on the new version; refused, the page again at its status.
async fn finish(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    saving: Saving,
    judged: Result<(), String>,
) -> Response {
    let Saving {
        ready,
        typed,
        saved,
        text,
        source,
        read,
        by_line,
        kept,
    } = saving;
    let shown = ready.shown.version_id.clone();
    let refusal = |r: &schema_file::Refused| {
        if by_line {
            refused_at(&text, r)
        } else {
            format!("Refused: {r}.")
        }
    };
    let judged = judged.and_then(|()| {
        schema_file::parse(text.as_bytes())
            .map(|_| ())
            .map_err(|r| refusal(&r))
    });
    let again = |status: StatusCode, said: String, kept: Kept| {
        let kept = Kept {
            answer: Some(Answer::refused(said)),
            read: Some(read),
            unsaved: true,
            ..kept
        };
        let (typed, shown) = (typed.clone(), shown.clone());
        async move {
            redrawn(
                store,
                seams,
                headers,
                agent,
                status,
                &typed,
                Some(&shown),
                kept,
            )
            .await
        }
    };
    if let Err(said) = judged {
        return again(StatusCode::UNPROCESSABLE_ENTITY, said, kept).await;
    }
    let name = schema_name(store, &ready.shown.schema_id).await;
    let wrote = match save_next(store, seams, &ready, &text, source, read).await {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        SchemaWrote::Done(_) => (
            StatusCode::SEE_OTHER,
            [(header::LOCATION, href(agent, &saved, &ready.version_id))],
        )
            .into_response(),
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        SchemaWrote::Refused(r) => again(StatusCode::UNPROCESSABLE_ENTITY, refusal(&r), kept).await,
        other => {
            let (status, said) = save_said(&other, &ready.version_id, &name);
            again(status, said, kept).await
        }
    }
}

/// **A table's save** (`POST`): the table form's rules
/// ([`parse_structure`], [`table_of`], [`with_table`]); saved, 303 to the
/// new version at its table.
async fn save_table(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let form = match parse_structure(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let edited = match table_of(&form) {
        Ok(table) => table,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let ready = match ready(&store, &seams, &headers, id, &form.version).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    if let Some(said) = not_a_base(&ready.shown) {
        let item = Item::Table(form.table);
        let (version, read) = (form.version.clone(), Some(form.read));
        let kept = Kept {
            structure: Some(form),
            read,
            unsaved: true,
            ..Kept::default()
        };
        return refused_base(
            &store, &seams, &headers, &agent, &item, &version, said, kept,
        )
        .await;
    }
    let (at, text) = match with_table(&ready.shown, form.table, edited) {
        Ok(made) => made,
        Err(answer) => return *answer,
    };
    let saving = Saving {
        ready,
        typed: Item::Table(form.table),
        saved: Item::Table(TableAt::Index(at)),
        text,
        source: VersionSource::Form,
        read: form.read,
        by_line: false,
        kept: Kept {
            structure: Some(form),
            ..Kept::default()
        },
    };
    finish(&store, &seams, &headers, &agent, saving, Ok(())).await
}

/// **The fixed tables' save** (`POST`, Spec 6.4): `routes`, or the eight
/// vocabulary tables, appended in their fixed shape to the version shown;
/// one that declares them already refused 422, nothing written; saved, 303
/// to the new version at the first table added.
async fn save_fixed(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let (shown, read, which) = match parse_fixed(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let ready = match ready(&store, &seams, &headers, id, &shown).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    if let Some(said) = not_a_base(&ready.shown) {
        let (item, kept) = (Item::Overview, Kept::default());
        return refused_base(&store, &seams, &headers, &agent, &item, &shown, said, kept).await;
    }
    let mut file = match saved_file(&ready.shown) {
        Ok(file) => file,
        Err(answer) => return *answer,
    };
    let adding = fixed_tables(&file, which);
    let judged = if adding.is_empty() {
        Err(which.held().to_owned())
    } else {
        Ok(())
    };
    let at = file.tables.len();
    file.tables.extend(adding);
    let saving = Saving {
        ready,
        typed: Item::Overview,
        saved: Item::Table(TableAt::Index(at)),
        text: schema_file::write::write(&file),
        source: VersionSource::Form,
        read,
        by_line: false,
        kept: Kept::default(),
    };
    finish(&store, &seams, &headers, &agent, saving, judged).await
}

/// **A new template from the version shown** (`POST`, Spec 6.4), by the
/// shared steps ([`new_asked`]): made, 303 to the column on
/// its version 1; a name that does not fit 422 and one taken 409, the name
/// kept.
async fn new_template(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let (name, from) = match parse_new(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let (wrote, made) = match new_asked(&store, &seams, &headers, &id, &from, &name).await {
        Ok(Ok(wrote)) => wrote,
        Ok(Err(said)) => {
            let kept = Kept {
                new_name: Some(name),
                unsaved: true,
                ..Kept::default()
            };
            let item = Item::Overview;
            return refused_base(&store, &seams, &headers, &agent, &item, &from, said, kept).await;
        }
        Err(answer) => return answer,
    };
    match wrote {
        SchemaWrote::Done(_) => (
            StatusCode::SEE_OTHER,
            [(header::LOCATION, href(&agent, &Item::Overview, &made))],
        )
            .into_response(),
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        other => {
            let (status, said) = save_said(&other, &made, &name);
            let kept = Kept {
                answer: Some(Answer::refused(said)),
                new_name: Some(name),
                unsaved: true,
                ..Kept::default()
            };
            redrawn(
                &store,
                &seams,
                &headers,
                &agent,
                status,
                &Item::Overview,
                Some(&from),
                kept,
            )
            .await
        }
    }
}

/// **A query's save** (`POST`): the query the version shown holds under
/// the form's name (none: 404), its SQL the form's, the file written
/// afresh and judged, and **the query proved before it is saved** (Spec
/// 6.5, act c): one that does not prove is refused 422 with the proof's
/// reason, nothing written. The proof judges the query the form saves
/// alone, so a version holding another query that does not prove loads,
/// and its other queries are saved.
async fn save_query(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let form = match parse_query(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let ready = match ready(&store, &seams, &headers, id, &form.version).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    if let Some(said) = not_a_base(&ready.shown) {
        // The version draws no query's form, so the overview says it.
        let (item, kept) = (Item::Overview, Kept::default());
        return refused_base(
            &store,
            &seams,
            &headers,
            &agent,
            &item,
            &form.version,
            said,
            kept,
        )
        .await;
    }
    let mut file = match saved_file(&ready.shown) {
        Ok(file) => file,
        Err(answer) => return *answer,
    };
    let Some(query) = file.queries.iter_mut().find(|q| q.name == form.query) else {
        return (StatusCode::NOT_FOUND, NO_SUCH_PART).into_response();
    };
    query.sql = form.sql.clone();
    let text = schema_file::write::write(&file);
    // The proof stands on a file the parse takes: a file it refuses is
    // refused by the parse's words in `finish`, before any proof is read.
    let judged = match schema_file::parse(text.as_bytes()) {
        Ok(parsed) => match unproved(&parsed, &form.query) {
            Some(why) => Err(format!(
                "Refused: the query {} does not prove: {why}.",
                form.query
            )),
            None => Ok(()),
        },
        Err(_) => Ok(()),
    };
    let item = Item::Query(form.query.clone());
    let saving = Saving {
        ready,
        typed: item.clone(),
        saved: item,
        text,
        source: VersionSource::Form,
        read: form.read,
        by_line: false,
        kept: Kept {
            sql: Some(form.sql),
            ..Kept::default()
        },
    };
    finish(&store, &seams, &headers, &agent, saving, judged).await
}

/// **The whole file's save** (`POST`): the form's rules
/// ([`parse_file`]), the text saved as typed, a refusal naming its line.
async fn save_file(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let form = match parse_file(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let ready = match ready(&store, &seams, &headers, id, &form.version).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    let saving = Saving {
        ready,
        typed: Item::File,
        saved: Item::File,
        text: form.text.clone(),
        source: VersionSource::File,
        read: form.read,
        by_line: true,
        kept: Kept {
            text: Some(form.text),
            ..Kept::default()
        },
    };
    finish(&store, &seams, &headers, &agent, saving, Ok(())).await
}

/// **Stage this version** (`POST`): the shared staging
/// ([`stage_asked`]); staged, 303 to the column on it; a staging that
/// moved, the version staged already, rows the version does not take and
/// another version laid each 409, the page drawn again with the staging it
/// read.
async fn stage(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let (version, read) = match parse_stage(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let wrote = match stage_asked(&store, &seams, &headers, &id, &version, read.as_deref()).await {
        Ok(Ok(wrote)) => wrote,
        Ok(Err(said)) => {
            let kept = Kept {
                staged_read: Some(read.unwrap_or_default()),
                ..Kept::default()
            };
            let item = Item::Overview;
            return refused_base(
                &store, &seams, &headers, &agent, &item, &version, said, kept,
            )
            .await;
        }
        Err(answer) => return answer,
    };
    let (status, said) = match &wrote {
        StageWrote::Done(_) => {
            return (
                StatusCode::SEE_OTHER,
                [(header::LOCATION, href(&agent, &Item::Overview, &version))],
            )
                .into_response();
        }
        StageWrote::AuthorityGone => return (StatusCode::FORBIDDEN, GONE).into_response(),
        other => match stage_said(&store, &id, other).await {
            Some(said) => said,
            None => return not_found(),
        },
    };
    let kept = Kept {
        answer: Some(Answer::refused(said)),
        staged_read: Some(read.unwrap_or_default()),
        ..Kept::default()
    };
    redrawn(
        &store,
        &seams,
        &headers,
        &agent,
        status,
        &Item::Overview,
        Some(&version),
        kept,
    )
    .await
}

/// **Lay the schema** (`POST`, Spec 6.5 act c, 7.9): the Move pane's lay
/// ([`lay_asked`]), so a lay of another version than the one laid is
/// refused before anything is sent. The page is drawn again on the staged
/// version with the answer under the forms: admin's object verbatim with a
/// sentence beside it, its heading saying the schema laid only at exit 0;
/// a refusal made here, before any ask, under [`REFUSED_HERE`] at its
/// status.
async fn lay(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let (status, answer) = match lay_asked(&store, &seams, &headers, &agent, &body).await {
        Err(LayRefused::Answer(answer)) => return answer,
        Err(LayRefused::Said(status, why)) => (status, Answer::refused(why)),
        Ok(answered) => (
            answered.status,
            Answer {
                head: LAY_HEADS.of(answered.came),
                source: match answered.came {
                    Came::Landed | Came::Answered => "admin-con, admin's answer",
                    Came::Unanswered => "Weaver Web, no answer read",
                    Came::NotAsked => "Weaver Web, before any ask",
                },
                said: answered.said,
                raw: answered.raw,
                landed: answered.came == Came::Landed,
            },
        ),
    };
    let kept = Kept {
        answer: Some(answer),
        ..Kept::default()
    };
    redrawn(
        &store,
        &seams,
        &headers,
        &agent,
        status,
        &Item::Overview,
        None,
        kept,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The query form is read strictly**: a `%` not before two hex digits
    /// refuses it.
    ///
    /// Perturbation: keep such a `%` as it stands, in `prompt_box::strict`,
    /// and the query holding `%QZ` is read.
    #[test]
    fn a_malformed_escape_refuses_the_query_form() {
        let query =
            |sql: &str| format!("version=sv-0000000000000001&read=1&query=recent&sql={sql}");
        assert!(parse_query(query("a%25QZ").as_bytes()).is_ok());
        assert!(parse_query(query("a%QZb").as_bytes()).is_err());
    }

    /// **What the column opens on is read strictly**: each part by its
    /// word, a table by its number or `new`, a query by an identifier, and
    /// anything else no part of the column, a named append and the election
    /// among them until their forms land.
    #[test]
    fn the_columns_item_is_read_strictly() {
        for (open, item) in [
            ("schema", Some(Item::Overview)),
            ("schema-table:0", Some(Item::Table(TableAt::Index(0)))),
            ("schema-table:new", Some(Item::Table(TableAt::New))),
            ("schema-table:x", None),
            (
                "schema-query:by_label",
                Some(Item::Query("by_label".into())),
            ),
            ("schema-query:By Label", None),
            ("schema-append:note", None),
            ("schema-election", None),
            ("schema-file", Some(Item::File)),
            ("schema-rows", None),
            ("loop", None),
        ] {
            assert_eq!(Item::of(open), item, "{open}");
            if let Some(item) = item {
                assert_eq!(item.word(), open);
            }
        }
    }

    /// **Lay the schema is disabled with the first reason that holds**
    /// (Spec 6.5, act c): "not in your roles", "this agent's schema is
    /// laid", "admin-con is not connected", "the agent is loaded; unload it
    /// first", and any other in the Move pane's words.
    ///
    /// Perturbation (measured 2026-12-24): judge the connection before the
    /// laid schema, and a laid agent whose admin-con is away reads
    /// "admin-con is not connected".
    #[test]
    fn lay_is_disabled_with_the_first_reason_that_holds() {
        let all: BTreeSet<String> = ["lay-schema".to_owned()].into_iter().collect();
        let ceiling = vec!["lay-schema".to_owned()];
        let down = Some("unloaded");
        assert_eq!(
            lay_why(&all, false, Some(true), &ceiling, down, false),
            None
        );
        assert_eq!(
            lay_why(&BTreeSet::new(), true, None, &[], Some("loaded"), false),
            Some(NOT_IN_ROLES)
        );
        assert_eq!(
            lay_why(&all, true, None, &[], Some("loaded"), false),
            Some(LAID)
        );
        assert_eq!(
            lay_why(&all, false, None, &ceiling, Some("loaded"), false),
            Some(NOT_CONNECTED)
        );
        assert_eq!(
            lay_why(&all, false, Some(false), &ceiling, down, false),
            Some(why::BEFORE_EIGHT)
        );
        assert_eq!(
            lay_why(&all, false, Some(true), &[], down, false),
            Some(why::LAY_NOT_CEILING)
        );
        assert_eq!(
            lay_why(&all, false, Some(true), &ceiling, Some("loaded"), false),
            Some(LOADED)
        );
        assert_eq!(
            lay_why(&all, false, Some(true), &ceiling, None, false),
            Some(why::NOT_READ)
        );
        assert_eq!(
            lay_why(&all, false, Some(true), &ceiling, down, true),
            Some(why::IN_TRANSITION)
        );
        assert_eq!(NOT_IN_ROLES, "not in your roles");
        assert_eq!(LAID, "this agent's schema is laid");
        assert_eq!(NOT_CONNECTED, "admin-con is not connected");
        assert_eq!(LOADED, "the agent is loaded; unload it first");
    }
}
