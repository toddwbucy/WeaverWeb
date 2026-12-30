//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **The Prepare state page's schema** (Spec 6.4; layout B, the operator's
//! pick): `GET /agents/{agent}/prepare/schema` for every person holding a
//! grant on the agent, read as every reading page is, no grant answered
//! exactly as an unknown agent.
//!
//! - **The library** at the left: every template with its newest version's
//!   number, a version picker and Load this version, a `GET` that shows the
//!   version in both panes and changes nothing; then the loaded version's
//!   tables, its named queries and its election.
//! - **Two panes over the same version**: Structure, the selected table's
//!   columns as a form, and File, the whole `schema.toml` as written. Each
//!   saves the template's next version, based on the version shown, over
//!   the newest number the page read; a save never changes a version. A
//!   Structure save writes the whole file afresh
//!   ([`crate::schema_file::write`]), so comments and layout are kept only by
//!   a File save. A refused file names the line that fails
//!   ([`crate::schema_file::lines`]).
//! - **Stage this version** for the agent, over the staged version the page
//!   showed, and **New template** from the version loaded.
//! - **The rows pane** stands under the panes: on the version staged for
//!   the agent, with one of its tables selected, the table's live rows, a
//!   row's form and its versions ([`super::prepare_rows`]), then the
//!   table's CSV import ([`super::prepare_import`]).
//!
//! **Every write takes the admin writes' order** (Spec 2.13), as the
//! entries' do (`surfaces::prepare`): the form checked before any record
//! (400), the session, the grant (none 404 as unknown, no `seed` 403, each
//! with one refusal record), every reference resolved (unknown 404, no
//! record), the content judged (422, no record), then the first record, the
//! write and its outcome; a landed write answers 303 to the page showing
//! what it made.
//!
//! **The steps are shared** (`surfaces::schema_edit`): the forms' parsing,
//! the grant, the first record and the save, and the staging, which the
//! data cycle's left column writes through too (Spec 6.5, act c), so a
//! version saved or staged from either page is judged by one rule. This
//! module keeps the page, its routes and its words.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use serde::Deserialize;

use crate::schema_file::{self, FILE_BOUND, QUERIES_BOUND, SchemaFile, TABLES_BOUND};
use crate::store::Store;
use crate::store::audit::Target;
use crate::store::claude_conversation::TurnPage;
use crate::store::schema::{
    NEW, SchemaVersion, SchemaWrote, StageWrote, TEMPLATE_1_SCHEMA, Template as Kept,
    VersionSource, WRITE_LINE, name_fits,
};
use crate::surfaces::claude_conversation::{ClaudePanel, ConversationView, conversation_of};
use crate::surfaces::reading::{Seams, fault, not_found, readable, session_of};
pub use crate::surfaces::schema_edit::{
    ColumnForm, FileForm, Fixed, GONE, MISFITS_NAMED, NOT_GRANTED, NOT_THE_FORM, StructureForm,
    TableAt, fixed_tables, is_version_id, misfits_said, parse_file, parse_fixed, parse_new,
    parse_stage, parse_structure, table_of,
};
use crate::surfaces::schema_edit::{
    StructureView, agent_of, closed, granted, not_an_agent, ready, refused_at, rule_said,
    save_next, save_said, schema_name, searched_by, stage_asked, stage_said, structure_view,
    with_table,
};
use crate::surfaces::setup::{RailStep, agent_rail};

/// The page's address.
pub const PAGE_PATH: &str = "/agents/{agent}/prepare/schema";
/// The File pane's save.
pub const FILE_PATH: &str = "/agents/{agent}/prepare/schema/file";
/// The Structure pane's save.
pub const STRUCTURE_PATH: &str = "/agents/{agent}/prepare/schema/structure";
/// Stage this version.
pub const STAGE_PATH: &str = "/agents/{agent}/prepare/schema/stage";
/// New template.
pub const NEW_PATH: &str = "/agents/{agent}/prepare/schema/new";
/// Add the fixed tables: `routes`, or the eight vocabulary tables.
pub const FIXED_PATH: &str = "/agents/{agent}/prepare/schema/fixed";
/// **Beside the Add buttons**: what they write, and what a lay needs.
pub const FIXED_SAID: &str = "Every laid schema declares routes, and the eight vocabulary tables come together or not at all. Adding them saves the next version, written whole like a Structure save, each table in the one shape every agent holds.";

/// Under both panes: what a save does.
pub const SAVE_SAID: &str =
    "Saving never changes the version shown; it makes the next one, based on it.";
/// Under the Structure pane: what a Structure save does not keep.
pub const STRUCTURE_KEEPS: &str = "A Structure save writes the whole file afresh, without the file's comments or layout; save from File to keep them.";
/// **The rows pane's empty state**: where its rows are read and edited.
/// (The name is the step's that first drew the pane, kept for its readers.)
pub const ROWS_LATER: &str = "A table's rows are read and edited on the version staged for this agent, with one of its tables selected.";
/// Clone another agent's state, not offered yet.
pub const CLONE_LATER: &str = "Cloning another agent's state comes in a later step.";
/// No version is staged for the agent.
pub const NONE_STAGED: &str = "No schema staged";
/// What an observer reads beside the forms.
pub const OBSERVER_SAID: &str = "A person whose grant on this agent carries seed saves versions, makes templates and stages a version.";
/// The library holds no template (never after the migration).
pub const NO_TEMPLATE: &str = "The library holds no template.";
/// A file whose queries the page cannot prove, where the build carries no
/// engine.
pub const NOT_PROVED_HERE: &str = "not proved: this build carries no engine";

/// The page's routes, merged into the reading surface's.
pub fn routes(seams: Seams) -> Router<Store> {
    let (page_seams, file_seams, structure_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (stage_seams, new_seams, fixed_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (lay_seams, install_seams) = (seams.clone(), seams);
    Router::new()
        .route(
            PAGE_PATH,
            axum::routing::get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(query): Query<PageQuery>| {
                    let seams = page_seams.clone();
                    async move { page(store, &seams, headers, agent, query).await }
                },
            ),
        )
        .route(
            FILE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = file_seams.clone();
                    async move { save_file(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            STRUCTURE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = structure_seams.clone();
                    async move { save_structure(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            STAGE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = stage_seams.clone();
                    async move { stage(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::prepare_move::LAY_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = lay_seams.clone();
                    async move { super::prepare_move::lay(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::prepare_move::INSTALL_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = install_seams.clone();
                    async move {
                        super::prepare_move::install(store, &seams, headers, agent, body).await
                    }
                },
            ),
        )
        .route(
            FIXED_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = fixed_seams.clone();
                    async move { save_fixed(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            NEW_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = new_seams.clone();
                    async move { new_template(store, &seams, headers, agent, body).await }
                },
            ),
        )
}

// ---------------------------------------------------------------- views

/// **The page's query**: `version`, the version loaded, `table`, the
/// table selected (its number, or `new`), `row`, the row of the rows pane
/// selected (`sr-`), and `move`, `open` where the Move pane is read whole.
#[derive(Deserialize, Default, Debug, Clone)]
pub struct PageQuery {
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub row: Option<String>,
    #[serde(default, rename = "move")]
    pub open_move: Option<String>,
}

/// Which pane a write's outcome is said in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Pane {
    #[default]
    Top,
    File,
    Structure,
    Stage,
    New,
    Rows,
    Move,
}

/// **What a refused write answers on the page**: the sentence, its pane,
/// and what was typed, kept in its form.
#[derive(Default)]
struct Said {
    outcome: Option<String>,
    pane: Pane,
    text: Option<String>,
    structure: Option<StructureForm>,
    name: Option<String>,
    /// **The newest number a refused save read**, carried into the redrawn
    /// forms, so a second press meets the same check and only a fresh read
    /// of the page moves it forward (the system prompt box's rule).
    read: Option<i64>,
    /// **The staging a refused stage read** (empty for none), carried the
    /// same way.
    staged_read: Option<String>,
    /// **What a refused row write typed and read**, carried the same way
    /// into the rows pane.
    rows: Option<super::prepare_rows::RowKept>,
}

/// One version in a template's picker.
struct VersionOption {
    version_id: String,
    version: i64,
    selected: bool,
}

/// One template in the library.
struct LibraryRow {
    name: String,
    newest: i64,
    loaded: bool,
    versions: Vec<VersionOption>,
}

/// A table in the left column's list.
struct TableLink {
    href: String,
    name: String,
    columns: usize,
    /// Its search index, said, where it carries one.
    search: Option<String>,
    /// What a running agent may do to it, said.
    access: &'static str,
    selected: bool,
}

/// A named query in the left column's list, with its proof.
struct QueryRow {
    name: String,
    about: String,
    parameters: String,
    /// Whether the answer is put into STE before a lookup reads it.
    translates: bool,
    refused: Option<String>,
}

/// One named append, as the loaded version's list shows it.
struct AppendRow {
    name: String,
    about: String,
    table: String,
    /// Each bound column and its input, in the file's order.
    binding: String,
}

/// **Whether a file's queries prove**, in words, and whether all do.
struct Proof {
    all: bool,
    said: String,
    proved: usize,
    total: usize,
}

/// **The version loaded**, as both panes show it.
struct Loaded {
    version_id: String,
    schema_name: String,
    version: i64,
    /// The newest number the save forms carry: the one a refused save read,
    /// else the newest the page reads now.
    read: i64,
    based_on: Option<String>,
    text: String,
    tables: Vec<TableLink>,
    new_table_href: String,
    new_selected: bool,
    queries: Vec<QueryRow>,
    appends: Vec<AppendRow>,
    /// Whether the lay's own reading of a query can refuse what proves:
    /// where some table takes a running agent's rows, or is hidden.
    read_first: bool,
    /// Each prepared write: its name, its `about` and what it does, said.
    writes: Vec<(String, String, String)>,
    /// Each trace filter rule: its name, its about and what it does, said.
    rules: Vec<(String, String, String)>,
    election: Option<String>,
    structure: StructureView,
    proof: Proof,
    tables_said: String,
    file_said: String,
    /// Whether the version declares no `routes`, so Add routes is offered.
    adds_routes: bool,
    /// Whether the version declares none of the eight vocabulary tables,
    /// so Add the vocabulary tables is offered.
    adds_vocabulary: bool,
}

/// **The staged pill**: the template's name and version, what it is based
/// on, and its proof.
struct StagedPill {
    said: String,
    proof: Proof,
}

#[derive(Template)]
#[template(path = "prepare_schema_page.html")]
struct Page {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    label: String,
    roles: String,
    steps: Vec<RailStep>,
    claude: ClaudePanel,
    may_write: bool,
    observer_said: &'static str,
    library: Vec<LibraryRow>,
    no_template: &'static str,
    clone_later: &'static str,
    staged: Option<StagedPill>,
    none_staged: &'static str,
    /// The staged version's identity, for the Stage form's `read`.
    staged_read: String,
    /// Whether the version loaded is the one staged.
    loaded_staged: bool,
    loaded: Option<Loaded>,
    outcome: Option<String>,
    pane: &'static str,
    new_name: String,
    save_said: &'static str,
    structure_keeps: &'static str,
    fixed_said: &'static str,
    rows_later: &'static str,
    /// **The rows pane**: on the staged version with one of its tables
    /// selected (or a refused row write's redraw), the table's live rows,
    /// the row form where the person may write, and the selected row's
    /// versions.
    rows: Option<super::prepare_rows::RowsView>,
    /// The selected table's CSV import form: only for a person who may
    /// write, with the staged version loaded and one of its tables selected,
    /// since an import is judged by the staged version's table.
    import: Option<super::prepare_import::ImportForm>,
    types: [&'static str; 4],
    queries_bound: usize,
    /// **What the lay and the first load judge of a query** (Spec 7.9).
    query_forms: &'static str,
    /// **The Move pane** (Spec 7.9): Lay schema and Install state, each
    /// with its first failing reason.
    moving: super::prepare_move::MoveView,
}

/// The page's HTML at its status, never kept by a cache.
fn finished(status: StatusCode, html: Result<String, askama::Error>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The page's address**, showing `version` with `table` selected.
fn page_href(agent: &str, version: &str, table: Option<TableAt>) -> String {
    match table {
        Some(t) => format!(
            "/agents/{agent}/prepare/schema?version={version}&table={}",
            t.word()
        ),
        None => format!("/agents/{agent}/prepare/schema?version={version}"),
    }
}

/// **A file's queries proved** ([`crate::schema_file::prove`]), in words.
#[cfg(feature = "schema")]
fn proof_of(file: &SchemaFile) -> (Proof, Vec<Option<String>>) {
    let total = file.queries.len();
    match schema_file::prove::prove(file) {
        Ok(verdicts) => {
            let failing: Vec<&str> = verdicts
                .iter()
                .filter(|v| v.refused.is_some())
                .map(|v| v.name.as_str())
                .collect();
            let proved = total - failing.len();
            let said = if total == 0 {
                "no named query".to_owned()
            } else if failing.is_empty() {
                format!("all {total} queries proved")
            } else {
                format!("refused: {}", failing.join(", "))
            };
            (
                Proof {
                    all: failing.is_empty(),
                    said,
                    proved,
                    total,
                },
                verdicts.into_iter().map(|v| v.refused).collect(),
            )
        }
        Err(e) => (
            Proof {
                all: false,
                said: format!("not proved: {e}"),
                proved: 0,
                total,
            },
            vec![None; total],
        ),
    }
}

#[cfg(not(feature = "schema"))]
fn proof_of(file: &SchemaFile) -> (Proof, Vec<Option<String>>) {
    let total = file.queries.len();
    (
        Proof {
            all: false,
            said: NOT_PROVED_HERE.to_owned(),
            proved: 0,
            total,
        },
        vec![None; total],
    )
}

/// The election in words, as the left column names it.
fn election_said(file: &SchemaFile) -> Option<String> {
    let election = file.election.as_ref()?;
    let mut said = if election.all_kinds {
        "every kind with its envelope".to_owned()
    } else {
        "only the kinds named".to_owned()
    };
    for key in &election.keys {
        let paths = if key.paths.is_empty() {
            "its presence".to_owned()
        } else {
            key.paths.join(", ")
        };
        said.push_str(&format!("; {}: {paths}", key.kind));
    }
    Some(said)
}

/// **The version loaded**: its parts, its proof and its two panes, `said`
/// keeping what a refused save typed.
async fn loaded_view(
    store: &Store,
    agent: &str,
    version: SchemaVersion,
    templates: &[Kept],
    table: Option<TableAt>,
    said: &Said,
) -> anyhow::Result<Loaded> {
    let template = templates.iter().find(|t| t.schema_id == version.schema_id);
    let schema_name = template.map_or_else(|| version.schema_id.clone(), |t| t.name.clone());
    let newest = template.map_or(version.version, |t| t.newest);
    // A version parsed when it was saved, under the rules of its day; one a
    // later rule refuses (a table named `turn`, one of the fixed tables in
    // another shape) shows its bytes and no structure, and stays to be read
    // or discarded.
    let parsed = schema_file::parse_saved(version.text.as_bytes());
    let read_whole = parsed.is_ok();
    let file = parsed.unwrap_or(SchemaFile {
        about: None,
        tables: Vec::new(),
        election: None,
        queries: Vec::new(),
        appends: Vec::new(),
        writes: Vec::new(),
        rules: Vec::new(),
    });
    let adds_routes = read_whole && !fixed_tables(&file, Fixed::Routes).is_empty();
    let adds_vocabulary = read_whole && !fixed_tables(&file, Fixed::Vocabulary).is_empty();
    let selected = match (said.structure.as_ref(), table) {
        (Some(form), _) => form.table,
        (None, Some(t)) => t,
        (None, None) if file.tables.is_empty() => TableAt::New,
        (None, None) => TableAt::Index(0),
    };
    let (proof, verdicts) = proof_of(&file);
    let queries = file
        .queries
        .iter()
        .zip(verdicts)
        .map(|(q, refused)| QueryRow {
            name: q.name.clone(),
            about: q.about.clone().unwrap_or_default(),
            parameters: q
                .parameters
                .iter()
                .map(|p| format!(":{} {}", p.name, p.parameter_type.as_str()))
                .collect::<Vec<_>>()
                .join(", "),
            translates: q.translate_returns,
            refused,
        })
        .collect();
    let appends = file
        .appends
        .iter()
        .map(|a| AppendRow {
            name: a.name.clone(),
            about: a.about.clone().unwrap_or_default(),
            table: a.table.clone(),
            binding: a
                .binding
                .iter()
                .map(|b| format!("{} from {}", b.column, b.input.as_str()))
                .collect::<Vec<_>>()
                .join(", "),
        })
        .collect();
    let writes = file
        .writes
        .iter()
        .map(|w| {
            (
                w.name.clone(),
                w.about.clone().unwrap_or_default(),
                w.said(),
            )
        })
        .collect();
    let rules = file
        .rules
        .iter()
        .map(|r| {
            (
                r.name.clone(),
                r.about.clone().unwrap_or_default(),
                rule_said(r),
            )
        })
        .collect();
    let tables = file
        .tables
        .iter()
        .enumerate()
        .map(|(n, t)| TableLink {
            href: page_href(agent, &version.version_id, Some(TableAt::Index(n))),
            name: t.name.clone(),
            columns: t.columns.len(),
            search: searched_by(t),
            access: file.access(&t.name).said(),
            selected: selected == TableAt::Index(n),
        })
        .collect();
    let based_on = match &version.based_on {
        Some(id) => store.schema_version(id).await?.map(|b| {
            match templates.iter().find(|t| t.schema_id == b.schema_id) {
                Some(t) if t.schema_id != version.schema_id => {
                    format!("based on {} v{}", t.name, b.version)
                }
                _ => format!("based on v{}", b.version),
            }
        }),
        None => None,
    };
    let structure = structure_view(&file, selected, said.structure.as_ref());
    let bytes = version.text.len();
    Ok(Loaded {
        new_table_href: page_href(agent, &version.version_id, Some(TableAt::New)),
        new_selected: selected == TableAt::New,
        schema_name,
        version: version.version,
        read: said
            .read
            .or(said.structure.as_ref().map(|f| f.read))
            .unwrap_or(newest),
        based_on,
        text: said.text.clone().unwrap_or_else(|| version.text.clone()),
        tables_said: format!("Tables: {} of {TABLES_BOUND}", file.tables.len()),
        file_said: format!(
            "File: {bytes} bytes of {FILE_BOUND} ({} KiB)",
            FILE_BOUND / 1024
        ),
        adds_routes,
        adds_vocabulary,
        tables,
        queries,
        appends,
        read_first: file
            .tables
            .iter()
            .any(|t| file.takes_rows(&t.name) || !file.access(&t.name).reads()),
        writes,
        rules,
        election: election_said(&file),
        structure,
        proof,
        version_id: version.version_id,
    })
}

/// **The page read** (`GET`): the version named by `version`, else the one
/// staged, else template 1's newest; loading changes nothing.
pub async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: PageQuery,
) -> Response {
    answered(
        &store,
        seams,
        &headers,
        &agent,
        StatusCode::OK,
        query,
        Said::default(),
    )
    .await
}

/// **The page for a reader** at `status`, with `said`: a person without a
/// grant meets the unknown agent, a version not of its shape 400 and an
/// unknown one 404, and nothing is recorded.
async fn answered(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    query: PageQuery,
    said: Said,
) -> Response {
    let (session, id, roles) = match readable(store, &seams.policy, headers, agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    if query.version.as_deref().is_some_and(|v| !is_version_id(v)) {
        return (
            StatusCode::BAD_REQUEST,
            "the version asked for is not of its identity's shape",
        )
            .into_response();
    }
    if query
        .row
        .as_deref()
        .is_some_and(|r| !super::prepare_rows::is_row_id(r))
    {
        return (
            StatusCode::BAD_REQUEST,
            "the row asked for is not of its identity's shape",
        )
            .into_response();
    }
    let table = match query.table.as_deref() {
        None => None,
        Some(raw) => match TableAt::of(raw) {
            Some(t) => Some(t),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    "the table asked for is not a table",
                )
                    .into_response();
            }
        },
    };
    let read = async {
        let row = store.agent(&id).await?;
        let granted = store.verbs_on(&session.person_id, &id).await?;
        let templates = store.schema_templates().await?;
        let staged = store.staged_schema(&id).await?;
        let version = match query.version.as_deref() {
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
        Ok::<_, anyhow::Error>((row, granted, templates, staged, version))
    };
    let (row, granted, templates, staged, version) = match read.await {
        Ok((Some(row), granted, templates, staged, version)) => {
            (row, granted, templates, staged, version)
        }
        Ok((None, ..)) => return not_found(),
        Err(e) => return fault(e),
    };
    if query.version.is_some() && version.is_none() {
        return (StatusCode::NOT_FOUND, "no such schema version").into_response();
    }
    let may_write = granted.contains(WRITE_LINE);
    let read = async {
        let mut library = Vec::with_capacity(templates.len());
        for t in &templates {
            let versions = store.schema_versions(&t.schema_id).await?;
            library.push(LibraryRow {
                name: t.name.clone(),
                newest: t.newest,
                loaded: version.as_ref().is_some_and(|v| v.schema_id == t.schema_id),
                versions: versions
                    .iter()
                    .map(|v| VersionOption {
                        version_id: v.version_id.clone(),
                        version: v.version,
                        selected: version
                            .as_ref()
                            .is_some_and(|l| l.version_id == v.version_id),
                    })
                    .collect(),
            });
        }
        let staged_pill = match &staged {
            Some(s) => {
                let based = match &s.version.based_on {
                    Some(b) => store
                        .schema_version(b)
                        .await?
                        .map(|b| format!(", based on v{}", b.version))
                        .unwrap_or_default(),
                    None => String::new(),
                };
                let proof = match schema_file::parse_saved(s.version.text.as_bytes()) {
                    Ok(file) => proof_of(&file).0,
                    Err(r) => Proof {
                        all: false,
                        said: r.to_string(),
                        proved: 0,
                        total: 0,
                    },
                };
                Some(StagedPill {
                    said: format!("Staged: {} v{}{based}", s.schema_name, s.version.version),
                    proof,
                })
            }
            None => None,
        };
        let loaded = match version.clone() {
            Some(v) => Some(loaded_view(store, agent, v, &templates, table, &said).await?),
            None => None,
        };
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::of(store, &session.person_id).await?;
        let setup = if admin {
            store.setup_of_agent(id.as_str()).await?
        } else {
            None
        };
        let conversation = if seams.cfg.claude_code {
            conversation_of(
                store,
                &session.person_id,
                &id,
                agent,
                admin,
                TurnPage::Prepare,
            )
            .await?
            .unwrap_or_default()
        } else {
            ConversationView::default()
        };
        Ok::<_, anyhow::Error>((
            library,
            staged_pill,
            loaded,
            admin,
            chrome,
            setup,
            conversation,
        ))
    };
    let (library, staged_pill, loaded, admin, chrome, setup, conversation) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let staged_read = said.staged_read.clone().unwrap_or_else(|| {
        staged
            .as_ref()
            .map(|s| s.version.version_id.clone())
            .unwrap_or_default()
    });
    let loaded_staged =
        matches!((&staged, &loaded), (Some(s), Some(l)) if s.version.version_id == l.version_id);
    let moving = match super::prepare_move::move_view(
        store,
        &seams.asker,
        &session.person_id,
        &id,
        seams.cfg.install_state,
        said.pane == Pane::Move || query.open_move.as_deref() == Some("open"),
        (said.pane == Pane::Move)
            .then(|| said.outcome.clone())
            .flatten(),
    )
    .await
    {
        Ok(view) => view,
        Err(e) => return fault(e),
    };
    // **The rows pane and the import**, on the staged version with one of
    // its tables selected; the rows pane also where a refused row write
    // redraws the version it posted, so its fields stand and a second press
    // meets the same check. The import only for a person who may write, on
    // the staged version alone.
    let place = loaded
        .as_ref()
        .and_then(|l| l.tables.iter().position(|t| t.selected));
    let (rows, import) = match (&loaded, &version, place) {
        (Some(l), Some(v), Some(place)) if loaded_staged || said.rows.is_some() => {
            let read = async {
                let file = schema_file::parse_saved(v.text.as_bytes())
                    .map_err(|r| anyhow::anyhow!("a saved version does not parse: {r}"))?;
                let table = file
                    .tables
                    .get(place)
                    .ok_or_else(|| anyhow::anyhow!("the table selected is not the version's"))?;
                let live = store.state_rows(&id, &table.name).await?;
                let selected = said
                    .rows
                    .as_ref()
                    .and_then(|k| k.row.clone())
                    .or(query.row.clone());
                let view = super::prepare_rows::RowsView::read(
                    store,
                    agent,
                    &id,
                    &session.person_id,
                    &l.version_id,
                    place,
                    table,
                    &live,
                    selected.as_deref(),
                    may_write,
                    loaded_staged,
                    said.rows.as_ref(),
                )
                .await?;
                let import = (may_write && loaded_staged).then(|| {
                    super::prepare_import::ImportForm::of(agent, &table.name, &l.version_id, &live)
                });
                Ok::<_, anyhow::Error>((view, import))
            };
            match read.await {
                Ok((Some(view), import)) => (Some(view), import),
                Ok((None, _)) => {
                    return (StatusCode::NOT_FOUND, super::prepare_rows::NO_SUCH_ROW)
                        .into_response();
                }
                Err(e) => return fault(e),
            }
        }
        _ => (None, None),
    };
    finished(
        status,
        Page {
            here: "agents",
            who: session.name.clone(),
            admin,
            chrome,
            agent_id: agent.to_owned(),
            name: row.name.clone(),
            label: format!("{}/{}", row.r#box, row.name),
            roles: roles.join(", "),
            steps: setup.as_ref().map(agent_rail).unwrap_or_default(),
            claude: ClaudePanel::of(
                agent,
                super::prepare::CLAUDE_RULES,
                super::claude_conversation::STRIP_OFF,
                seams.cfg.claude_code,
                admin,
                None,
                conversation,
                TurnPage::Prepare,
            )
            .held_by_hooks(super::claude_conversation::hooks_hold(store, agent).await),
            may_write,
            observer_said: OBSERVER_SAID,
            library,
            no_template: NO_TEMPLATE,
            clone_later: CLONE_LATER,
            staged: staged_pill,
            none_staged: NONE_STAGED,
            staged_read,
            loaded_staged,
            loaded,
            outcome: said.outcome,
            pane: match said.pane {
                Pane::Top => "top",
                Pane::File => "file",
                Pane::Structure => "structure",
                Pane::Stage => "stage",
                Pane::New => "new",
                Pane::Rows => "rows",
                Pane::Move => "move",
            },
            new_name: said.name.unwrap_or_default(),
            save_said: SAVE_SAID,
            structure_keeps: STRUCTURE_KEEPS,
            fixed_said: FIXED_SAID,
            rows_later: ROWS_LATER,
            rows,
            import,
            types: ["text", "integer", "boolean", "json"],
            queries_bound: QUERIES_BOUND,
            query_forms: super::tables_refused::QUERY_FORMS,
            moving,
        }
        .render(),
    )
}

/// **The page redrawn for a refused row write** (`surfaces::prepare_rows`)
/// at `status`: the version `staged` the write posted, the table at
/// `place` and the row it named selected, its fields as typed and the
/// version it read kept in the rows pane's form.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn rows_answered(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    staged: &str,
    place: usize,
    kept: super::prepare_rows::RowKept,
) -> Response {
    let query = PageQuery {
        version: Some(staged.to_owned()),
        table: Some(TableAt::Index(place).word()),
        row: kept.row.clone(),
        open_move: None,
    };
    let said = Said {
        pane: Pane::Rows,
        rows: Some(kept),
        ..Said::default()
    };
    answered(store, seams, headers, agent, status, query, said).await
}

/// **The page redrawn with a move's outcome** (`surfaces::prepare_move`)
/// at `status`, said in the Move pane.
pub(crate) async fn move_answered(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    outcome: String,
) -> Response {
    let said = Said {
        outcome: Some(outcome),
        pane: Pane::Move,
        ..Said::default()
    };
    answered(
        store,
        seams,
        headers,
        agent,
        status,
        PageQuery::default(),
        said,
    )
    .await
}

// ---------------------------------------------------------------- writes

/// **Save the next version from the whole file** (`POST`): the form (400),
/// the session, the grant ([`crate::store::schema::SAVE`], target the new version), the version
/// shown resolved (unknown 404), the text judged by the parse (422 naming
/// the line, kept in the pane), then the first record and the save over
/// the newest number the page read (stale 409, unchanged 409); landed, 303
/// to the page showing the new version.
pub async fn save_file(
    store: Store,
    seams: &Seams,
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
    let query = PageQuery {
        version: Some(form.version.clone()),
        table: None,
        row: None,
        open_move: None,
    };
    let read = form.read;
    let kept = |outcome: String, text: String| Said {
        outcome: Some(outcome),
        pane: Pane::File,
        text: Some(text),
        read: Some(read),
        ..Said::default()
    };
    let ready = match ready(&store, seams, &headers, id, &form.version).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    if let Err(r) = schema_file::parse(form.text.as_bytes()) {
        let said = kept(refused_at(&form.text, &r), form.text);
        return answered(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::UNPROCESSABLE_ENTITY,
            query,
            said,
        )
        .await;
    }
    let name = schema_name(&store, &ready.shown.schema_id).await;
    let wrote = match save_next(
        &store,
        seams,
        &ready,
        &form.text,
        VersionSource::File,
        form.read,
    )
    .await
    {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    let version_id = ready.version_id;
    match wrote {
        SchemaWrote::Done(_) => Redirect::to(&page_href(&agent, &version_id, None)).into_response(),
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        SchemaWrote::Refused(r) => {
            let said = kept(refused_at(&form.text, &r), form.text);
            answered(
                &store,
                seams,
                &headers,
                &agent,
                StatusCode::UNPROCESSABLE_ENTITY,
                query,
                said,
            )
            .await
        }
        other => {
            let (status, outcome) = save_said(&other, &version_id, &name);
            answered(
                &store,
                seams,
                &headers,
                &agent,
                status,
                query,
                kept(outcome, form.text),
            )
            .await
        }
    }
}

/// **Save the next version from the Structure form** (`POST`): the form
/// (400), the session, the grant ([`crate::store::schema::SAVE`]), the version shown resolved
/// (unknown 404) and the table it names (400), the file made from the
/// version shown with the table edited ([`crate::schema_file::write`]) and
/// judged (422, the form kept as typed), then the first record and the
/// save; landed, 303 to the page showing the new version at its table.
pub async fn save_structure(
    store: Store,
    seams: &Seams,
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
    let query = PageQuery {
        version: Some(form.version.clone()),
        table: Some(form.table.word()),
        row: None,
        open_move: None,
    };
    let ready = match ready(&store, seams, &headers, id, &form.version).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    let (at, text) = match with_table(&ready.shown, form.table, edited) {
        Ok(made) => made,
        Err(answer) => return *answer,
    };
    let kept = |outcome: String, form: StructureForm| Said {
        outcome: Some(outcome),
        pane: Pane::Structure,
        structure: Some(form),
        ..Said::default()
    };
    if let Err(r) = schema_file::parse(text.as_bytes()) {
        let said = kept(format!("Refused: {r}."), form);
        return answered(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::UNPROCESSABLE_ENTITY,
            query,
            said,
        )
        .await;
    }
    let name = schema_name(&store, &ready.shown.schema_id).await;
    let wrote = match save_next(&store, seams, &ready, &text, VersionSource::Form, form.read).await
    {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    let version_id = ready.version_id;
    match wrote {
        SchemaWrote::Done(_) => {
            Redirect::to(&page_href(&agent, &version_id, Some(TableAt::Index(at)))).into_response()
        }
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        other => {
            let (status, outcome) = save_said(&other, &version_id, &name);
            answered(
                &store,
                seams,
                &headers,
                &agent,
                status,
                query,
                kept(outcome, form),
            )
            .await
        }
    }
}

/// **Add the fixed tables** (`POST`): the form (400), the session, the
/// grant ([`crate::store::schema::SAVE`], target the new version), the version shown resolved
/// (unknown 404), then `routes` or the eight vocabulary tables not yet
/// declared appended in their fixed shapes and the whole file written
/// afresh, as a Structure save writes it; none to add, or a file today's
/// rules refuse (past 32 tables, or a version saved before them), 422 with
/// no record; then the first record and the save over the newest read
/// (moved 409); saved, 303 to the new version at the first table added.
pub async fn save_fixed(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let Some(id) = agent_of(&agent) else {
        return not_an_agent();
    };
    let (shown_id, read, which) = match parse_fixed(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let query = PageQuery {
        version: Some(shown_id.clone()),
        table: None,
        row: None,
        open_move: None,
    };
    let ready = match ready(&store, seams, &headers, id, &shown_id).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    let shown = &ready.shown;
    let refused = |outcome: String| Said {
        outcome: Some(outcome),
        pane: Pane::Structure,
        read: Some(read),
        ..Said::default()
    };
    let Ok(mut file) = schema_file::parse_saved(shown.text.as_bytes()) else {
        return fault(anyhow::anyhow!(
            "a saved schema version does not parse: {}",
            shown.version_id
        ));
    };
    let adding = fixed_tables(&file, which);
    if adding.is_empty() {
        let said = refused(match which {
            Fixed::Routes => "This version declares routes already.".to_owned(),
            Fixed::Vocabulary => {
                "This version declares the eight vocabulary tables already.".to_owned()
            }
        });
        return answered(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::UNPROCESSABLE_ENTITY,
            query,
            said,
        )
        .await;
    }
    let at = file.tables.len();
    file.tables.extend(adding);
    let text = schema_file::write::write(&file);
    if let Err(r) = schema_file::parse(text.as_bytes()) {
        let said = refused(format!("Refused: {r}."));
        return answered(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::UNPROCESSABLE_ENTITY,
            query,
            said,
        )
        .await;
    }
    let name = schema_name(&store, &shown.schema_id).await;
    let wrote = match save_next(&store, seams, &ready, &text, VersionSource::Form, read).await {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    let version_id = ready.version_id;
    match wrote {
        SchemaWrote::Done(_) => {
            Redirect::to(&page_href(&agent, &version_id, Some(TableAt::Index(at)))).into_response()
        }
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        other => {
            let (status, outcome) = save_said(&other, &version_id, &name);
            answered(
                &store,
                seams,
                &headers,
                &agent,
                status,
                query,
                refused(outcome),
            )
            .await
        }
    }
}

/// **Stage a version for the agent** (`POST`): the form (400), the
/// session, the grant ([`crate::store::schema::STAGE`], target the agent), the version resolved
/// (unknown 404), then the first record and the staging over the staged
/// version the page showed (moved 409, the one staged already 409, another
/// version once a lay is answered 409); staged, 303 to the page showing it.
pub async fn stage(
    store: Store,
    seams: &Seams,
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
    let staged_read_posted = read.clone().unwrap_or_default();
    let wrote = match stage_asked(&store, seams, &headers, &id, &version, read.as_deref()).await {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    let query = PageQuery {
        version: Some(version.clone()),
        table: None,
        row: None,
        open_move: None,
    };
    let (status, outcome) = match wrote {
        StageWrote::Done(_) => {
            return Redirect::to(&page_href(&agent, &version, None)).into_response();
        }
        StageWrote::AuthorityGone => return (StatusCode::FORBIDDEN, GONE).into_response(),
        StageWrote::Unknown => return not_found(),
        other => match stage_said(&store, &id, &other).await {
            Some(said) => said,
            None => return not_found(),
        },
    };
    let said = Said {
        outcome: Some(outcome),
        pane: Pane::Stage,
        staged_read: Some(staged_read_posted),
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, query, said).await
}

/// **Make a template from the version loaded** (`POST`): the form (400),
/// the session, the grant ([`NEW`], target the new template), the version
/// resolved (unknown 404), the name judged (422, kept), then the first
/// record and the template, its version 1 the version's bytes (name taken
/// 409); made, 303 to the page showing its version 1.
pub async fn new_template(
    store: Store,
    seams: &Seams,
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
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let (schema_id, version_id) = match (store.mint_key("sc").await, store.mint_key("sv").await) {
        (Ok(s), Ok(v)) => (s, v),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::Schema(&schema_id),
        NEW,
    )
    .await
    {
        return answer;
    }
    let source = match store.schema_version(&from).await {
        Ok(Some(source)) => source,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let query = PageQuery {
        version: Some(from.clone()),
        table: None,
        row: None,
        open_move: None,
    };
    let kept = |outcome: String, name: String| Said {
        outcome: Some(outcome),
        pane: Pane::New,
        name: Some(name),
        ..Said::default()
    };
    if !name_fits(&name) {
        let (status, outcome) = save_said(&SchemaWrote::BadName, "", "");
        let said = kept(outcome, name);
        return answered(&store, seams, &headers, &agent, status, query, said).await;
    }
    let step_store = store.clone();
    let (step_schema, step_version, step_name) =
        (schema_id.clone(), version_id.clone(), name.clone());
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&session.person_id, Target::Schema(&step_schema), NEW)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .new_schema(
                session.session_id,
                &session.person_id,
                &id,
                &step_schema,
                &step_name,
                &step_version,
                &source.text,
                VersionSource::File,
                Some(&source.version_id),
                &first,
            )
            .await;
        closed(&store, &first, wrote, |w| matches!(w, SchemaWrote::Done(_))).await
    })
    .await;
    let wrote = match stepped {
        Ok(wrote) => wrote,
        Err(answer) => return answer,
    };
    match wrote {
        SchemaWrote::Done(_) => Redirect::to(&page_href(&agent, &version_id, None)).into_response(),
        SchemaWrote::AuthorityGone => (StatusCode::FORBIDDEN, GONE).into_response(),
        SchemaWrote::Unknown => not_found(),
        other => {
            let (status, outcome) = save_said(&other, &version_id, &name);
            answered(
                &store,
                seams,
                &headers,
                &agent,
                status,
                query,
                kept(outcome, name),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
