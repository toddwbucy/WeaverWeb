//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **The Prepare state page's rows and install** (Spec 6.4): `GET
//! /agents/{agent}/prepare/schema` for every person holding a grant on the
//! agent, read as every reading page is, no grant answered exactly as an
//! unknown agent. A schema is not edited here: that is the data cycle's
//! column (`surfaces::cycle_schema`, Spec 6.5 act c), which the page links
//! on the version it shows.
//!
//! - **The version shown** is the one `version` names, else the one staged
//!   for the agent, else template 1's newest; its tables stand as links.
//! - **The rows pane**: on the version staged for the agent, with one of
//!   its tables selected, the table's live rows, a row's form and its
//!   versions ([`super::prepare_rows`]), then the table's CSV import
//!   ([`super::prepare_import`]).
//! - **The Move pane**: Lay schema and Install state
//!   ([`super::prepare_move`]).
//!
//! The writes of the rows, the import and the move take the admin writes'
//! order (Spec 2.13), each in its own module.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use serde::Deserialize;

use crate::schema_file::{self, SchemaFile};
use crate::store::Store;
use crate::store::claude_conversation::TurnPage;
use crate::store::schema::{SchemaVersion, TEMPLATE_1_SCHEMA, Template as Kept, WRITE_LINE};
use crate::surfaces::claude_conversation::{ClaudePanel, ConversationView, conversation_of};
use crate::surfaces::cycle_schema::{Item, column_href};
use crate::surfaces::reading::{Seams, fault, not_found, readable};
#[cfg(not(feature = "schema"))]
use crate::surfaces::schema_edit::NOT_PROVED_HERE;
use crate::surfaces::schema_edit::{TableAt, is_version_id, searched_by};
use crate::surfaces::setup::{RailStep, agent_rail};

/// The page's address.
pub const PAGE_PATH: &str = "/agents/{agent}/prepare/schema";
/// **The rows pane's empty state**: where its rows are read and edited.
/// (The name is the step's that first drew the pane, kept for its readers.)
pub const ROWS_LATER: &str = "A table's rows are read and edited on the version staged for this agent, with one of its tables selected.";
/// No version is staged for the agent.
pub const NONE_STAGED: &str = "No schema staged";
/// What an observer reads above the rows.
pub const OBSERVER_SAID: &str =
    "A person whose grant on this agent carries seed changes and imports rows.";

/// The page's routes, merged into the reading surface's.
pub fn routes(seams: Seams) -> Router<Store> {
    let (page_seams, lay_seams, install_seams) = (seams.clone(), seams.clone(), seams);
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

/// **What a refused write or a move answers on the page.**
#[derive(Default)]
struct Said {
    /// A move's outcome, said in the Move pane.
    moved: Option<String>,
    /// **What a refused row write typed and read**, carried into the rows
    /// pane, so a second press meets the same check.
    rows: Option<super::prepare_rows::RowKept>,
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

/// **Whether a file's queries prove**, in words, and whether all do.
struct Proof {
    all: bool,
    said: String,
}

/// **The version shown**: its name, its number and its tables.
struct Shown {
    version_id: String,
    schema_name: String,
    version: i64,
    based_on: Option<String>,
    tables: Vec<TableLink>,
    /// The selected table's name; none where no table of the version is
    /// selected.
    table: Option<String>,
    /// Why no table is listed, where the version does not read.
    unreadable: Option<&'static str>,
}

/// **Why a version that no longer reads lists no table.**
pub const UNREADABLE: &str = "This version was saved under an older rule and does not read under today's, so it lists no table. The whole file, on the data cycle, shows its bytes.";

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
    staged: Option<StagedPill>,
    none_staged: &'static str,
    /// The data cycle's schema column, on the version shown.
    edit_href: String,
    shown: Option<Shown>,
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

/// **The page's address**, showing `version` with its table `table`
/// selected.
fn page_href(agent: &str, version: &str, table: usize) -> String {
    format!("/agents/{agent}/prepare/schema?version={version}&table={table}")
}

/// **A file's queries proved** ([`crate::schema_file::prove`]), in words.
#[cfg(feature = "schema")]
fn proof_of(file: &SchemaFile) -> Proof {
    let total = file.queries.len();
    match schema_file::prove::prove(file) {
        Ok(verdicts) => {
            let failing: Vec<&str> = verdicts
                .iter()
                .filter(|v| v.refused.is_some())
                .map(|v| v.name.as_str())
                .collect();
            let said = if total == 0 {
                "no named query".to_owned()
            } else if failing.is_empty() {
                format!("all {total} queries proved")
            } else {
                format!("refused: {}", failing.join(", "))
            };
            Proof {
                all: failing.is_empty(),
                said,
            }
        }
        Err(e) => Proof {
            all: false,
            said: format!("not proved: {e}"),
        },
    }
}

#[cfg(not(feature = "schema"))]
fn proof_of(_file: &SchemaFile) -> Proof {
    Proof {
        all: false,
        said: NOT_PROVED_HERE.to_owned(),
    }
}

/// **The version shown**: its tables, the one `table` names selected, else
/// the first.
async fn shown_view(
    store: &Store,
    agent: &str,
    version: SchemaVersion,
    templates: &[Kept],
    table: Option<TableAt>,
) -> anyhow::Result<Shown> {
    let template = templates.iter().find(|t| t.schema_id == version.schema_id);
    let schema_name = template.map_or_else(|| version.schema_id.clone(), |t| t.name.clone());
    // A version parsed when it was saved, under the rules of its day; one
    // that does not read lists no table, and the page says so.
    let parsed = schema_file::parse_saved(version.text.as_bytes());
    let unreadable = parsed.is_err().then_some(UNREADABLE);
    let file = parsed.unwrap_or(SchemaFile {
        about: None,
        tables: Vec::new(),
        election: None,
        queries: Vec::new(),
        appends: Vec::new(),
        writes: Vec::new(),
        rules: Vec::new(),
    });
    let selected = match table {
        Some(t) => t,
        None => TableAt::Index(0),
    };
    let tables = file
        .tables
        .iter()
        .enumerate()
        .map(|(n, t)| TableLink {
            href: page_href(agent, &version.version_id, n),
            name: t.name.clone(),
            columns: t.columns.len(),
            search: searched_by(t),
            access: file.access(&t.name).said(),
            selected: selected == TableAt::Index(n),
        })
        .collect::<Vec<_>>();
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
    Ok(Shown {
        schema_name,
        version: version.version,
        based_on,
        table: tables.iter().find(|t| t.selected).map(|t| t.name.clone()),
        tables,
        unreadable,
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
                    Ok(file) => proof_of(&file),
                    Err(r) => Proof {
                        all: false,
                        said: r.to_string(),
                    },
                };
                Some(StagedPill {
                    said: format!("Staged: {} v{}{based}", s.schema_name, s.version.version),
                    proof,
                })
            }
            None => None,
        };
        let shown = match version.clone() {
            Some(v) => Some(shown_view(store, agent, v, &templates, table).await?),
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
        Ok::<_, anyhow::Error>((staged_pill, shown, admin, chrome, setup, conversation))
    };
    let (staged_pill, shown, admin, chrome, setup, conversation) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let shown_staged =
        matches!((&staged, &shown), (Some(s), Some(l)) if s.version.version_id == l.version_id);
    let moving = match super::prepare_move::move_view(
        store,
        &seams.asker,
        &session.person_id,
        &id,
        seams.cfg.install_state,
        said.moved.is_some() || query.open_move.as_deref() == Some("open"),
        said.moved.clone(),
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
    let place = shown
        .as_ref()
        .and_then(|l| l.tables.iter().position(|t| t.selected));
    let (rows, import) = match (&shown, &version, place) {
        (Some(l), Some(v), Some(place)) if shown_staged || said.rows.is_some() => {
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
                    shown_staged,
                    said.rows.as_ref(),
                )
                .await?;
                let import = (may_write && shown_staged).then(|| {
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
    let edit_href = column_href(
        agent,
        &Item::Overview,
        shown.as_ref().map(|s| s.version_id.as_str()),
    );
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
            staged: staged_pill,
            none_staged: NONE_STAGED,
            edit_href,
            shown,
            rows_later: ROWS_LATER,
            rows,
            import,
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
        moved: Some(outcome),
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
