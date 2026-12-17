//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **A staged table's rows, one by one** (Spec 6.4): the schema page's
//! rows pane (`<section id="rows-pane">`) lists the selected table's live
//! rows on the version staged for the agent, the key column first, each row
//! selectable by the page's `row` query; under the list, the row's form, one
//! field per column, and the selected row's versions, newest first. A
//! person whose grant carries `seed` saves a row (new, or over the version
//! read) and removes one; every grant holder reads them.
//!
//! - `POST /agents/{agent}/prepare/schema/tables/{table}/rows`: `staged`
//!   (the staged version the page read), `row` (empty for a new row),
//!   `read` (the row's version the page read, 0 for a new row) and
//!   `c_<column>` per column. A field left empty is absent from the row; an
//!   `integer` field is read as a signed 64-bit integer, a `boolean` one as
//!   `true` or `false`, a `json` one as JSON of the write grammar, and a
//!   `text` one as it stands. The row is then judged by the table's column
//!   rules ([`crate::schema_file::row::judge_object`]), never by rules of
//!   this module's.
//! - `POST /agents/{agent}/prepare/schema/tables/{table}/rows/{row}/remove`:
//!   `staged` and `read`.
//!
//! **Each write takes the admin writes' order** (Spec 2.13), as the schema
//! page's and the import's do: the identities and the form checked before
//! any record (400); the session; the grant, with one refusal record (none
//! 404 as an unknown agent, no `seed` 403); every reference resolved by the
//! store with no record (the agent, the staged version posted and its
//! table, the row: unknown 404); a staging moved since the page was read
//! 409, naming the version staged now, with no record; the row judged with
//! no record (422, naming the column and why); then the first record
//! ([`SAVE`] or [`REMOVE`], target the row), the write, and its outcome. A
//! landed write answers 303 to the page with the staged version, the table
//! by its place and the row selected. A refusal past the judge redraws the
//! page with the fields as typed and **the `read` the person posted**, never
//! the head now, so a second press meets the same check and only a fresh
//! read of the page moves it forward.

use std::collections::BTreeMap;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use serde_json::{Map, Value};

use crate::schema_file::row::{RowRefused, RowValue, judge_object};
use crate::schema_file::{self, COLUMNS_BOUND, ColumnType, Table, is_identifier};
use crate::state_value::{WRITTEN_BOUND, indented, written};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::Author;
use crate::store::state::WRITE_LINE;
use crate::store::state_row::{APPROVE, CLEAR, REMOVE, RowWrote, SAVE, StateRow, rows_read};
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::{GONE, NOT_GRANTED};
use crate::surfaces::prepare_import::NO_SUCH_TABLE;
use crate::surfaces::prepare_schema::{is_version_id, rows_answered};
use crate::surfaces::prompt_box::{strict, version_of};
use crate::surfaces::reading::{Seams, fault, not_found, session_of};

/// A row's save, new or over the version read.
pub const ROWS_PATH: &str = "/agents/{agent}/prepare/schema/tables/{table}/rows";
/// A row's removal.
pub const REMOVE_PATH: &str = "/agents/{agent}/prepare/schema/tables/{table}/rows/{row}/remove";
/// Where every live row of a staged table is removed (`POST`).
pub const APPROVE_PATH: &str = "/agents/{agent}/prepare/schema/tables/{table}/rows/{row}/approve";
/// The refusal of an Approve by a person holding no `operator` role on the
/// agent.
pub const NOT_AN_OPERATOR: &str = "Approving a row needs the operator role on this agent.";
/// The refusal of an Approve of a row removed since the page was read.
pub const REMOVED_NOT_APPROVED: &str =
    "The row was removed since the page was read, so it is not approved. Nothing was written.";
/// The refusal of an Approve on a table whose rows carry no approval.
pub const NO_APPROVAL_HERE: &str =
    "This table's rows carry no approval: only routes, supervisory and tools do.";
pub const CLEAR_PATH: &str = "/agents/{agent}/prepare/schema/tables/{table}/clear";

/// **The most rows the pane lists**; a line says how many more the table
/// holds.
pub const ROWS_SHOWN: usize = 200;
/// **The most characters a cell of the list shows**; the row's form shows the
/// whole value.
pub const CELL_SHOWN: usize = 120;

/// **The most bytes a row form's request carries**: the fields as drawn,
/// at most [`WRITTEN_BOUND`] bytes together ([`RowsView::read`] draws a
/// `json` field compact where indenting would pass it), each byte at most
/// six as the browser posts it (a line break goes as CR LF percent-encoded),
/// and the fields' names and the other fields beside them. So a row the
/// store holds is saved again from its form, never met by a bare 413
/// (the self-check of 2026-12-14).
pub const ROW_FORM_MOST: usize = 6 * WRITTEN_BOUND + 16 * 1024;

/// **The rows pane of a version no longer staged** says why it lists no
/// row: a refused write's redraw keeps the version it posted, whose columns
/// may not be those the rows are judged by now.
pub const ROWS_NOT_STAGED: &str = "This version is no longer staged, so the table's rows are not listed under it. Read the page again for the version staged now.";

/// The form posted is not the row form, or names a field twice.
pub const NOT_THE_ROW_FORM: &str = "The form is not the row form.";
/// The row named is not one of the agent's table's.
pub const NO_SUCH_ROW: &str = "The table holds no row of that identity for this agent.";
/// Beside every refusal of a row write.
pub const NOTHING_WRITTEN: &str = "Nothing was written.";
/// Under the row form: what a save does.
pub const ROW_SAVE_SAID: &str = "A save makes the row's next version over the version shown; a field left empty is absent from the row.";

/// **The rows' routes**, merged into the reading surface's, each body
/// bounded at [`ROW_FORM_MOST`].
pub fn routes(seams: Seams) -> Router<Store> {
    let save_seams = seams.clone();
    let remove_seams = seams.clone();
    let approve_seams = seams.clone();
    let clear_seams = seams;
    Router::new()
        .route(
            ROWS_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, table)): Path<(String, String)>,
                      body: Bytes| {
                    let seams = save_seams.clone();
                    async move { save(store, &seams, headers, agent, table, body).await }
                },
            )
            .layer(DefaultBodyLimit::max(ROW_FORM_MOST)),
        )
        .route(
            REMOVE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, table, row)): Path<(String, String, String)>,
                      body: Bytes| {
                    let seams = remove_seams.clone();
                    async move { remove(store, &seams, headers, agent, table, row, body).await }
                },
            )
            .layer(DefaultBodyLimit::max(ROW_FORM_MOST)),
        )
        .route(
            APPROVE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, table, row)): Path<(String, String, String)>,
                      body: Bytes| {
                    let seams = approve_seams.clone();
                    async move { approve(store, &seams, headers, agent, table, row, body).await }
                },
            )
            .layer(DefaultBodyLimit::max(ROW_FORM_MOST)),
        )
        .route(
            CLEAR_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, table)): Path<(String, String)>,
                      body: Bytes| {
                    let seams = clear_seams.clone();
                    async move { clear(store, &seams, headers, agent, table, body).await }
                },
            )
            .layer(DefaultBodyLimit::max(ROW_FORM_MOST)),
        )
}

// ---------------------------------------------------------------- forms

/// Whether `id` is of a row's identity's shape, `sr-` and 16 hex digits.
pub fn is_row_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("sr-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **A form's fields**, each decoded strictly and given at most once, every
/// name admitted by `admit`; else none.
fn fields(body: &[u8], admit: impl Fn(&str) -> bool) -> Option<BTreeMap<String, String>> {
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

/// A column field's name, `c_<column>`, as its column's name.
fn column_field(key: &str) -> Option<&str> {
    key.strip_prefix("c_").filter(|name| is_identifier(name))
}

/// **The row form as posted**: the staged version the page read, the row
/// (none for a new one), the row's version read (0 for a new one), and
/// each column's field as typed, by the column's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowForm {
    pub staged: String,
    pub row: Option<String>,
    pub read: i64,
    pub fields: BTreeMap<String, String>,
    /// Posted from the agent page's Details column (`back=loop`, act 3b):
    /// answered there.
    pub to_loop: bool,
}

/// **The one way back a form may name**, `back=loop`: the agent page's
/// Details column (act 3b). Any other value refuses the form.
fn to_loop(f: &mut BTreeMap<String, String>) -> Result<bool, &'static str> {
    match f.remove("back").as_deref() {
        None => Ok(false),
        Some("loop") => Ok(true),
        Some(_) => Err(NOT_THE_ROW_FORM),
    }
}

/// **The row form**: `staged`, `row`, `read` and `c_<column>` per column,
/// and `back=loop` where the agent page posted it, each once and nothing
/// else, decoded strictly; a new row (`row` empty)
/// read at 0, a row named at 1 or more. A field's line breaks are taken
/// back to LF, since a browser posts a textarea's as CR LF.
pub fn parse_row_form(body: &[u8]) -> Result<RowForm, &'static str> {
    let mut f = fields(body, |k| {
        matches!(k, "staged" | "row" | "read" | "back") || column_field(k).is_some()
    })
    .ok_or(NOT_THE_ROW_FORM)?;
    let to_loop = to_loop(&mut f)?;
    let staged = f
        .remove("staged")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_ROW_FORM)?;
    let read = f
        .remove("read")
        .as_deref()
        .and_then(version_of)
        .ok_or(NOT_THE_ROW_FORM)?;
    let row = match f.remove("row").ok_or(NOT_THE_ROW_FORM)? {
        r if r.is_empty() && read == 0 => None,
        r if is_row_id(&r) && read >= 1 => Some(r),
        _ => return Err(NOT_THE_ROW_FORM),
    };
    if f.len() > COLUMNS_BOUND {
        return Err(NOT_THE_ROW_FORM);
    }
    let fields = f
        .into_iter()
        .map(|(k, v)| {
            let name = column_field(&k).unwrap_or_default().to_owned();
            (name, line_feeds(&v))
        })
        .collect();
    Ok(RowForm {
        staged,
        row,
        read,
        fields,
        to_loop,
    })
}

/// **The remove form**: `staged` and `read` (1 or more), and `back=loop`
/// where the agent page posted it, each once.
pub fn parse_remove_form(body: &[u8]) -> Result<(String, i64, bool), &'static str> {
    let mut f =
        fields(body, |k| matches!(k, "staged" | "read" | "back")).ok_or(NOT_THE_ROW_FORM)?;
    let to_loop = to_loop(&mut f)?;
    let staged = f
        .remove("staged")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_ROW_FORM)?;
    let read = f
        .remove("read")
        .as_deref()
        .and_then(version_of)
        .filter(|r| *r >= 1)
        .ok_or(NOT_THE_ROW_FORM)?;
    Ok((staged, read, to_loop))
}

/// **Every line break taken to LF**, a CR LF and a lone CR alike, as a
/// browser's form takes a text box's to CR LF: so no text value holds a
/// CR, and a value drawn in a box comes back byte for byte (the self-check
/// of 2026-12-14).
pub fn line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// **The clear form**: `staged` and `read`, the rows the page read
/// ([`rows_read`], 64 lowercase hex digits), each once.
pub fn parse_clear_form(body: &[u8]) -> Result<(String, String), &'static str> {
    let mut f = fields(body, |k| matches!(k, "staged" | "read")).ok_or(NOT_THE_ROW_FORM)?;
    let staged = f
        .remove("staged")
        .filter(|v| is_version_id(v))
        .ok_or(NOT_THE_ROW_FORM)?;
    let read = f
        .remove("read")
        .filter(|r| r.len() == 64 && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .ok_or(NOT_THE_ROW_FORM)?;
    Ok((staged, read))
}

/// **The row object the fields spell**, each by its column's type: an
/// empty field absent; an `integer` field an integer where it reads as
/// one, a `boolean` field `true` or `false`, and a `json` field its JSON of
/// the write grammar (refused here where it is not, naming the column);
/// any other field as its text, so the column rules
/// ([`judge_object`]) judge it and name what it should hold.
pub fn object_of(
    table: &Table,
    fields: &BTreeMap<String, String>,
) -> Result<Map<String, Value>, RowRefused> {
    let mut object = Map::new();
    for (name, raw) in fields {
        if raw.is_empty() {
            continue;
        }
        let value = match table.column(name).map(|c| c.column_type) {
            Some(ColumnType::Integer) => match raw.trim().parse::<i64>() {
                Ok(n) => Value::from(n),
                Err(_) => Value::String(raw.clone()),
            },
            Some(ColumnType::Boolean) => match raw.trim() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => Value::String(raw.clone()),
            },
            Some(ColumnType::Json) => {
                let spelled = written(raw).map_err(|why| RowRefused {
                    column: Some(name.clone()),
                    why: format!("is not JSON of the write grammar: {why}"),
                })?;
                serde_json::from_str(spelled.spelling()).map_err(|e| RowRefused {
                    column: Some(name.clone()),
                    why: format!("is not JSON: {e}"),
                })?
            }
            Some(ColumnType::Text) | None => Value::String(raw.clone()),
        };
        object.insert(name.clone(), value);
    }
    Ok(object)
}

/// **The row the fields spell, judged** by the table's column rules, then
/// by its table's checks where it is one of the nine, a typed approval
/// refused, and `origin` `operator` where some named append names the
/// table (`appended`; `schema_file::fixed_rows`).
pub fn judged(
    table: &Table,
    appended: bool,
    fields: &BTreeMap<String, String>,
) -> Result<RowValue, RowRefused> {
    let object = object_of(table, fields)?;
    let row = judge_object(table, &object)?;
    schema_file::fixed_rows::judge_saved(&table.name, appended, &object)?;
    Ok(row)
}

// ---------------------------------------------------------------- views

/// **What a refused row write keeps for the page it redraws**: the row
/// (none for a new one), the version the person posted as read, the
/// fields as typed (none for a removal, whose form showed the head), and
/// the sentence.
#[derive(Debug, Clone, Default)]
pub struct RowKept {
    pub row: Option<String>,
    pub read: i64,
    pub fields: Option<BTreeMap<String, String>>,
    pub outcome: String,
    /// The write refused was a clear: the redraw draws no confirm, so a
    /// second press never removes rows the person has not read; they read
    /// the page again (the Planner's review of #444).
    pub clear_refused: bool,
}

/// A column at the head of the list and the form.
pub struct ColumnHead {
    pub name: String,
    pub column_type: &'static str,
    pub key: bool,
    pub required: bool,
}

/// One live row in the list.
pub struct RowLine {
    pub href: String,
    pub cells: Vec<String>,
    pub selected: bool,
    /// Where the table's rows carry an approval: whether this one's stands.
    pub approved: Option<bool>,
}

/// **The Approve form** of the row selected, for a table whose rows carry
/// an approval: its action, the version read, and what stands.
pub struct ApproveView {
    pub action: String,
    pub read: i64,
    pub said: String,
}

/// The note over the rows of `routes`.
pub const ROUTES_ORDER_SAID: &str = "Rules are read in order of position, and the first match wins. The agent judges at load whether each loop is laid, and whether a rule names its own uid or a group of it.";

/// The note over a table some named append names.
pub const ORIGIN_SAID: &str = "A named append adds rows to this table, and each row Install state lays holds origin operator: the agent refuses any other. A new row's origin reads operator, and a save holding any other is refused.";

/// The note over a table whose rows carry an approval.
pub const APPROVAL_SAID: &str = "Each row is approved by Approve, by a person holding the operator role on the agent. An edit saves the row without its approval, and Install state sends no row that is not approved.";

/// One field of the row form.
pub struct FieldView {
    pub name: String,
    pub column_type: &'static str,
    pub key: bool,
    pub required: bool,
    /// Drawn as a textarea: a `json` column, or text holding a line break
    /// a one-line field would drop.
    pub wide: bool,
    pub value: String,
}

/// **The row form**: a new row's, or the row selected's over the version
/// read.
pub struct RowFormView {
    pub row: String,
    pub read: i64,
    pub is_new: bool,
    pub fields: Vec<FieldView>,
    pub remove_action: String,
}

/// One version of the selected row.
pub struct VersionLine {
    pub version: i64,
    pub at: String,
    pub by: String,
    pub source: &'static str,
    pub removed: bool,
}

/// **The clear's confirm**: the table, its count and the rows read, drawn
/// for a person whose grant carries `seed` where the table holds a live row.
pub struct ClearView {
    pub action: String,
    pub read: String,
    pub said: String,
    pub button: String,
}

/// **The rows pane** (`prepare_rows.html`, included with this named `r`).
pub struct RowsView {
    pub agent_id: String,
    pub table: String,
    pub staged: String,
    pub heads: Vec<ColumnHead>,
    pub lines: Vec<RowLine>,
    pub count_said: String,
    pub more_said: Option<String>,
    pub new_href: String,
    pub new_selected: bool,
    pub action: String,
    pub form: Option<RowFormView>,
    pub clear: Option<ClearView>,
    pub save_said: &'static str,
    pub versions: Vec<VersionLine>,
    pub versions_said: Option<String>,
    pub outcome: Option<String>,
    /// **Drawn in the agent page's Details column** (act 3b): the form and
    /// the versions alone, the list being the tables column's, each form
    /// posting `back=loop`.
    pub details: bool,
    /// The version drawn is the one staged now; false on a refused write's
    /// redraw of a version no longer staged, which the Details column says.
    pub on_staged: bool,
    /// The notes over one of the nine tables (`schema_file::fixed_rows`):
    /// `routes`'s order, the approval's rule.
    pub notes: Vec<&'static str>,
    /// What the table's checks say of its rows as stored: each row a value
    /// check refuses, each chained pair no `state_output` row holds, and the
    /// rows not approved. Install state refuses while one stands; a save is
    /// never refused for them.
    pub warnings: Vec<String>,
    /// The Approve form, for the row selected where its table approves.
    pub approve: Option<ApproveView>,
    /// The table's rows carry an approval, drawn as a column of the list.
    pub approves: bool,
}

impl RowsView {
    /// **The pane scoped to the Details column**: no list, no clear, the
    /// new row's link on the agent page.
    pub fn in_details(&mut self, agent: &str) {
        self.details = true;
        self.lines.clear();
        self.clear = None;
        self.more_said = None;
        self.new_href = format!("/agents/{agent}/loop?rows={}&row=new", self.table);
    }
}

/// A row's value as its object, empty where it holds none.
fn object_in(row: &StateRow) -> Map<String, Value> {
    row.value
        .as_deref()
        .and_then(|v| serde_json::from_str(v).ok())
        .unwrap_or_default()
}

/// **A column's value as its field shows it**: text as it stands, any
/// other value in its compact spelling, a `json` one indented.
fn shown(column_type: ColumnType, value: Option<&Value>) -> String {
    match (column_type, value) {
        (_, None | Some(Value::Null)) => String::new(),
        (ColumnType::Text, Some(Value::String(s))) => s.clone(),
        (ColumnType::Json, Some(v)) => {
            let compact = v.to_string();
            match written(&compact) {
                Ok(w) => indented(w.spelling()),
                Err(_) => compact,
            }
        }
        (_, Some(v)) => v.to_string(),
    }
}

/// A cell of the list: the value in one line, cut at [`CELL_SHOWN`] bytes.
fn cell(column_type: ColumnType, value: Option<&Value>) -> String {
    let text = match (column_type, value) {
        (_, None | Some(Value::Null)) => String::new(),
        (ColumnType::Text, Some(Value::String(s))) => s.replace('\n', " "),
        (_, Some(v)) => v.to_string(),
    };
    // Cut by characters, as the Spec counts them, never by bytes, so a cell
    // of non-ASCII text shows as many as one of ASCII (CodeRabbit on #444).
    match text.char_indices().nth(CELL_SHOWN) {
        None => text,
        Some((end, _)) => format!("{}...", &text[..end]),
    }
}

/// A person's name as a version shows it.
fn author_words(author: Author) -> String {
    match author {
        Author::Person { name, .. } => name,
        Author::Claim(claim) => format!("{claim} (a claim)"),
        Author::Absent => "nobody named".to_owned(),
    }
}

/// **The table's columns in the pane's order**: the key's columns first,
/// in the key's order, then the others as the table declares them.
fn ordered(table: &Table) -> Vec<&schema_file::Column> {
    let mut columns: Vec<_> = table.columns.iter().collect();
    columns.sort_by_key(|c| {
        table
            .key
            .columns()
            .iter()
            .position(|k| *k == c.name)
            .unwrap_or(usize::MAX)
    });
    columns
}

impl RowsView {
    /// **The rows pane** for `table` (at `place` in the staged version
    /// `staged`) of `agent`, its live `rows` read, `selected` the row the
    /// page asks for, the form only where the person `may_write`, the
    /// Approve form only where `person` also holds `operator`, and
    /// `kept` what a refused write typed. Where `staged` is no longer the
    /// version staged (`on_staged` false, a refused write's redraw of the
    /// version it posted), the live rows are not listed under its columns
    /// and no clear is offered: the form, the read and the sentence stand
    /// (CodeRabbit on #444). None where the row selected is not one of the
    /// agent's table's.
    #[allow(clippy::too_many_arguments)]
    pub async fn read(
        store: &Store,
        agent: &str,
        id: &AgentId,
        person: &str,
        staged: &str,
        place: usize,
        table: &Table,
        rows: &[StateRow],
        selected: Option<&str>,
        may_write: bool,
        on_staged: bool,
        kept: Option<&RowKept>,
    ) -> anyhow::Result<Option<RowsView>> {
        let listed: &[StateRow] = if on_staged { rows } else { &[] };
        let page = format!("/agents/{agent}/prepare/schema?version={staged}&table={place}");
        let columns = ordered(table);
        let versions = match selected {
            Some(row) => {
                let versions = store.state_row_versions(id, row).await?;
                if versions.first().is_none_or(|v| v.table_name != table.name) {
                    return Ok(None);
                }
                versions
            }
            None => Vec::new(),
        };
        let fixed = schema_file::fixed::shape(&table.name).is_some();
        let approves = fixed && schema_file::fixed_rows::approves(&table.name);
        // **Whether some named append names the table**, read from the
        // version drawn, whose rows hold `origin` `operator` (Spec 6.4).
        let appended = appended_in(
            store
                .schema_version(staged)
                .await?
                .as_ref()
                .map(|v| v.text.as_bytes()),
            &table.name,
        );
        let lines = listed
            .iter()
            .take(ROWS_SHOWN)
            .map(|r| {
                let object = object_in(r);
                RowLine {
                    href: format!("{page}&row={}", r.row_id),
                    cells: columns
                        .iter()
                        .map(|c| cell(c.column_type, object.get(&c.name)))
                        .collect(),
                    selected: Some(r.row_id.as_str()) == selected,
                    approved: approves.then(|| r.approval_stands()),
                }
            })
            .collect();
        let mut notes = Vec::new();
        if fixed && table.name == schema_file::fixed::ROUTES {
            notes.push(ROUTES_ORDER_SAID);
        }
        if approves {
            notes.push(APPROVAL_SAID);
        }
        if appended {
            notes.push(ORIGIN_SAID);
        }
        let warnings = if fixed || appended {
            warnings_of(store, id, &table.name, appended, listed).await?
        } else {
            Vec::new()
        };
        // The role read only where the table approves (Spec 6.4): the form
        // is drawn for an operator holder alone, as the write admits. A
        // refused save's redraw draws the fields as typed, which are not the
        // head's values, so no Approve is offered beside them: an approval
        // is given to the values shown, once the row is read again.
        let may_approve = approves
            && may_write
            && kept.is_none_or(|k| k.fields.is_none())
            && store
                .roles_on(person, id)
                .await?
                .iter()
                .any(|r| r == "operator");
        let approve = may_approve
            .then(|| versions.first().filter(|v| v.value.is_some()))
            .flatten()
            .map(|h| ApproveView {
                action: format!(
                    "/agents/{agent}/prepare/schema/tables/{}/rows/{}/approve",
                    table.name, h.row_id
                ),
                read: h.version,
                said: if h.approval_stands() {
                    format!("Approved in version {}.", h.version)
                } else {
                    "Not approved: Install state does not send it.".to_owned()
                },
            });
        let count_said = match rows.len() {
            _ if !on_staged => ROWS_NOT_STAGED.to_owned(),
            0 => "The table holds no live row.".to_owned(),
            1 => "The table holds 1 live row.".to_owned(),
            n => format!("The table holds {n} live rows, in the order of their keys."),
        };
        let more_said = (listed.len() > ROWS_SHOWN).then(|| {
            let more = listed.len() - ROWS_SHOWN;
            format!(
                "{more} more {} not listed: the first {ROWS_SHOWN} are.",
                if more == 1 { "row is" } else { "rows are" }
            )
        });
        let head = versions.first().filter(|v| v.value.is_some());
        let form = may_write.then(|| {
            // The form's row: the one a refused write named, else the row
            // selected where it is live, else a new one.
            let (row, read, object) = match kept {
                Some(k) => (k.row.clone(), k.read, head.map(object_in)),
                None => match head {
                    Some(h) => (Some(h.row_id.clone()), h.version, Some(object_in(h))),
                    None => (None, 0, None),
                },
            };
            let typed = kept.and_then(|k| k.fields.as_ref());
            // A `json` field is drawn indented unless the fields drawn so
            // would pass the row's bound, and then compact: indenting has
            // no bound of its own, and the form's request is sized on the
            // fields as drawn (`ROW_FORM_MOST`).
            let draw = |compact: bool| -> Vec<FieldView> {
                columns
                    .iter()
                    .filter(|c| {
                        !(approves
                            && schema_file::fixed_rows::is_approval_column(&table.name, &c.name))
                    })
                    .map(|c| {
                        let held = object.as_ref().and_then(|o| o.get(&c.name));
                        let value = match typed {
                            Some(typed) => typed.get(&c.name).cloned().unwrap_or_default(),
                            None if row.is_some() => match (compact, held) {
                                (true, Some(v)) if c.column_type == ColumnType::Json => {
                                    v.to_string()
                                }
                                _ => shown(c.column_type, held),
                            },
                            // A new row of an appended table is the
                            // operator's.
                            None if appended && c.name == schema_file::fixed_rows::ORIGIN => {
                                schema_file::fixed_rows::OPERATOR.to_owned()
                            }
                            None => String::new(),
                        };
                        FieldView {
                            name: c.name.clone(),
                            column_type: c.column_type.as_str(),
                            key: table.key.holds(&c.name),
                            required: c.required,
                            wide: c.column_type == ColumnType::Json || value.contains(['\n', '\r']),
                            value,
                        }
                    })
                    .collect()
            };
            let mut fields = draw(false);
            if fields.iter().map(|f| f.value.len()).sum::<usize>() > WRITTEN_BOUND {
                fields = draw(true);
            }
            let remove_action = match &row {
                Some(r) => format!(
                    "/agents/{agent}/prepare/schema/tables/{}/rows/{r}/remove",
                    table.name
                ),
                None => String::new(),
            };
            RowFormView {
                is_new: row.is_none(),
                row: row.unwrap_or_default(),
                read,
                fields,
                remove_action,
            }
        });
        let versions_said = versions.first().map(|v| {
            format!(
                "The versions of the row whose key is {}, newest first{}.",
                v.key,
                if v.value.is_none() {
                    "; its newest removed it"
                } else {
                    ""
                }
            )
        });
        let mut lines_of_versions = Vec::with_capacity(versions.len());
        for v in &versions {
            lines_of_versions.push(VersionLine {
                version: v.version,
                at: v.saved_at.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
                by: author_words(store.author(Some(&v.person_id)).await?),
                source: v.source.word(),
                removed: v.value.is_none(),
            });
        }
        let clear = (may_write
            && !listed.is_empty()
            && !kept.is_some_and(|k| k.clear_refused))
            .then(|| {
            let (n, rows_word) = match rows.len() {
                1 => ("1".to_owned(), "row"),
                n => (n.to_string(), "rows"),
            };
            ClearView {
                action: format!("/agents/{agent}/prepare/schema/tables/{}/clear", table.name),
                read: rows_read(rows),
                said: format!(
                    "This removes the {n} live {rows_word} of the table {}, each as its next version holding no value; earlier versions stay. A row written since this page was read stops the removal, and nothing is removed.",
                    table.name
                ),
                button: format!("Remove the {n} {rows_word} of {}", table.name),
            }
        });
        Ok(Some(RowsView {
            agent_id: agent.to_owned(),
            table: table.name.clone(),
            staged: staged.to_owned(),
            heads: columns
                .iter()
                .map(|c| ColumnHead {
                    name: c.name.clone(),
                    column_type: c.column_type.as_str(),
                    key: table.key.holds(&c.name),
                    required: c.required,
                })
                .collect(),
            lines,
            count_said,
            more_said,
            new_selected: selected.is_none() && kept.is_none_or(|k| k.row.is_none()),
            new_href: page,
            action: format!("/agents/{agent}/prepare/schema/tables/{}/rows", table.name),
            form,
            clear,
            save_said: ROW_SAVE_SAID,
            versions: lines_of_versions,
            versions_said,
            outcome: kept.map(|k| k.outcome.clone()),
            details: false,
            on_staged,
            notes,
            warnings,
            approve,
            approves,
        }))
    }
}

/// **What one of the nine tables' checks say of its live rows**, each a
/// sentence naming the row by its key: a value its table's check refuses,
/// a chained pair no `state_output` row holds, the rows not approved, an
/// empty `routes` and a 17th `group` route; and of a table some named
/// append names (`appended`), the rows whose `origin` is not `operator`.
/// The same checks refuse Install state (`link::state_install`); here they
/// warn of rows stored before a rule, and no save is refused for them.
pub async fn warnings_of(
    store: &Store,
    id: &AgentId,
    table: &str,
    appended: bool,
    rows: &[StateRow],
) -> anyhow::Result<Vec<String>> {
    use schema_file::fixed_rows;
    let mut said = Vec::new();
    let objects: Vec<(String, Map<String, Value>)> =
        rows.iter().map(|r| (r.key.clone(), object_in(r))).collect();
    for (key, object) in &objects {
        if let Err(r) = fixed_rows::judge_values(table, object) {
            said.push(format!("The row whose key is {key}: {r}."));
        }
    }
    if appended {
        let not = objects
            .iter()
            .filter(|(_, o)| fixed_rows::judge_origin(o).is_err())
            .count();
        if not > 0 {
            said.push(format!(
                "{not} of the table's {} live {} an origin other than operator, and Install state refuses until each is saved with operator or removed.",
                rows.len(),
                if not == 1 { "rows holds" } else { "rows hold" }
            ));
        }
    }
    if table == schema_file::fixed::ROUTES
        && let Some(at) = fixed_rows::group_past_bound(objects.iter().map(|(_, o)| o))
    {
        said.push(format!(
            "The row whose key is {} {}; Install state refuses until the table holds 16 or fewer.",
            objects[at].0,
            fixed_rows::GROUP_ROUTES_SAID
        ));
    }
    if fixed_rows::approves(table) {
        let not = rows.iter().filter(|r| !r.approval_stands()).count();
        if not > 0 {
            said.push(format!(
                "{not} of the table's {} live {} not approved, and Install state sends none until each is.",
                rows.len(),
                if not == 1 { "rows is" } else { "rows are" }
            ));
        }
    }
    if table == schema_file::fixed::ROUTES && rows.is_empty() {
        said.push(ROUTES_EMPTY.to_owned());
    }
    if fixed_rows::BEHAVIOUR.contains(&table) {
        let mut tables = BTreeMap::new();
        let outputs = if table == "state_output" {
            objects.clone()
        } else {
            store
                .state_rows(id, "state_output")
                .await?
                .iter()
                .map(|r| (r.key.clone(), object_in(r)))
                .collect()
        };
        tables.insert("state_output".to_owned(), outputs);
        tables.insert(table.to_owned(), objects);
        for u in fixed_rows::unchained(&tables)
            .into_iter()
            .filter(|u| u.table == table)
        {
            said.push(unchained_said(&u));
        }
    }
    Ok(said)
}

/// The sentence of an empty `routes`.
pub const ROUTES_EMPTY: &str = "The table routes holds no row, so the agent's gate would admit no one: a serving load refuses it, and Install state does too. Its first row is gate-con's uid and the agent's loop.";

/// **A chained pair no `state_output` row holds**, said.
pub fn unchained_said(u: &schema_file::fixed_rows::Unchained) -> String {
    format!(
        "The row of {} whose key is {} chains to the pair ({}, {}), which no state_output row holds; Install state refuses until one does.",
        u.table, u.key, u.verb, u.noun_kind
    )
}

// ---------------------------------------------------------------- writes

/// **The grant on a row write, before any reference is resolved**: none
/// answers as an unknown agent, one not carrying `seed` is refused, each
/// with one refusal record naming the row.
async fn granted(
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
async fn closed(
    store: &Store,
    first: &str,
    wrote: anyhow::Result<RowWrote>,
) -> Result<RowWrote, Response> {
    let unknown = crate::store::commit::outcome_unknown(&wrote);
    match wrote {
        Ok(w) => {
            if !matches!(w, RowWrote::Done(_)) {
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

/// The table posted and its place in the staged version posted, the
/// references a row write resolves; an answer where one is unknown.
struct Resolved {
    table: Table,
    place: usize,
    /// Whether some named append names the table.
    appended: bool,
}

/// **The references a row write names, resolved by the store** with no
/// record: the agent, the staged version posted and its table (unknown
/// 404), and where one is named the row, one of the agent's table's
/// (unknown 404).
async fn resolved(
    store: &Store,
    id: &AgentId,
    staged: &str,
    table: &str,
    row: Option<&str>,
) -> Result<Resolved, Response> {
    match store.agent(id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    }
    let version = match store.schema_version(staged).await {
        Ok(Some(version)) => version,
        Ok(None) => return Err((StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response()),
        Err(e) => return Err(fault(e)),
    };
    let file = match schema_file::parse_saved(version.text.as_bytes()) {
        Ok(file) => file,
        Err(r) => {
            return Err(fault(anyhow::anyhow!(
                "a saved version does not parse: {r}"
            )));
        }
    };
    let Some(place) = file.tables.iter().position(|t| t.name == table) else {
        return Err((StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response());
    };
    if let Some(row) = row {
        match store.state_row_versions(id, row).await {
            Ok(versions) if versions.first().is_some_and(|v| v.table_name == table) => {}
            Ok(_) => return Err((StatusCode::NOT_FOUND, NO_SUCH_ROW).into_response()),
            Err(e) => return Err(fault(e)),
        }
    }
    Ok(Resolved {
        table: file.tables[place].clone(),
        place,
        appended: file.appended(table),
    })
}

/// **The version staged now, where it is not the one posted**: the
/// sentence a moved staging answers, else none.
async fn moved(store: &Store, id: &AgentId, posted: &str) -> Result<Option<String>, Response> {
    match store.staged_schema(id).await {
        Ok(Some(s)) if s.version.version_id == posted => Ok(None),
        Ok(now) => Ok(Some(moved_said(
            now.map(|s| s.version.version_id).as_deref(),
        ))),
        Err(e) => Err(fault(e)),
    }
}

/// The sentence a staging moved answers, naming the version staged now.
fn moved_said(now: Option<&str>) -> String {
    match now {
        Some(now) => format!(
            "The schema staged for this agent moved since the page was read: version {now} is staged now. {NOTHING_WRITTEN} Read the page again to write under it."
        ),
        None => format!("No schema is staged for this agent now. {NOTHING_WRITTEN}"),
    }
}

/// **What a write that did not land answers**, in the page's words: its
/// status and sentence; none where it answers no page.
fn refused_said(wrote: &RowWrote) -> Option<(StatusCode, String)> {
    Some(match wrote {
        RowWrote::Stale(now) => (
            StatusCode::CONFLICT,
            format!(
                "The row has a newer version since the page was read: version {now} is its newest now. {NOTHING_WRITTEN} Read the page again to write over it."
            ),
        ),
        RowWrote::StagingMoved(now) => (StatusCode::CONFLICT, moved_said(now.as_deref())),
        RowWrote::KeyTaken => (
            StatusCode::CONFLICT,
            format!("Another live row of the table holds that key. {NOTHING_WRITTEN}"),
        ),
        RowWrote::Unchanged => (
            StatusCode::CONFLICT,
            "Nothing changed: the row is its newest version's, byte for byte.".to_owned(),
        ),
        RowWrote::Unknown => (
            StatusCode::CONFLICT,
            format!("The row is no longer live: it was removed. {NOTHING_WRITTEN}"),
        ),
        RowWrote::TableMoved(now) => (
            StatusCode::CONFLICT,
            format!(
                "The table's rows changed since the page was read: it holds {now} live {} now. {NOTHING_WRITTEN} Read the page again to remove them.",
                if *now == 1 { "row" } else { "rows" }
            ),
        ),
        _ => return None,
    })
}

/// The page with the staged version, the table by its place and the row
/// selected.
fn back(agent: &str, staged: &str, place: usize, row: &str) -> String {
    format!("/agents/{agent}/prepare/schema?version={staged}&table={place}&row={row}")
}

/// **Save a row** (`POST`), new or over the version read: see the module's
/// order.
pub async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    table: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_identifier(&table) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the table asked for is not of its name's shape",
        )
            .into_response();
    }
    let form = match parse_row_form(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let row_id = match &form.row {
        Some(row) => row.clone(),
        None => match store.mint_key("sr").await {
            Ok(row) => row,
            Err(e) => return fault(e),
        },
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateRow(&row_id),
        SAVE,
    )
    .await
    {
        return answer;
    }
    let Resolved {
        table: declared,
        place,
        appended,
    } = match resolved(&store, &id, &form.staged, &table, form.row.as_deref()).await {
        Ok(resolved) => resolved,
        Err(answer) => return answer,
    };
    let kept = |outcome: String| RowKept {
        row: form.row.clone(),
        read: form.read,
        fields: Some(form.fields.clone()),
        outcome,
        clear_refused: false,
    };
    let (store_r, headers_r, agent_r, staged_r, table_r) =
        (&store, &headers, &agent, &form.staged, &table);
    let to_loop = form.to_loop;
    let redraw = move |status: StatusCode, kept: RowKept| async move {
        if to_loop {
            super::ring::row_answered(
                store_r, seams, headers_r, agent_r, status, table_r, staged_r, place, kept,
            )
            .await
        } else {
            rows_answered(
                store_r, seams, headers_r, agent_r, status, staged_r, place, kept,
            )
            .await
        }
    };
    match moved(&store, &id, &form.staged).await {
        Ok(None) => {}
        Ok(Some(said)) => return redraw(StatusCode::CONFLICT, kept(said)).await,
        Err(answer) => return answer,
    }
    let value = match judged(&declared, appended, &form.fields) {
        Ok(value) => match group_past_bound(&store, &id, &table, &row_id, &value).await {
            Ok(None) => Ok(value),
            Ok(Some(refused)) => Err(refused),
            Err(e) => return fault(e),
        },
        Err(r) => Err(r),
    };
    let value = match value {
        Ok(value) => value,
        Err(r) => {
            let said = match &r.column {
                Some(column) => {
                    format!("Refused: the column {column} {}. {NOTHING_WRITTEN}", r.why)
                }
                None => format!("Refused: {}. {NOTHING_WRITTEN}", r.why),
            };
            return redraw(StatusCode::UNPROCESSABLE_ENTITY, kept(said)).await;
        }
    };
    let step_store = store.clone();
    let (step_person, step_session) = (session.person_id.clone(), session.session_id);
    let (step_table, step_row, judged_by) = (table.clone(), row_id.clone(), form.staged.clone());
    let read = form.read;
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&step_person, Target::StateRow(&step_row), SAVE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .save_state_row(
                step_session,
                &step_person,
                &id,
                &judged_by,
                &step_table,
                &step_row,
                read,
                &value,
                &first,
            )
            .await;
        closed(&store, &first, wrote).await
    })
    .await;
    let wrote = match stepped {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        RowWrote::Done(_) if form.to_loop => {
            Redirect::to(&format!("/agents/{agent}/loop?rows={table}&row={row_id}")).into_response()
        }
        RowWrote::Done(_) => {
            Redirect::to(&back(&agent, &form.staged, place, &row_id)).into_response()
        }
        RowWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        RowWrote::NoTable => (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        other => match refused_said(&other) {
            Some((status, said)) => redraw(status, kept(said)).await,
            None => fault(anyhow::anyhow!("a row's save answered {other:?}")),
        },
    }
}

/// **Whether some named append of the version `text` names `table`**
/// (Spec 6.4): false where no version is drawn or its file does not parse
/// by the rules of its day, so no origin is prefilled, noted or warned of.
fn appended_in(text: Option<&[u8]>, table: &str) -> bool {
    text.is_some_and(|t| schema_file::parse_saved(t).is_ok_and(|file| file.appended(table)))
}

/// **A `group` route saved past the agent's 16** (Spec 6.4): where `value`
/// is a `routes` row of kind `group` and the table's other live rows hold
/// [`GROUP_ROUTES_BOUND`] such rows already, the refusal naming
/// `caller_kind`. The count is advisory: it is read outside the agent's
/// state lock, so two saves at once may both pass, and Install state, which
/// counts again before it sends, is the gate.
///
/// [`GROUP_ROUTES_BOUND`]: schema_file::fixed_rows::GROUP_ROUTES_BOUND
async fn group_past_bound(
    store: &Store,
    id: &AgentId,
    table: &str,
    row_id: &str,
    value: &RowValue,
) -> anyhow::Result<Option<RowRefused>> {
    use schema_file::fixed_rows::{GROUP_ROUTES_BOUND, GROUP_ROUTES_SAID, is_group_route};
    if table != schema_file::fixed::ROUTES {
        return Ok(None);
    }
    let saved: Map<String, Value> = serde_json::from_str(value.spelling())?;
    if !is_group_route(&saved) {
        return Ok(None);
    }
    let others = store
        .state_rows(id, table)
        .await?
        .iter()
        .filter(|r| r.row_id != row_id && r.value.is_some())
        .filter(|r| is_group_route(&object_in(r)))
        .count();
    Ok((others >= GROUP_ROUTES_BOUND).then(|| RowRefused {
        column: Some("caller_kind".to_owned()),
        why: GROUP_ROUTES_SAID.to_owned(),
    }))
}

/// **Remove a row** (`POST`) over the version read: see the module's
/// order.
pub async fn remove(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    table: String,
    row: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_identifier(&table) || !is_row_id(&row) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent, the table or the row asked for is not of its name's shape",
        )
            .into_response();
    }
    let (staged, read, to_loop) = match parse_remove_form(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateRow(&row),
        REMOVE,
    )
    .await
    {
        return answer;
    }
    let place = match resolved(&store, &id, &staged, &table, Some(&row)).await {
        Ok(resolved) => resolved.place,
        Err(answer) => return answer,
    };
    let kept = |outcome: String| RowKept {
        row: Some(row.clone()),
        read,
        fields: None,
        outcome,
        clear_refused: false,
    };
    let (store_r, headers_r, agent_r, staged_r, table_r) =
        (&store, &headers, &agent, &staged, &table);
    let redraw = move |status: StatusCode, kept: RowKept| async move {
        if to_loop {
            super::ring::row_answered(
                store_r, seams, headers_r, agent_r, status, table_r, staged_r, place, kept,
            )
            .await
        } else {
            rows_answered(
                store_r, seams, headers_r, agent_r, status, staged_r, place, kept,
            )
            .await
        }
    };
    match moved(&store, &id, &staged).await {
        Ok(None) => {}
        Ok(Some(said)) => return redraw(StatusCode::CONFLICT, kept(said)).await,
        Err(answer) => return answer,
    }
    let step_store = store.clone();
    let (step_person, step_session) = (session.person_id.clone(), session.session_id);
    let (step_table, step_row) = (table.clone(), row.clone());
    let judged_by = staged.clone();
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&step_person, Target::StateRow(&step_row), REMOVE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .remove_state_row(
                step_session,
                &step_person,
                &id,
                &judged_by,
                &step_table,
                &step_row,
                read,
                &first,
            )
            .await;
        closed(&store, &first, wrote).await
    })
    .await;
    let wrote = match stepped {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        RowWrote::Done(_) if to_loop => {
            Redirect::to(&format!("/agents/{agent}/loop?rows={table}")).into_response()
        }
        RowWrote::Done(_) => Redirect::to(&back(&agent, &staged, place, &row)).into_response(),
        RowWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        RowWrote::NoTable => (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        other => match refused_said(&other) {
            Some((status, said)) => redraw(status, kept(said)).await,
            None => fault(anyhow::anyhow!("a row's removal answered {other:?}")),
        },
    }
}

/// **Approve a row** (`POST`) of `routes`, `supervisory` or `tools`, over
/// the version read (Spec 6.4): the order of a row write, then the person's
/// `operator` role on the agent, refused 403 with one record; the head's
/// values with `approved_by` the person's `pe-` identity and `approved_at`
/// now, judged by the table, saved as the next version with the source
/// `approve` (`Store::approve_state_row`, which reads the role again). The
/// form is a removal's, `staged` and `read`, and `back=loop` where the agent
/// page posted it, answered there as a save is.
pub async fn approve(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    table: String,
    row: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_identifier(&table) || !is_row_id(&row) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent, the table or the row asked for is not of its name's shape",
        )
            .into_response();
    }
    let (staged, read, to_loop) = match parse_remove_form(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateRow(&row),
        APPROVE,
    )
    .await
    {
        return answer;
    }
    match store.roles_on(&session.person_id, &id).await {
        Ok(roles) if roles.iter().any(|r| r == "operator") => {}
        Ok(_) => {
            let principal = Principal::Person {
                person_id: &session.person_id,
                method: PersonMethod::Session,
            };
            return match store
                .audit_refusal(principal, Target::StateRow(&row), APPROVE, NOT_AN_OPERATOR)
                .await
            {
                Ok(_) => (StatusCode::FORBIDDEN, NOT_AN_OPERATOR).into_response(),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            };
        }
        Err(e) => return fault(e),
    }
    let Resolved {
        table: declared,
        place,
        ..
    } = match resolved(&store, &id, &staged, &table, Some(&row)).await {
        Ok(resolved) => resolved,
        Err(answer) => return answer,
    };
    if !schema_file::fixed_rows::approves(&table) || schema_file::fixed::shape(&table).is_none() {
        return (StatusCode::BAD_REQUEST, NO_APPROVAL_HERE).into_response();
    }
    let kept = |outcome: String| RowKept {
        row: Some(row.clone()),
        read,
        fields: None,
        outcome,
        clear_refused: false,
    };
    let (store_r, headers_r, agent_r, staged_r, table_r) =
        (&store, &headers, &agent, &staged, &table);
    let redraw = move |status: StatusCode, kept: RowKept| async move {
        if to_loop {
            super::ring::row_answered(
                store_r, seams, headers_r, agent_r, status, table_r, staged_r, place, kept,
            )
            .await
        } else {
            rows_answered(
                store_r, seams, headers_r, agent_r, status, staged_r, place, kept,
            )
            .await
        }
    };
    match moved(&store, &id, &staged).await {
        Ok(None) => {}
        Ok(Some(said)) => return redraw(StatusCode::CONFLICT, kept(said)).await,
        Err(answer) => return answer,
    }
    let head = match store.state_row_versions(&id, &row).await {
        Ok(versions) => versions.into_iter().next(),
        Err(e) => return fault(e),
    };
    let Some((value, version)) = head.and_then(|h| Some((h.value?, h.version))) else {
        return redraw(StatusCode::CONFLICT, kept(REMOVED_NOT_APPROVED.to_owned())).await;
    };
    if version != read {
        let said = refused_said(&RowWrote::Stale(version))
            .map(|(_, s)| s)
            .unwrap_or_default();
        return redraw(StatusCode::CONFLICT, kept(said)).await;
    }
    let mut object: Map<String, Value> = match serde_json::from_str(&value) {
        Ok(object) => object,
        Err(e) => return fault(anyhow::anyhow!("a stored row does not read: {e}")),
    };
    object.insert(
        schema_file::fixed_rows::APPROVED_BY.to_owned(),
        Value::String(session.person_id.clone()),
    );
    object.insert(
        schema_file::fixed_rows::APPROVED_AT.to_owned(),
        Value::String(schema_file::fixed_rows::approved_at(chrono::Utc::now())),
    );
    let judged = judge_object(&declared, &object)
        .and_then(|v| schema_file::fixed_rows::judge_values(&table, &object).map(|()| v));
    let value = match judged {
        Ok(value) => value,
        Err(r) => {
            let said = format!(
                "Not approved: {r}. Edit the row so that it fits, then approve it. {NOTHING_WRITTEN}"
            );
            return redraw(StatusCode::UNPROCESSABLE_ENTITY, kept(said)).await;
        }
    };
    let step_store = store.clone();
    let (step_person, step_session) = (session.person_id.clone(), session.session_id);
    let (step_table, step_row, judged_by) = (table.clone(), row.clone(), staged.clone());
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&step_person, Target::StateRow(&step_row), APPROVE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .approve_state_row(
                step_session,
                &step_person,
                &id,
                &judged_by,
                &step_table,
                &step_row,
                read,
                &value,
                &first,
            )
            .await;
        closed(&store, &first, wrote).await
    })
    .await;
    let wrote = match stepped {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        RowWrote::Done(_) if to_loop => {
            Redirect::to(&format!("/agents/{agent}/loop?rows={table}&row={row}")).into_response()
        }
        RowWrote::Done(_) => Redirect::to(&back(&agent, &staged, place, &row)).into_response(),
        RowWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        RowWrote::NoTable => (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        other => match refused_said(&other) {
            Some((status, said)) => redraw(status, kept(said)).await,
            None => fault(anyhow::anyhow!("a row's approval answered {other:?}")),
        },
    }
}

/// **Remove every live row of a table** (`POST`), the rows the page read:
/// the order of a row write, the grant's refusal and the first record
/// naming the agent; the table holding no live row answers 409.
pub async fn clear(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    table: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_identifier(&table) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the table asked for is not of its name's shape",
        )
            .into_response();
    }
    let (staged, read) = match parse_clear_form(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::Agent(&agent),
        CLEAR,
    )
    .await
    {
        return answer;
    }
    let place = match resolved(&store, &id, &staged, &table, None).await {
        Ok(resolved) => resolved.place,
        Err(answer) => return answer,
    };
    let kept = |outcome: String| RowKept {
        row: None,
        read: 0,
        fields: None,
        outcome,
        clear_refused: true,
    };
    let redraw = |status: StatusCode, kept: RowKept| {
        rows_answered(
            &store, seams, &headers, &agent, status, &staged, place, kept,
        )
    };
    match moved(&store, &id, &staged).await {
        Ok(None) => {}
        Ok(Some(said)) => return redraw(StatusCode::CONFLICT, kept(said)).await,
        Err(answer) => return answer,
    }
    let step_store = store.clone();
    let (step_person, step_session) = (session.person_id.clone(), session.session_id);
    let (step_agent, step_table) = (agent.clone(), table.clone());
    let judged_by = staged.clone();
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&step_person, Target::Agent(&step_agent), CLEAR)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .clear_state_table(
                step_session,
                &step_person,
                &id,
                &judged_by,
                &step_table,
                &read,
                &first,
            )
            .await;
        closed(&store, &first, wrote).await
    })
    .await;
    let wrote = match stepped {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        RowWrote::Done(_) => Redirect::to(&format!(
            "/agents/{agent}/prepare/schema?version={staged}&table={place}"
        ))
        .into_response(),
        RowWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        RowWrote::NoTable => (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        RowWrote::Unchanged => {
            redraw(
                StatusCode::CONFLICT,
                kept(format!("The table holds no live row. {NOTHING_WRITTEN}")),
            )
            .await
        }
        other => match refused_said(&other) {
            Some((status, said)) => redraw(status, kept(said)).await,
            None => fault(anyhow::anyhow!("a table's clear answered {other:?}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A table is appended only where the version drawn parses and an
    /// append names it**: no version, a file that does not parse, and a
    /// table no append names all read false. Perturbation: read a file
    /// that does not parse as appended, and the second assertion fails.
    #[test]
    fn appended_only_where_the_version_parses_and_names_it() {
        let text = crate::link::service_transcript_tests::appended();
        assert!(appended_in(Some(text.as_bytes()), "note"));
        assert!(!appended_in(Some(b"[[table]\nname = "), "note"));
        assert!(!appended_in(None, "note"));
        assert!(!appended_in(Some(text.as_bytes()), "routes"));
    }

    fn table() -> Table {
        let file = schema_file::parse(
            br#"
[[table]]
name = "node"
key = "id"
[[table.column]]
name = "label"
type = "text"
required = true
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "done"
type = "boolean"
required = false
[[table.column]]
name = "tags"
type = "json"
required = false
"#,
        )
        .unwrap();
        file.tables[0].clone()
    }

    fn typed(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// **The row form is read strictly**: each field once, no other, a new
    /// row read at 0 and a row named at 1 or more.
    #[test]
    fn the_row_form_is_read_strictly() {
        let form = parse_row_form(
            b"staged=sv-0000000000000001&row=&read=0&c_id=7&c_label=a%0D%0Ab&c_done=",
        )
        .unwrap();
        assert_eq!(
            form,
            RowForm {
                staged: "sv-0000000000000001".into(),
                row: None,
                read: 0,
                fields: typed(&[("done", ""), ("id", "7"), ("label", "a\nb")]),
                to_loop: false,
            }
        );
        let back =
            parse_row_form(b"staged=sv-0000000000000001&row=&read=0&c_id=7&back=loop").unwrap();
        assert!(back.to_loop, "the agent page's way back");
        let form =
            parse_row_form(b"staged=sv-0000000000000001&row=sr-00000000000000aa&read=3").unwrap();
        assert_eq!(form.row.as_deref(), Some("sr-00000000000000aa"));
        assert_eq!(form.read, 3);
        for refused in [
            &b"row=&read=0"[..],
            b"staged=sv-0000000000000001&read=0",
            b"staged=sv-0000000000000001&row=&read=1",
            b"staged=sv-0000000000000001&row=sr-00000000000000aa&read=0",
            b"staged=sv-0000000000000001&row=sr-1&read=1",
            b"staged=sv-0000000000000001&row=&read=0&c_id=1&c_id=2",
            b"staged=sv-0000000000000001&row=&read=0&other=1",
            b"staged=sv-0000000000000001&row=&read=0&c_Bad=1",
            b"staged=sv-0000000000000001&row=&read=0&c_id=%FF",
            b"staged=sv-0000000000000001&row=&read=0&back=schema",
            b"staged=sv-0000000000000001&row=&read=0&back=loop&back=loop",
        ] {
            assert_eq!(
                parse_row_form(refused),
                Err(NOT_THE_ROW_FORM),
                "{refused:?}"
            );
        }
        assert_eq!(
            parse_remove_form(b"staged=sv-0000000000000001&read=2&back=loop")
                .map(|(_, _, back)| back),
            Ok(true)
        );
        assert_eq!(
            parse_remove_form(b"staged=sv-0000000000000001&read=2"),
            Ok(("sv-0000000000000001".into(), 2, false))
        );
        assert!(parse_remove_form(b"staged=sv-0000000000000001&read=0").is_err());
        assert!(parse_remove_form(b"staged=sv-0000000000000001&read=2&row=x").is_err());
        assert!(parse_remove_form(b"staged=sv-0000000000000001&read=2&back=schema").is_err());
    }

    /// **The fields are read by their columns' types**, then judged by the
    /// column rules, which name the column.
    #[test]
    fn the_fields_are_judged_by_the_column_rules() {
        let row = judged(
            &table(),
            false,
            &typed(&[
                ("id", " 7 "),
                ("label", "x"),
                ("done", "true"),
                ("tags", "{ \"b\": 1, \"a\": [true] }"),
            ]),
        )
        .unwrap();
        assert_eq!(
            row.spelling(),
            r#"{"label":"x","id":7,"done":true,"tags":{"a":[true],"b":1}}"#
        );
        assert_eq!(row.key(), "7");
        let empty_is_absent = judged(
            &table(),
            false,
            &typed(&[("id", "1"), ("label", "x"), ("done", "")]),
        );
        assert_eq!(
            empty_is_absent.unwrap().spelling(),
            r#"{"label":"x","id":1}"#
        );
        for (fields, column) in [
            (typed(&[("id", "seven"), ("label", "x")]), "id"),
            (typed(&[("id", "1")]), "label"),
            (
                typed(&[("id", "1"), ("label", "x"), ("done", "yes")]),
                "done",
            ),
            (
                typed(&[("id", "1"), ("label", "x"), ("tags", "{nope")]),
                "tags",
            ),
            (
                typed(&[("id", "1"), ("label", "x"), ("other", "1")]),
                "other",
            ),
        ] {
            let r = judged(&table(), false, &fields).expect_err(column);
            assert_eq!(r.column.as_deref(), Some(column), "{r}");
        }
    }

    /// **The key column comes first** in the list and the form.
    #[test]
    fn the_key_column_comes_first() {
        let t = table();
        let names: Vec<_> = ordered(&t).iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["id", "label", "done", "tags"]);
        assert_eq!(
            cell(ColumnType::Text, Some(&Value::String("a\nb".into()))),
            "a b"
        );
        let long = Value::String("x".repeat(CELL_SHOWN + 5));
        assert_eq!(cell(ColumnType::Text, Some(&long)).len(), CELL_SHOWN + 3);
        assert_eq!(
            shown(ColumnType::Json, Some(&serde_json::json!({"a": [1]}))),
            "{\n  \"a\": [\n    1\n  ]\n}"
        );
    }

    /// **The clear form is read strictly**: the staged version and the rows
    /// read, 64 lowercase hex digits, each once and no other field.
    #[test]
    fn the_clear_form_is_read_strictly() {
        let read = "0".repeat(64);
        let body = format!("staged=sv-0000000000000001&read={read}");
        assert_eq!(
            parse_clear_form(body.as_bytes()),
            Ok(("sv-0000000000000001".to_owned(), read.clone()))
        );
        for body in [
            format!("staged=sv-0000000000000001&read={}", "A".repeat(64)),
            format!("staged=sv-0000000000000001&read={}", "0".repeat(63)),
            format!("staged=sv-0000000000000001&read={read}&read={read}"),
            format!("staged=sv-0000000000000001&read={read}&row=x"),
            format!("read={read}"),
        ] {
            assert!(parse_clear_form(body.as_bytes()).is_err(), "{body}");
        }
    }

    /// **The rows read are the rows' identities and versions**, whatever
    /// their order: a row's next version, or another row, reads otherwise.
    #[test]
    fn the_rows_read_name_each_row_and_its_version() {
        use crate::store::state_row::RowSource;
        let row = |id: &str, version: i64| StateRow {
            row_id: id.to_owned(),
            version,
            table_name: "node".into(),
            key: "1".into(),
            value: Some("{}".into()),
            sha256: None,
            bytes: None,
            version_id: "sv-0000000000000001".into(),
            source: RowSource::Typed,
            import_id: None,
            person_id: "pe-0000000000000001".into(),
            saved_at: chrono::Utc::now(),
        };
        let a = row("sr-0000000000000001", 1);
        let b = row("sr-0000000000000002", 3);
        let read = rows_read(&[a.clone(), b.clone()]);
        assert_eq!(read.len(), 64);
        assert_eq!(read, rows_read(&[b.clone(), a.clone()]));
        assert_ne!(read, rows_read(&[a.clone(), row("sr-0000000000000002", 4)]));
        assert_ne!(read, rows_read(std::slice::from_ref(&a)));
        assert_ne!(rows_read(&[]), read);
    }

    /// **Every line break is taken to LF**, a CR LF and a lone CR alike, in
    /// the row form and the import: no text value holds a CR.
    ///
    /// Perturbation (measured 2026-12-14): take CR LF alone to LF, and a
    /// lone CR stands in the field.
    #[test]
    fn every_line_break_is_taken_to_lf() {
        let form =
            parse_row_form(b"staged=sv-0000000000000001&row=&read=0&c_label=a%0Db%0D%0Ac%0Ad")
                .unwrap();
        assert_eq!(form.fields["label"], "a\nb\nc\nd");
        let imported = crate::surfaces::prepare_import::parse_import(
            b"csv=id%2Clabel%0D1%2C%22a%0Db%22%0D%0A&staged=sv-0000000000000001",
        )
        .unwrap();
        assert_eq!(imported.csv, "id,label\n1,\"a\nb\"\n");
    }

    /// **A cell is cut at 120 characters**, never at 120 bytes.
    ///
    /// Perturbation (measured 2026-12-14): cut at 120 bytes, and 61
    /// two-byte characters are cut.
    #[test]
    fn a_cell_is_cut_at_its_characters() {
        let text = |s: String| Some(Value::String(s));
        let wide = "\u{e9}".repeat(CELL_SHOWN);
        assert_eq!(cell(ColumnType::Text, text(wide.clone()).as_ref()), wide);
        let over = "\u{e9}".repeat(CELL_SHOWN + 1);
        assert_eq!(
            cell(ColumnType::Text, text(over).as_ref()),
            format!("{wide}...")
        );
        assert_eq!(
            cell(ColumnType::Text, text("a".repeat(CELL_SHOWN)).as_ref()),
            "a".repeat(CELL_SHOWN)
        );
    }
}
