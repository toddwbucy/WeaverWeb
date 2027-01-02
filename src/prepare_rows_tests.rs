//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **A staged table's rows, one by one** (Spec 6.4;
//! `src/surfaces/prepare_rows.rs`): the page's rows pane lists the
//! selected table's live rows on the staged version alone; a new row is
//! saved, edited over the version read and removed, each a 303 back to the
//! row; a save over a moved head, a key taken and a staging moved each
//! answer 409 with the fields and the version read kept, so a second press
//! meets the same check; a refused field answers 422 naming its column with
//! no record; the selected row's versions stand under its form; an observer
//! reads the rows and no form; no grant answers as an unknown agent; every
//! live row of a table is removed in one write over the rows the page read,
//! a confirm naming the table and its count. On the
//! verbs' rig (the agent `karl`, `bea` holding `operator`, which carries
//! `seed`, `cay` holding `observer`, `dee` no grant), against the real
//! router and store; no test reaches an agent. No name is a real one.

use axum::http::{HeaderMap, StatusCode, header};

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::audit::Target;
use crate::store::schema::{self, SchemaWrote, StageWrote, TEMPLATE_1_VERSION, VersionSource};
use crate::store::state_row::{CLEAR, REMOVE, RowSource, RowWrote, SAVE, rows_read};
use crate::store::test_rows::session_of;
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::NOT_GRANTED;
use crate::surfaces::prepare_rows::{NO_SUCH_ROW, ROW_SAVE_SAID, ROWS_NOT_STAGED};
use crate::surfaces::prepare_schema::ROWS_LATER;
use crate::verbs_tests::{Operated, operated};

const NODES: &str = r#"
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
name = "tags"
type = "json"
required = false
"#;

/// karl operated, bea holding `operator` on it, the template `Nodes` from
/// [`NODES`] staged by bea (its version's identity), cay holding
/// `observer`, and dee a person holding no grant on it.
pub(crate) async fn prepared() -> Option<(Operated, String, String, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = staged_nodes(&s, &o.bea, &karl).await;
    Some((o, v1, cay_session, dee_session))
}

/// `person` makes the template `Nodes` from [`NODES`] and stages its
/// version 1 for `agent`; its version's identity.
async fn staged_nodes(s: &Store, person: &str, agent: &AgentId) -> String {
    let version_id = nodes_named(s, person, agent, "Nodes").await;
    stage(s, person, agent, &version_id, None).await;
    version_id
}

/// `person` makes a template named `name` from [`NODES`], staging nothing;
/// its version 1's identity.
pub(crate) async fn nodes_named(s: &Store, person: &str, agent: &AgentId, name: &str) -> String {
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
            name,
            &version_id,
            NODES,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    version_id
}

/// `person` stages `version_id` for `agent` over the staged version `read`.
pub(crate) async fn stage(
    s: &Store,
    person: &str,
    agent: &AgentId,
    version_id: &str,
    read: Option<&str>,
) {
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

pub(crate) fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// The row form: the staged version, the row (empty for new), the version
/// read, and each column's field.
pub(crate) fn row_form(staged: &str, row: &str, read: i64, fields: &[(&str, &str)]) -> String {
    let mut form = format!("staged={staged}&row={row}&read={read}");
    for (name, value) in fields {
        form.push_str(&format!("&c_{name}={}", encoded(value)));
    }
    form
}

/// A request, its body's entities decoded.
pub(crate) async fn plain(
    o: &Operated,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(&o.rig.app, method, uri, form, session).await;
    (status, headers, decoded(&body))
}

/// A save of the row form to `node`'s rows.
pub(crate) async fn save(
    o: &Operated,
    session: &str,
    form: String,
) -> (StatusCode, HeaderMap, String) {
    let at = format!("/agents/{}/prepare/schema/tables/node/rows", o.karl);
    plain(o, "POST", &at, Some(form), session).await
}

/// A removal of `row` over `read`.
async fn remove(
    o: &Operated,
    session: &str,
    staged: &str,
    row: &str,
    read: i64,
) -> (StatusCode, HeaderMap, String) {
    let at = format!(
        "/agents/{}/prepare/schema/tables/node/rows/{row}/remove",
        o.karl
    );
    let form = format!("staged={staged}&read={read}");
    plain(o, "POST", &at, Some(form), session).await
}

/// The page with `version` loaded, its table 0 selected, and `row`.
fn page_at(o: &Operated, version: &str, row: Option<&str>) -> String {
    let page = format!(
        "/agents/{}/prepare/schema?version={version}&table=0",
        o.karl
    );
    match row {
        Some(row) => format!("{page}&row={row}"),
        None => page,
    }
}

/// The row a 303 leads to, checked to lead to the staged version and the
/// table at its place.
fn led_to(o: &Operated, staged: &str, headers: &HeaderMap) -> String {
    let at = headers[header::LOCATION].to_str().unwrap();
    let row = at.split("&row=").nth(1).expect("a row");
    assert_eq!(at, page_at(o, staged, Some(row)));
    row.to_owned()
}

/// The live rows of `node`: each key, version and spelling.
async fn rows(o: &Operated) -> Vec<(String, i64, String)> {
    let karl: AgentId = o.karl.parse().unwrap();
    o.rig
        .store()
        .state_rows(&karl, "node")
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.key, r.version, r.value.unwrap()))
        .collect()
}

type Record = (String, Option<String>, Option<String>);

/// The rows' records: each action, its outcome and its refusal, oldest
/// first.
pub(crate) async fn records(o: &Operated) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_row' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

pub(crate) fn record(action: &str, outcome: Option<&str>, refusal: Option<&str>) -> Record {
    (
        action.to_owned(),
        outcome.map(str::to_owned),
        refusal.map(str::to_owned),
    )
}

/// The rows pane of a page.
fn pane(page: &str) -> &str {
    let at = page.find("id=\"rows-pane\"").expect("the rows pane");
    &page[at..]
}

/// **The rows are listed on the staged version alone**: the selected
/// table's live rows, the key column first, each a link selecting it; a
/// version loaded that is not the one staged draws no rows and says where
/// they are; an observer reads the rows and meets no form.
///
/// Perturbation (measured 2026-12-14): draw the rows pane on every version
/// loaded (`loaded_staged || said.rows.is_some()` taken as `true` in
/// `prepare_schema::answered`), and the page of template 1 not staged
/// carries the rows' count. Perturbation (measured 2026-12-14): offer the
/// form whatever the grant (`may_write.then` taken as `true.then` in
/// `RowsView::read`), and the observer's page carries the row form.
#[tokio::test]
async fn rows_are_listed_on_the_staged_version_alone() {
    let Some((o, v1, cay, _)) = prepared().await else {
        return;
    };
    for (id, label) in [("2", "two"), ("1", "one")] {
        let (status, _, body) = save(
            &o,
            &o.bea_session,
            row_form(&v1, "", 0, &[("id", id), ("label", label)]),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    }
    let (status, headers, page) =
        plain(&o, "GET", &page_at(&o, &v1, None), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let rows_pane = pane(&page);
    assert!(rows_pane.contains("The table holds 2 live rows"), "{page}");
    // The key column first, then the others in the table's order.
    let heads = rows_pane.find("<thead>").unwrap();
    let (id_at, label_at) = (
        rows_pane[heads..].find(">id</span>").unwrap(),
        rows_pane[heads..].find(">label</span>").unwrap(),
    );
    assert!(id_at < label_at, "{page}");
    // Each row a link selecting it, in the order of the keys.
    let karl: AgentId = o.karl.parse().unwrap();
    let live = o.rig.store().state_rows(&karl, "node").await.unwrap();
    assert_eq!(live[0].key, "1");
    let link = format!(
        "<td class=\"mono\"><a href=\"{}\">1</a></td><td class=\"mono\">one</td>",
        page_at(&o, &v1, Some(&live[0].row_id))
    );
    assert!(rows_pane.contains(&link), "{page}");
    assert!(rows_pane.find(&link) < rows_pane.find(">2</a>"), "{page}");
    // The new row's form, empty, over nothing read.
    assert!(rows_pane.contains("A new row of node"), "{page}");
    assert!(
        rows_pane.contains("<input type=\"hidden\" name=\"read\" value=\"0\">"),
        "{page}"
    );
    assert!(rows_pane.contains(ROW_SAVE_SAID), "{page}");
    assert!(!page.contains(ROWS_LATER), "{page}");
    // Template 1 loaded, not staged: no rows.
    let (status, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, TEMPLATE_1_VERSION, None),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.contains("id=\"rows-count\""), "{page}");
    assert!(page.contains(ROWS_LATER), "{page}");
    // The observer: the rows and a row's versions, no form.
    let (status, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&live[0].row_id)),
        None,
        &cay,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let rows_pane = pane(&page);
    assert!(rows_pane.contains("The table holds 2 live rows"), "{page}");
    assert!(rows_pane.contains("<tr class=\"here\">"), "{page}");
    assert!(rows_pane.contains("id=\"row-versions\""), "{page}");
    assert!(!rows_pane.contains("id=\"row-form\""), "{page}");
    assert!(!rows_pane.contains("id=\"row-remove\""), "{page}");
    assert!(!rows_pane.contains("/import\""), "{page}");
}

/// **A new row is saved, then edited over the version read**: each a 303
/// back to the row selected, its versions under its form, newest first.
#[tokio::test]
async fn a_new_row_is_saved_and_edited_over_the_version_read() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        row_form(
            &v1,
            "",
            0,
            &[
                ("id", "7"),
                ("label", "seven"),
                ("tags", "{\"b\": 1, \"a\": [true]}"),
            ],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = led_to(&o, &v1, &headers);
    assert!(row.starts_with("sr-"), "{row}");
    assert_eq!(
        rows(&o).await,
        [(
            "7".to_owned(),
            1,
            r#"{"label":"seven","id":7,"tags":{"a":[true],"b":1}}"#.to_owned()
        )]
    );
    let (status, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&row)),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let rows_pane = pane(&page);
    assert!(
        rows_pane.contains(&format!(
            "<input type=\"hidden\" name=\"row\" value=\"{row}\">"
        )),
        "{page}"
    );
    assert!(
        rows_pane.contains("<input type=\"hidden\" name=\"read\" value=\"1\">"),
        "{page}"
    );
    assert!(
        rows_pane.contains("name=\"c_label\" class=\"mono\" value=\"seven\""),
        "{page}"
    );
    assert!(
        rows_pane.contains("{\n  \"a\": [\n    true\n  ],\n  \"b\": 1\n}</textarea>"),
        "{page}"
    );
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, &row, 1, &[("id", "7"), ("label", "seven, again")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(led_to(&o, &v1, &headers), row);
    assert_eq!(
        rows(&o).await,
        [(
            "7".to_owned(),
            2,
            r#"{"label":"seven, again","id":7}"#.to_owned()
        )]
    );
    let (_, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&row)),
        None,
        &o.bea_session,
    )
    .await;
    let versions = &page[page.find("id=\"row-versions\"").expect("the versions")..];
    let (two, one) = (
        versions.find("<tr><td>2</td>").expect("version 2"),
        versions.find("<tr><td>1</td>").expect("version 1"),
    );
    assert!(two < one, "newest first: {page}");
    assert!(
        versions.contains("<td>bea</td><td>typed</td><td></td></tr>"),
        "{page}"
    );
    let karl: AgentId = o.karl.parse().unwrap();
    let kept = o.rig.store().state_row_versions(&karl, &row).await.unwrap();
    assert!(
        kept.iter()
            .all(|v| v.source == RowSource::Typed && v.version_id == v1)
    );
    assert_eq!(
        records(&o).await,
        [
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
        ]
    );
}

/// **A save over a moved head answers 409, and so does a second press**:
/// the page redrawn names the head now and keeps the fields and the
/// version the person read, never the head now.
///
/// Perturbation (measured 2026-12-14): carry the head now into the
/// redrawn form (`k.read` taken as the head's version in
/// `RowsView::read`), and the redrawn form reads 2, so the second press
/// would land over a head its person never read.
#[tokio::test]
async fn a_save_over_a_moved_head_answers_409_twice() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let (_, headers, _) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", "one")]),
    )
    .await;
    let row = led_to(&o, &v1, &headers);
    let (status, _, _) = save(
        &o,
        &o.bea_session,
        row_form(&v1, &row, 1, &[("id", "1"), ("label", "theirs")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    for press in 1..=2 {
        let (status, _, page) = save(
            &o,
            &o.bea_session,
            row_form(&v1, &row, 1, &[("id", "1"), ("label", "mine")]),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "press {press}: {page}");
        let rows_pane = pane(&page);
        assert!(
            rows_pane.contains("version 2 is its newest now"),
            "press {press}: {page}"
        );
        assert!(
            rows_pane.contains("name=\"c_label\" class=\"mono\" value=\"mine\""),
            "press {press}: {page}"
        );
        assert!(
            rows_pane.contains("<input type=\"hidden\" name=\"read\" value=\"1\">"),
            "press {press}: {page}"
        );
        assert!(!rows_pane.contains("value=\"2\">"), "press {press}: {page}");
    }
    assert_eq!(
        rows(&o).await,
        [("1".to_owned(), 2, r#"{"label":"theirs","id":1}"#.to_owned())]
    );
    let failed: Vec<_> = records(&o).await.into_iter().skip(4).collect();
    assert_eq!(
        failed,
        [
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
        ]
    );
}

/// **A refused field answers 422 naming its column**, the fields kept as
/// typed, with no row and no record; a field that is not JSON in a `json`
/// column is refused the same way.
///
/// Perturbation (measured 2026-12-14): write the first record before the
/// row is judged, and the refused save leaves a record behind it.
#[tokio::test]
async fn a_refused_field_answers_422_naming_its_column() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let (status, headers, page) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "seven"), ("label", "kept")]),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let rows_pane = pane(&page);
    assert!(
        rows_pane.contains(
            "Refused: the column id holds an integer from -2^63 to 2^63 - 1. Nothing was written."
        ),
        "{page}"
    );
    assert!(
        rows_pane.contains("name=\"c_id\" class=\"mono\" value=\"seven\""),
        "{page}"
    );
    assert!(
        rows_pane.contains("name=\"c_label\" class=\"mono\" value=\"kept\""),
        "{page}"
    );
    let (status, _, page) = save(
        &o,
        &o.bea_session,
        row_form(
            &v1,
            "",
            0,
            &[("id", "1"), ("label", "x"), ("tags", "{nope")],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        pane(&page).contains("Refused: the column tags is not JSON"),
        "{page}"
    );
    assert!(pane(&page).contains("{nope</textarea>"), "{page}");
    assert!(rows(&o).await.is_empty());
    assert!(records(&o).await.is_empty());
}

/// **A key another live row holds answers 409**, the fields kept, its
/// first record failed; a staging moved since the page was read answers
/// 409 naming the version staged now, with the fields kept and no record.
///
/// Perturbation (measured 2026-12-14): draw the pane as on the staged
/// version whatever is staged, and the redraw of v1 lists the row and
/// offers a clear.
#[tokio::test]
async fn a_key_taken_and_a_staging_moved_answer_409() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let (status, _, _) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", "one")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (status, _, page) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", "again")]),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    let rows_pane = pane(&page);
    assert!(
        rows_pane.contains("Another live row of the table holds that key."),
        "{page}"
    );
    assert!(
        rows_pane.contains("name=\"c_label\" class=\"mono\" value=\"again\""),
        "{page}"
    );
    assert!(rows_pane.contains("A new row of node"), "{page}");
    assert_eq!(
        records(&o).await,
        [
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
        ]
    );
    // Another version that takes the row held is staged (a staging is
    // refused where a live row does not fit it).
    let karl: AgentId = o.karl.parse().unwrap();
    let v2 = nodes_named(o.rig.store(), &o.bea, &karl, "Nodes again").await;
    stage(o.rig.store(), &o.bea, &karl, &v2, Some(&v1)).await;
    let (status, _, page) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "2"), ("label", "two")]),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    let rows_pane = pane(&page);
    assert!(
        rows_pane.contains(&format!(
            "moved since the page was read: version {v2} is staged now."
        )),
        "{page}"
    );
    assert!(
        rows_pane.contains("name=\"c_label\" class=\"mono\" value=\"two\""),
        "{page}"
    );
    assert!(
        rows_pane.contains(&format!("name=\"staged\" value=\"{v1}\"")),
        "{page}"
    );
    // The redraw keeps v1, no longer staged: it lists no row under v1's
    // columns and offers no clear (CodeRabbit on #444).
    assert!(rows_pane.contains(ROWS_NOT_STAGED), "{page}");
    assert!(!rows_pane.contains("id=\"rows-list\""), "{page}");
    assert!(!rows_pane.contains("rows-clear"), "{page}");
    assert_eq!(records(&o).await.len(), 4);
    assert_eq!(rows(&o).await.len(), 1);
}

/// **A row is removed over the version read**: a 303 back to it, its
/// versions ending in the removal and a new row's form beside them; a
/// removal again answers 409 and lands nothing.
#[tokio::test]
async fn a_row_is_removed_over_the_version_read() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let (_, headers, _) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", "one")]),
    )
    .await;
    let row = led_to(&o, &v1, &headers);
    let (_, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&row)),
        None,
        &o.bea_session,
    )
    .await;
    assert!(
        pane(&page).contains(&format!(
            "action=\"/agents/{}/prepare/schema/tables/node/rows/{row}/remove\" id=\"row-remove\"",
            o.karl
        )),
        "{page}"
    );
    let (status, headers, body) = remove(&o, &o.bea_session, &v1, &row, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(led_to(&o, &v1, &headers), row);
    assert!(rows(&o).await.is_empty());
    let (status, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&row)),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let rows_pane = pane(&page);
    assert!(rows_pane.contains("The table holds no live row."), "{page}");
    assert!(rows_pane.contains("its newest removed it"), "{page}");
    assert!(
        rows_pane.contains("<tr><td>2</td>") && rows_pane.contains("<td>removed</td>"),
        "{page}"
    );
    assert!(rows_pane.contains("A new row of node"), "{page}");
    let (status, _, page) = remove(&o, &o.bea_session, &v1, &row, 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert_eq!(
        records(&o).await,
        [
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(REMOVE, None, None),
            record(REMOVE, Some("ok"), None),
            record(REMOVE, None, None),
            record(REMOVE, Some("failed"), None),
        ]
    );
}

/// **No grant answers as an unknown agent, and an observer writes
/// nothing**: dee's save answers 404 with one refusal record, as an
/// unknown agent's does; cay's save and removal 403 with one record each;
/// an unknown row 404 and a form not the row form 400, with no record.
///
/// Perturbation (measured 2026-12-14): check the grant after the
/// references are resolved, and the save to an unknown agent answers 404
/// with no record, so the count falls short by one.
#[tokio::test]
async fn no_grant_answers_404_and_an_observer_is_refused() {
    let Some((o, v1, cay, dee)) = prepared().await else {
        return;
    };
    let form = row_form(&v1, "", 0, &[("id", "1"), ("label", "one")]);
    let (status, _, _) = save(&o, &dee, form.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        records(&o).await,
        [record(SAVE, None, Some("no grant on the agent"))]
    );
    let (status, _, _) = plain(
        &o,
        "POST",
        "/agents/ag-0000000000000000/prepare/schema/tables/node/rows",
        Some(form.clone()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(records(&o).await.len(), 2);
    let (status, _, body) = save(&o, &cay, form.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body, NOT_GRANTED);
    let (status, headers, _) = save(&o, &o.bea_session, form).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let row = led_to(&o, &v1, &headers);
    let (status, _, body) = remove(&o, &cay, &v1, &row, 1).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        records(&o).await[2..],
        [
            record(SAVE, None, Some(NOT_GRANTED)),
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(REMOVE, None, Some(NOT_GRANTED)),
        ]
    );
    // An unknown row: 404 with no record, on the write and on the page.
    let unknown = "sr-00000000000000ff";
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, unknown, 1, &[("id", "1"), ("label", "x")]),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, NO_SUCH_ROW);
    let (status, _, _) = remove(&o, &o.bea_session, &v1, unknown, 1).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(unknown)),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some("sr-x")),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // A form not the row form.
    let (status, _, _) = save(
        &o,
        &o.bea_session,
        format!("staged={v1}&row=&read=0&c_id=1&c_id=2"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(records(&o).await.len(), 6);
    assert_eq!(rows(&o).await.len(), 1);
}

/// A clear of `node` over the rows `read`.
async fn clear(
    o: &Operated,
    session: &str,
    staged: &str,
    read: &str,
) -> (StatusCode, HeaderMap, String) {
    let at = format!("/agents/{}/prepare/schema/tables/node/clear", o.karl);
    plain(
        o,
        "POST",
        &at,
        Some(format!("staged={staged}&read={read}")),
        session,
    )
    .await
}

/// The rows a page's clear confirm read, none where it draws none.
fn clear_read(page: &str) -> Option<String> {
    let at = page.find("id=\"rows-clear-form\"")?;
    let rest = &page[at..];
    let lead = "name=\"read\" value=\"";
    let at = rest.find(lead).expect("the rows read") + lead.len();
    Some(rest[at..at + 64].to_owned())
}

/// The clears' records: each outcome and refusal, oldest first.
async fn clear_records(o: &Operated) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE action = $1 ORDER BY at, audit_id",
    )
    .bind(CLEAR)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **Every live row of a table is removed in one write, over the rows the
/// page read** (the remedy a staging refused for a changed key column
/// names): the confirm names the table and its count; a row written since
/// the page was read refuses the clear 409 with the count now and nothing
/// removed; the clear over the rows read removes each, its next version
/// holding no value under the clear's first record, and leads back to the
/// table; a table holding no live row answers 409; an observer meets no
/// confirm and is refused 403, a person with no grant 404, each with one
/// record naming the agent.
///
/// Perturbation (measured 2026-12-14): skip the rows-read check in
/// `clear_state_table`, and the clear over the stale read removes the row
/// written since. Perturbation (measured 2026-12-14): draw the confirm
/// whatever the grant (`may_write && ...` taken as `true && ...`), and the
/// observer's page carries it. Perturbation (measured 2026-12-14): draw the
/// confirm after a refused clear, and its redraw carries a fresh read.
/// Perturbation (measured 2026-12-14): check the rows read before an emptied
/// table, and the empty table is said as rows to read again.
#[tokio::test]
async fn a_table_is_cleared_over_the_rows_read() {
    let Some((o, v1, cay, dee)) = prepared().await else {
        return;
    };
    for (id, label) in [("1", "one"), ("2", "two"), ("3", "three")] {
        let (status, _, body) = save(
            &o,
            &o.bea_session,
            row_form(&v1, "", 0, &[("id", id), ("label", label)]),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    }
    let (_, _, page) = plain(&o, "GET", &page_at(&o, &v1, None), None, &o.bea_session).await;
    let rows_pane = pane(&page);
    assert!(rows_pane.contains("Remove every row of node"), "{page}");
    assert!(rows_pane.contains("Remove the 3 rows of node"), "{page}");
    assert!(
        rows_pane.contains("This removes the 3 live rows of the table node"),
        "{page}"
    );
    let stale = clear_read(&page).expect("the confirm");
    let (_, _, cay_page) = plain(&o, "GET", &page_at(&o, &v1, None), None, &cay).await;
    assert!(clear_read(&cay_page).is_none(), "{cay_page}");
    assert!(!cay_page.contains("rows-clear"), "{cay_page}");

    // A row written since the page was read stops the clear.
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "4"), ("label", "four")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, _, page) = clear(&o, &o.bea_session, &v1, &stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains(
            "The table's rows changed since the page was read: it holds 4 live rows now."
        ),
        "{page}"
    );
    assert_eq!(rows(&o).await.len(), 4);
    // The refusal's redraw draws no confirm: a second press never removes a
    // row the person has not read, and the read posted again is refused.
    assert!(
        clear_read(&page).is_none(),
        "no confirm after a refused clear: {page}"
    );
    let (status, _, page) = clear(&o, &o.bea_session, &v1, &stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert_eq!(rows(&o).await.len(), 4);

    // Over the rows read, every row goes.
    let (_, _, page) = plain(&o, "GET", &page_at(&o, &v1, None), None, &o.bea_session).await;
    let read = clear_read(&page).expect("the confirm");
    let karl: AgentId = o.karl.parse().unwrap();
    let held = o.rig.store().state_rows(&karl, "node").await.unwrap();
    assert_eq!(read, rows_read(&held));
    let (status, headers, body) = clear(&o, &o.bea_session, &v1, &read).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        page_at(&o, &v1, None)
    );
    assert!(rows(&o).await.is_empty());
    let first: String = sqlx::query_scalar(
        "SELECT audit_id FROM audit WHERE action = $1 AND outcome IS NULL AND refusal IS NULL \
         ORDER BY at DESC, audit_id DESC LIMIT 1",
    )
    .bind(CLEAR)
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    for h in &held {
        let versions = o
            .rig
            .store()
            .state_row_versions(&karl, &h.row_id)
            .await
            .unwrap();
        assert_eq!(versions[0].version, h.version + 1);
        assert!(versions[0].value.is_none());
        assert_eq!(versions[0].version_id, h.version_id);
        assert_eq!(versions[0].source, RowSource::Typed);
        let named: String = sqlx::query_scalar(
            "SELECT first_record FROM state_row WHERE row_id = $1 AND version = $2",
        )
        .bind(&h.row_id)
        .bind(versions[0].version)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
        assert_eq!(named, first);
    }
    let (_, _, page) = plain(&o, "GET", &page_at(&o, &v1, None), None, &o.bea_session).await;
    assert!(
        clear_read(&page).is_none(),
        "no confirm on an empty table: {page}"
    );

    // Nothing left to clear, whatever the read posted: an emptied table is
    // said as empty, never as rows to read again.
    for posted in [rows_read(&[]), read.clone()] {
        let (status, _, page) = clear(&o, &o.bea_session, &v1, &posted).await;
        assert_eq!(status, StatusCode::CONFLICT, "{page}");
        assert!(
            page.contains("The table holds no live row. Nothing was written."),
            "{page}"
        );
        assert!(
            !page.contains("Read the page again to remove them"),
            "{page}"
        );
    }

    // Refused before any reference: 403 for an observer, 404 for no grant.
    let (status, _, body) = clear(&o, &cay, &v1, &read).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body, NOT_GRANTED);
    let (status, _, _) = clear(&o, &dee, &v1, &read).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = clear(&o, &o.bea_session, &v1, "not-a-digest").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        clear_records(&o).await,
        [
            // The stale read, twice.
            record(CLEAR, None, None),
            record(CLEAR, Some("failed"), None),
            record(CLEAR, None, None),
            record(CLEAR, Some("failed"), None),
            // The read of the rows held.
            record(CLEAR, None, None),
            record(CLEAR, Some("ok"), None),
            // The emptied table, twice.
            record(CLEAR, None, None),
            record(CLEAR, Some("failed"), None),
            record(CLEAR, None, None),
            record(CLEAR, Some("failed"), None),
            record(CLEAR, None, Some(NOT_GRANTED)),
            record(CLEAR, None, Some("no grant on the agent")),
        ]
    );
}

/// A field as the page draws it: a box's text or an input's value.
fn drawn(page: &str, column: &str) -> String {
    let at = page
        .find(&format!("name=\"c_{column}\""))
        .expect("the field");
    let opened = page[..at].rfind('<').unwrap();
    let rest = &page[at..];
    if page[opened..].starts_with("<textarea") {
        let start = rest.find(">\n").unwrap() + 2;
        let end = rest.find("</textarea>").unwrap();
        rest[start..end].to_owned()
    } else {
        let start = rest.find("value=\"").unwrap() + 7;
        let end = start + rest[start..].find('"').unwrap();
        rest[start..end].to_owned()
    }
}

/// **A row the store holds is saved again from its form as drawn, byte for
/// byte**: a text holding a line break comes back from its box, and a
/// `json` value whose indented spelling would pass the row's bound is
/// drawn compact, so posting the form untouched, as a browser does (each
/// line break as CR LF), answers that nothing changed, never a bare 413.
///
/// Perturbation (measured 2026-12-14): draw every `json` field indented,
/// and the untouched form's post answers 413.
#[tokio::test]
async fn a_row_is_saved_again_from_its_form_as_drawn() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let deep = format!("{}{}0{}", "[".repeat(50), "0,".repeat(5999), "]".repeat(50));
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        row_form(
            &v1,
            "",
            0,
            &[("id", "1"), ("label", "x\r\ny"), ("tags", &deep)],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = led_to(&o, &v1, &headers);
    let (_, _, page) = plain(
        &o,
        "GET",
        &page_at(&o, &v1, Some(&row)),
        None,
        &o.bea_session,
    )
    .await;
    let rows_pane = pane(&page);
    let (id, label, tags) = (
        drawn(rows_pane, "id"),
        drawn(rows_pane, "label"),
        drawn(rows_pane, "tags"),
    );
    assert_eq!(label, "x\ny", "the text in its box");
    // As a browser posts it: every line break of a box as CR LF.
    let browser = |v: &str| v.replace('\n', "\r\n");
    let (status, _, page) = save(
        &o,
        &o.bea_session,
        row_form(
            &v1,
            &row,
            1,
            &[
                ("id", &browser(&id)),
                ("label", &browser(&label)),
                ("tags", &browser(&tags)),
            ],
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains("Nothing changed: the row is its newest version's, byte for byte."),
        "{page}"
    );
    assert_eq!(tags, deep, "the json drawn compact");
}

/// **A save that changes a row's key into one another live row holds
/// answers 409**, for a row edited as for a new one, and lands nothing.
///
/// Perturbation (measured 2026-12-14): check a key taken for new rows alone
/// (`read == 0`), and the edit lands a second live row under the key.
#[tokio::test]
async fn an_edit_into_a_key_held_answers_409() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    for (id, label) in [("1", "one"), ("2", "two")] {
        let (status, _, body) = save(
            &o,
            &o.bea_session,
            row_form(&v1, "", 0, &[("id", id), ("label", label)]),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    }
    let karl: AgentId = o.karl.parse().unwrap();
    let two = o
        .rig
        .store()
        .state_rows(&karl, "node")
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.key == "2")
        .unwrap();
    let (status, _, page) = save(
        &o,
        &o.bea_session,
        row_form(&v1, &two.row_id, 1, &[("id", "1"), ("label", "two")]),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        pane(&page).contains("Another live row of the table holds that key."),
        "{page}"
    );
    assert_eq!(
        rows(&o)
            .await
            .into_iter()
            .map(|(key, version, _)| (key, version))
            .collect::<Vec<_>>(),
        [("1".to_owned(), 1), ("2".to_owned(), 1)]
    );
}

/// **A clear stays in its table and its agent**: clearing karl's `node`
/// leaves karl's `edge` rows and another agent's `node` rows standing.
///
/// A clear under a version no longer staged answers the staging moved.
/// Perturbation (measured 2026-12-14): drop the staging check from the
/// clear, and the clear under v1 lands.
///
/// Perturbation (measured 2026-12-14): drop the table from the clear's read
/// of the live rows (`table_name = $2` taken as `$2::text IS NOT NULL`), and
/// the rows read spell the `edge` row too, so the clear answers 409; drop
/// the rows-read check with it, and the clear writes a removal version of
/// the `edge` row (under the name `node`, which a read of `edge`'s live rows
/// alone does not see; its versions do).
#[tokio::test]
async fn a_clear_stays_in_its_table_and_its_agent() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    // A second version, node and edge, staged over the first for karl.
    let both = format!(
        "{NODES}
[[table]]
name = \"edge\"
key = \"id\"
[[table.column]]
name = \"id\"
type = \"integer\"
required = true
"
    );
    let schema_id = s.mint_key("sc").await.unwrap();
    let v2 = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(&o.bea, Target::Schema(&schema_id), schema::NEW)
        .await
        .unwrap();
    let wrote = s
        .new_schema(
            session_of(&s, &o.bea).await,
            &o.bea,
            &karl,
            &schema_id,
            "Nodes and edges",
            &v2,
            &both,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    stage(&s, &o.bea, &karl, &v2, Some(&v1)).await;
    // Another agent, bea operating it, Nodes staged for it.
    let (jane, _) = o.rig.register(&o.ada_session, "box-b", "jane").await;
    let granted = host::grant_add(&s, &o.bea, "operator", Some(&jane), None).await;
    assert!(granted.ok, "{}", granted.value);
    let jane_id: AgentId = jane.parse().unwrap();
    let jv = nodes_named(&s, &o.bea, &jane_id, "Nodes for jane").await;
    stage(&s, &o.bea, &jane_id, &jv, None).await;
    let rows_at =
        |agent: &str, table: &str| format!("/agents/{agent}/prepare/schema/tables/{table}/rows");
    for (agent, version, table, form) in [
        (&o.karl, &v2, "node", "&c_id=1&c_label=one"),
        (&o.karl, &v2, "edge", "&c_id=1"),
        (&jane, &jv, "node", "&c_id=1&c_label=one"),
    ] {
        let (status, _, body) = plain(
            &o,
            "POST",
            &rows_at(agent, table),
            Some(format!("staged={version}&row=&read=0{form}")),
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{agent} {table}: {body}");
    }
    let held = s.state_rows(&karl, "node").await.unwrap();
    assert_eq!(held.len(), 1);
    // A clear under the version a page showed before v2 was staged answers
    // the staging moved under the lock, and removes nothing.
    let first = s
        .state_first(&o.bea, Target::Agent(&o.karl), CLEAR)
        .await
        .unwrap();
    let wrote = s
        .clear_state_table(
            session_of(&s, &o.bea).await,
            &o.bea,
            &karl,
            &v1,
            "node",
            &rows_read(&held),
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, RowWrote::StagingMoved(Some(v2.clone())));
    assert_eq!(s.state_rows(&karl, "node").await.unwrap().len(), 1);
    let others = [
        (&karl, s.state_rows(&karl, "edge").await.unwrap()),
        (&jane_id, s.state_rows(&jane_id, "node").await.unwrap()),
    ];
    let at = format!("/agents/{}/prepare/schema/tables/node/clear", o.karl);
    let (status, _, body) = plain(
        &o,
        "POST",
        &at,
        Some(format!("staged={v2}&read={}", rows_read(&held))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(s.state_rows(&karl, "node").await.unwrap().is_empty());
    // Every other row keeps its one version: the clear wrote none for it,
    // under any table's name.
    for (agent, rows) in &others {
        assert_eq!(rows.len(), 1);
        let versions = s.state_row_versions(agent, &rows[0].row_id).await.unwrap();
        assert_eq!(versions.len(), 1, "{versions:?}");
        assert!(versions[0].value.is_some());
    }
}

/// A table `pair` keyed by `verb` then `kind`, both text and required,
/// beside `note`, optional text.
const PAIRS: &str = r#"[[table]]
name = "pair"
key = ["verb", "kind"]

[[table.column]]
name = "note"
type = "text"
required = false

[[table.column]]
name = "verb"
type = "text"
required = true

[[table.column]]
name = "kind"
type = "text"
required = true
"#;

/// **Rows of a two-column key are held under both columns**: two rows
/// sharing a verb land, each under the list of its two values in the key's
/// order, and a third holding a pair taken answers 409; the pane draws the
/// key's columns first, in the key's order.
///
/// Perturbation: spell a two-column key from its first column alone, and
/// the second row sharing the verb answers 409.
#[tokio::test]
async fn rows_of_a_two_column_key_are_held_under_both() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let schema_id = s.mint_key("sc").await.unwrap();
    let pairs = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(&o.bea, Target::Schema(&schema_id), schema::NEW)
        .await
        .unwrap();
    let wrote = s
        .new_schema(
            session_of(s, &o.bea).await,
            &o.bea,
            &karl,
            &schema_id,
            "Pairs",
            &pairs,
            PAIRS,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    stage(s, &o.bea, &karl, &pairs, Some(&v1)).await;
    let at = format!("/agents/{}/prepare/schema/tables/pair/rows", o.karl);
    for (verb, kind, want) in [
        ("go", "object", StatusCode::SEE_OTHER),
        ("go", "place", StatusCode::SEE_OTHER),
        ("go", "object", StatusCode::CONFLICT),
    ] {
        let form = row_form(
            &pairs,
            "",
            0,
            &[("verb", verb), ("kind", kind), ("note", "")],
        );
        let (status, _, page) = plain(&o, "POST", &at, Some(form), &o.bea_session).await;
        assert_eq!(status, want, "{verb} {kind}: {page}");
    }
    let held: Vec<String> = s
        .state_rows(&karl, "pair")
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.key)
        .collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert!(held.contains(&r#"["go","object"]"#.to_owned()), "{held:?}");
    assert!(held.contains(&r#"["go","place"]"#.to_owned()), "{held:?}");
    let (_, _, page) = plain(&o, "GET", &page_at(&o, &pairs, None), None, &o.bea_session).await;
    let rows_pane = pane(&page);
    let (verb, kind, note) = (
        rows_pane.find("name=\"c_verb\"").expect("verb"),
        rows_pane.find("name=\"c_kind\"").expect("kind"),
        rows_pane.find("name=\"c_note\"").expect("note"),
    );
    assert!(verb < kind && kind < note, "{rows_pane}");
}
