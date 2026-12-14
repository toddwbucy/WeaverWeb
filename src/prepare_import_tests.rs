//! conforms: web-a-csv-import-lands-whole-or-not-at-all
//!
//! **A table's rows imported from one CSV file** (Spec 6.4;
//! `src/surfaces/prepare_import.rs`): an import lands every row as one
//! version under one import, or refuses the whole file naming its first
//! bad line and lands nothing; a re-import moves a key held and adds a new
//! one; a staging moved since the page was read answers 409 naming the
//! version staged now; no grant answers as an unknown agent. On the verbs'
//! rig (the agent `karl`, `bea` holding `operator`, which carries `seed`),
//! against the real router and store; no test reaches an agent. No name is
//! a real one.

use axum::http::{HeaderMap, StatusCode, header};

use crate::admin_tests::{send_as, signed_in};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::audit::Target;
use crate::store::loop_object_tests::session_of;
use crate::store::schema::{self, SchemaWrote, StageWrote, TEMPLATE_1_VERSION, VersionSource};
use crate::store::state_row::{IMPORT, RowSource};
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::NOT_GRANTED;
use crate::surfaces::prepare_import::{NO_SUCH_TABLE, NOTHING_IMPORTED};
use crate::verbs_tests::{Operated, operated};

const NODES: &str = r#"
[[table]]
name = "node"
key = "id"
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "label"
type = "text"
required = true
"#;

/// `person` makes the template `Nodes` from [`NODES`] and stages its
/// version 1 for `agent`; its version's identity.
async fn staged_nodes(s: &Store, person: &str, agent: &AgentId) -> String {
    let schema_id = s.mint_key("sc").await.unwrap();
    let version_id = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(person, Target::Schema(&schema_id), schema::NEW)
        .await
        .unwrap();
    let wrote = s
        .new_schema(
            session_of(s, person).await,
            person,
            agent,
            &schema_id,
            "Nodes",
            &version_id,
            NODES,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    stage(s, person, agent, &version_id, None).await;
    version_id
}

/// `person` stages `version_id` for `agent` over the staged version `read`.
async fn stage(s: &Store, person: &str, agent: &AgentId, version_id: &str, read: Option<&str>) {
    let first = s
        .state_first(person, Target::Agent(agent.as_str()), schema::STAGE)
        .await
        .unwrap();
    let wrote = s
        .stage_schema(
            session_of(s, person).await,
            person,
            agent,
            version_id,
            read,
            &first,
        )
        .await
        .unwrap();
    assert!(matches!(wrote, StageWrote::Done(_)), "{wrote:?}");
}

/// The import's address for `table` of `agent`.
fn import_of(agent: &str, table: &str) -> String {
    format!("/agents/{agent}/prepare/schema/tables/{table}/import")
}

/// The import form for `csv` under `staged`, percent-encoded.
fn form(csv: &str, staged: &str) -> String {
    let csv: String = url::form_urlencoded::byte_serialize(csv.as_bytes()).collect();
    format!("csv={csv}&staged={staged}")
}

/// A plain post of the import form, its body's entities decoded.
async fn post(
    o: &Operated,
    session: &str,
    table: &str,
    csv: &str,
    staged: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(
        &o.rig.app,
        "POST",
        &import_of(&o.karl, table),
        Some(form(csv, staged)),
        session,
    )
    .await;
    (status, headers, decoded(&body))
}

/// The live rows of `node`, each its spelling.
async fn rows(o: &Operated) -> Vec<String> {
    let karl: AgentId = o.karl.parse().unwrap();
    o.rig
        .store()
        .state_rows(&karl, "node")
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.value.unwrap())
        .collect()
}

/// The imports' records: each action, its outcome and its refusal, oldest
/// first.
async fn records(o: &Operated) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_import' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **An import of three rows lands as three rows**, each an import's
/// version 1 under one import identity, the import's first record and its
/// `ok` outcome written; the answer sends the browser back to the table.
#[tokio::test]
async fn an_import_of_three_rows_lands_as_rows() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let (status, headers, body) = post(
        &o,
        &o.bea_session,
        "node",
        "\u{feff}label,id\r\none,1\r\n\"two, too\",2\r\nthree,3\r\n",
        &v1,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    // Back to the staged version with `node` selected by its place, and the
    // page it names is drawn.
    let back = format!("/agents/{}/prepare/schema?version={v1}&table=0", o.karl);
    assert_eq!(headers[header::LOCATION], back);
    let (status, _, page) = send_as(&o.rig.app, "GET", &back, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains("Rows of node"), "{page}");
    assert_eq!(
        rows(&o).await,
        [
            r#"{"id":1,"label":"one"}"#,
            r#"{"id":2,"label":"two, too"}"#,
            r#"{"id":3,"label":"three"}"#,
        ]
    );
    let kept = s.state_rows(&karl, "node").await.unwrap();
    assert!(kept.iter().all(|r| r.version == 1
        && r.source == RowSource::Import
        && r.version_id == v1
        && r.person_id == o.bea));
    let import = kept[0].import_id.clone().expect("an import's identity");
    assert!(import.starts_with("si-"), "{import}");
    assert!(kept.iter().all(|r| r.import_id.as_deref() == Some(&import)));
    assert_eq!(
        records(&o).await,
        [
            (IMPORT.to_owned(), None, None),
            (IMPORT.to_owned(), Some("ok".to_owned()), None),
        ]
    );
}

/// **A bad row refuses the whole file**, naming its line, its column and
/// why, at 422: nothing lands and nothing is recorded. A quoted line break
/// moves the line named.
///
/// Perturbation (measured 2026-12-14): write the first record before the
/// refusal is answered, and the refused import leaves a record behind it.
#[tokio::test]
async fn a_bad_row_lands_nothing_and_names_its_line() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let (status, headers, page) = post(
        &o,
        &o.bea_session,
        "node",
        "id,label\n1,one\nthree,x\n3,three\n",
        &v1,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        page.contains(&format!(
            "The file was refused at line 3. {NOTHING_IMPORTED}"
        )),
        "{page}"
    );
    assert!(page.contains("<dt>Line</dt><dd>3</dd>"), "{page}");
    assert!(
        page.contains("<dt>Column</dt><dd class=\"mono\">id</dd>"),
        "{page}"
    );
    assert!(
        page.contains("holds an integer from -2^63 to 2^63 - 1"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "href=\"/agents/{}/prepare/schema?version={v1}&table=0\"",
            o.karl
        )),
        "{page}"
    );
    let (status, _, page) = post(
        &o,
        &o.bea_session,
        "node",
        "id,label\n1,\"one\nline\"\n2,\n",
        &v1,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("<dt>Line</dt><dd>4</dd>"), "{page}");
    assert!(
        page.contains("<dt>Column</dt><dd class=\"mono\">label</dd>"),
        "{page}"
    );
    assert!(rows(&o).await.is_empty());
    assert!(records(&o).await.is_empty());
}

/// **A re-import moves a key held and adds a new one**: a row whose value
/// is the head's left as it stands, a changed one its next version, a new
/// key a new row, and a row the file does not name standing.
#[tokio::test]
async fn a_reimport_updates_a_held_key_and_adds_a_new_one() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let (status, _, body) = post(&o, &o.bea_session, "node", "id,label\n1,one\n2,two", &v1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let before = s.state_rows(&karl, "node").await.unwrap();
    let (status, _, body) = post(
        &o,
        &o.bea_session,
        "node",
        "id,label\n2,zwei\n3,drei\n",
        &v1,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let after = s.state_rows(&karl, "node").await.unwrap();
    assert_eq!(
        after
            .iter()
            .map(|r| (r.key.as_str(), r.version, r.value.as_deref().unwrap()))
            .collect::<Vec<_>>(),
        [
            ("1", 1, r#"{"id":1,"label":"one"}"#),
            ("2", 2, r#"{"id":2,"label":"zwei"}"#),
            ("3", 1, r#"{"id":3,"label":"drei"}"#),
        ]
    );
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1].row_id, before[1].row_id);
    assert_ne!(after[1].import_id, before[1].import_id);
    assert_eq!(after[1].import_id, after[2].import_id);
    let (status, _, body) = post(&o, &o.bea_session, "node", "id,label\n3,drei\n", &v1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(s.state_rows(&karl, "node").await.unwrap(), after);
}

/// **A staging moved since the page was read answers 409**, naming the
/// version staged now, and lands nothing; a table the staged schema does
/// not declare answers 404.
#[tokio::test]
async fn a_staging_moved_answers_409() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    stage(&s, &o.bea, &karl, TEMPLATE_1_VERSION, Some(&v1)).await;
    let (status, _, page) = post(&o, &o.bea_session, "node", "id,label\n1,one\n", &v1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains(&format!(
            "The schema staged for this agent moved since the page was read: version {TEMPLATE_1_VERSION} is staged now. {NOTHING_IMPORTED}"
        )),
        "{page}"
    );
    let (status, _, body) = post(
        &o,
        &o.bea_session,
        "node",
        "id,label\n1,one\n",
        TEMPLATE_1_VERSION,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body, NO_SUCH_TABLE);
    assert!(rows(&o).await.is_empty());
    assert!(records(&o).await.is_empty());
}

/// **No grant answers as an unknown agent**, with one refusal record, as
/// an unknown agent answers; a form not the import form answers 400 with
/// no record.
#[tokio::test]
async fn no_grant_answers_404() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let (_, dee) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    let (status, _, _) = post(&o, &dee, "node", "id,label\n1,one\n", &v1).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        records(&o).await,
        [(
            IMPORT.to_owned(),
            None,
            Some("no grant on the agent".to_owned())
        )]
    );
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        &import_of("ag-0000000000000000", "node"),
        Some(form("id,label\n1,one\n", &v1)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        &import_of(&o.karl, "node"),
        Some(format!("csv=x&staged={v1}&staged={v1}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(records(&o).await.len(), 2);
    assert!(rows(&o).await.is_empty());
}

/// **A grant without `seed` answers 403 with one record** (CodeRabbit on
/// #443): an observer reads the agent but imports nothing.
///
/// Perturbation (measured 2026-12-14): drop the `seed` check from the
/// grant, and the observer's import lands.
#[tokio::test]
async fn a_grant_without_seed_answers_403() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = crate::host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, body) = post(&o, &cay_session, "node", "id,label\n1,one\n", &v1).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body, NOT_GRANTED);
    assert_eq!(
        records(&o).await,
        [(IMPORT.to_owned(), None, Some(NOT_GRANTED.to_owned()))]
    );
    assert!(rows(&o).await.is_empty());
}

/// **A file within its bound never meets a bare 413**: a browser posts each
/// line break as CR LF percent-encoded, six bytes for the file's one, so a
/// file under 1 MiB of line breaks inside a quoted cell posts over 5 MB.
/// It reaches the import and is refused there with its line (the cell is
/// past a row's bound), not by the body's limit.
///
/// Perturbation (measured 2026-12-14): bound the body at three bytes a file
/// byte, and the post answers 413.
#[tokio::test]
async fn a_file_within_its_bound_is_never_a_bare_413() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    let csv = format!("id,label\r\n1,\"{}\"\r\n", "\r\n".repeat(900_000));
    let posted = form(&csv, &v1);
    assert!(posted.len() > 5_000_000, "{}", posted.len());
    let (status, _, page) = post(&o, &o.bea_session, "node", &csv, &v1).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("refused at line 2"), "{page}");
}
