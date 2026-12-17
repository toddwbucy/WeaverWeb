//! **The rows of `routes`, and approval** (Spec 6.4;
//! `src/surfaces/prepare_rows.rs`, `src/schema_file/fixed_rows.rs`): a
//! route is saved without its approval and refused naming its column where
//! a value is outside its check or an approval is typed; Approve, by a
//! person holding `operator`, writes the row's next version with the source
//! `approve`, the person's identity and the time; an edit saves the row
//! without it again; a person whose grant carries `seed` and no `operator`
//! role is refused with one record. On the verbs' rig (the agent `karl`,
//! `bea` holding `operator`, `cay` holding `observer`), against the real
//! router and store; no test reaches an agent. No name is a real one.

use axum::http::{HeaderMap, StatusCode, header};

use crate::admin_tests::send_as;
use crate::host;
use crate::loop_tests::decoded;
use crate::prepare_rows_tests::{prepared, row_form, stage};
use crate::store::audit::Target;
use crate::store::loop_object_tests::session_of;
use crate::store::schema::{self, SchemaWrote, VersionSource};
use crate::store::state_row::{APPROVE, RowSource, SAVE};
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::NOT_GRANTED;
use crate::surfaces::prepare_rows::{APPROVAL_SAID, NOT_AN_OPERATOR, ROUTES_ORDER_SAID};
use crate::verbs_tests::Operated;

pub(crate) use crate::link::service_transcript_tests::{ROUTED, appended};

/// `person` makes the template `Routed` from [`ROUTED`] and stages it over
/// `read`; its version's identity.
async fn staged_routes(s: &Store, person: &str, agent: &AgentId, read: &str) -> String {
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
            "Routed",
            &version_id,
            ROUTED,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    stage(s, person, agent, &version_id, Some(read)).await;
    version_id
}

async fn plain(
    o: &Operated,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(&o.rig.app, method, uri, form, session).await;
    (status, headers, decoded(&body))
}

fn route(position: &str, caller: &str, name: &str) -> [(&'static str, String); 4] {
    [
        ("position", position.to_owned()),
        ("caller_kind", "uid".to_owned()),
        ("caller", caller.to_owned()),
        ("loop", name.to_owned()),
    ]
}

async fn save(
    o: &Operated,
    session: &str,
    staged: &str,
    row: &str,
    read: i64,
    fields: &[(&str, String)],
) -> (StatusCode, HeaderMap, String) {
    let fields: Vec<(&str, &str)> = fields.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let at = format!("/agents/{}/prepare/schema/tables/routes/rows", o.karl);
    plain(
        o,
        "POST",
        &at,
        Some(row_form(staged, row, read, &fields)),
        session,
    )
    .await
}

async fn approve(
    o: &Operated,
    session: &str,
    staged: &str,
    row: &str,
    read: i64,
) -> (StatusCode, HeaderMap, String) {
    let at = format!(
        "/agents/{}/prepare/schema/tables/routes/rows/{row}/approve",
        o.karl
    );
    plain(
        o,
        "POST",
        &at,
        Some(format!("staged={staged}&read={read}")),
        session,
    )
    .await
}

fn row_of(headers: &HeaderMap) -> String {
    let at = headers[header::LOCATION].to_str().unwrap();
    at.split("&row=").nth(1).expect("a row").to_owned()
}

type Record = (String, Option<String>, Option<String>);

async fn records(o: &Operated) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_row' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **A route saved, refused, approved and edited**: each value's check
/// names its column; a typed approval is refused; Approve writes the next
/// version with the source `approve` and the person; a second press over
/// the same version answers 409; an edit leaves the row not approved.
#[tokio::test]
async fn a_route_is_approved_by_approve_alone_and_an_edit_clears_it() {
    let Some((o, v1, cay, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let routed = staged_routes(s, &o.bea, &karl, &v1).await;
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        &routed,
        "",
        0,
        &route("0", "1001", "main"),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = row_of(&headers);
    let versions = s.state_row_versions(&karl, &row).await.unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].source, RowSource::Typed);
    assert!(!versions[0].approval_stands());
    let page = format!(
        "/agents/{}/prepare/schema?version={routed}&table=0&row={row}",
        o.karl
    );
    let (status, _, body) = plain(&o, "GET", &page, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    for said in [
        ROUTES_ORDER_SAID,
        APPROVAL_SAID,
        "not approved",
        "Approve the row",
    ] {
        assert!(body.contains(said), "{said}");
    }
    assert!(
        !body.contains("name=\"c_approved_by\""),
        "no approval field"
    );
    assert!(
        body.contains("id=\"rows-warnings\"")
            && body.contains("1 of the table's 1 live rows is not approved"),
        "the pane warns of the row not approved"
    );

    // Each check names its column; a typed approval is refused.
    let mut typed = route("1", "1002", "main").to_vec();
    typed.push(("approved_by", "pe-0000000000000009".to_owned()));
    for (fields, column) in [
        (route("1", "4294967296", "main").to_vec(), "caller"),
        (route("-1", "1002", "main").to_vec(), "position"),
        (route("1", "1002", "Main").to_vec(), "loop"),
        (typed, "approved_by"),
    ] {
        let (status, _, body) = save(&o, &o.bea_session, &routed, "", 0, &fields).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{column}");
        assert!(body.contains(&format!("the column {column}")), "{column}");
    }

    // An observer's grant carries no seed.
    let (status, _, body) = approve(&o, &cay, &routed, &row, 1).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, NOT_GRANTED);

    let (status, _, body) = approve(&o, &o.bea_session, &routed, &row, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let versions = s.state_row_versions(&karl, &row).await.unwrap();
    let head = &versions[0];
    assert_eq!((head.version, head.source), (2, RowSource::Approve));
    assert!(head.approval_stands());
    let value: serde_json::Value = serde_json::from_str(head.value.as_deref().unwrap()).unwrap();
    assert_eq!(value["approved_by"], o.bea.as_str());
    assert_eq!(value["approved_at"].as_str().unwrap().len(), 20);
    assert_eq!(value["caller"], 1001);

    // A second press over the version read answers stale.
    let (status, _, _) = approve(&o, &o.bea_session, &routed, &row, 1).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // An edit saves the row without its approval.
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        &routed,
        &row,
        2,
        &route("0", "1001", "other"),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let versions = s.state_row_versions(&karl, &row).await.unwrap();
    assert_eq!(
        (versions[0].version, versions[0].source),
        (3, RowSource::Typed)
    );
    assert!(!versions[0].approval_stands());
    let value: serde_json::Value =
        serde_json::from_str(versions[0].value.as_deref().unwrap()).unwrap();
    assert!(value.get("approved_by").is_none());

    let approvals: Vec<Record> = records(&o)
        .await
        .into_iter()
        .filter(|r| r.0 == APPROVE)
        .collect();
    assert_eq!(
        approvals,
        [
            (APPROVE.to_owned(), None, Some(NOT_GRANTED.to_owned())),
            (APPROVE.to_owned(), None, None),
            (APPROVE.to_owned(), Some("ok".to_owned()), None),
        ],
        "the stale press is answered before any record, as a save's moved staging is"
    );
}

/// **Approve needs the `operator` role**, not `seed` alone: a person whose
/// role carries `seed` saves the route, is shown no Approve form, and is
/// refused its approval, 403 with one record, and nothing is written.
#[tokio::test]
async fn approve_needs_the_operator_role() {
    let Some((o, v1, cay, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let set = host::role_set(s, "observer", &["show".to_owned(), "seed".to_owned()], None).await;
    assert!(set.ok, "{}", set.value);
    let routed = staged_routes(s, &o.bea, &karl, &v1).await;
    let (status, headers, body) = save(&o, &cay, &routed, "", 0, &route("0", "1001", "main")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = row_of(&headers);
    let page = format!(
        "/agents/{}/prepare/schema?version={routed}&table=0&row={row}",
        o.karl
    );
    let (status, _, body) = plain(&o, "GET", &page, None, &cay).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("not approved"), "the row's approval is shown");
    assert!(
        !body.contains("Approve the row"),
        "no Approve form without the operator role"
    );
    let before = records(&o).await.len();
    let (status, _, body) = approve(&o, &cay, &routed, &row, 1).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, NOT_AN_OPERATOR);
    let after = records(&o).await;
    assert_eq!(after.len(), before + 1);
    assert_eq!(
        after.last().unwrap(),
        &(APPROVE.to_owned(), None, Some(NOT_AN_OPERATOR.to_owned()))
    );
    assert_eq!(s.state_row_versions(&karl, &row).await.unwrap().len(), 1);
    assert_eq!(
        records(&o).await.iter().filter(|r| r.0 == SAVE).count(),
        2,
        "the save's first record and outcome"
    );
}

/// A route of `kind` at `position`, naming the gid or uid `caller`.
fn route_of(kind: &str, position: i64) -> [(&'static str, String); 4] {
    [
        ("position", position.to_string()),
        ("caller_kind", kind.to_owned()),
        ("caller", (3000 + position).to_string()),
        ("loop", "main".to_owned()),
    ]
}

/// An import of `csv` into `table` of the version `staged`.
async fn import(o: &Operated, staged: &str, table: &str, csv: &str) -> (StatusCode, String) {
    let at = format!("/agents/{}/prepare/schema/tables/{table}/import", o.karl);
    let form = format!(
        "csv={}&staged={staged}",
        crate::prepare_rows_tests::encoded(csv)
    );
    let (status, _, body) = plain(o, "POST", &at, Some(form), &o.bea_session).await;
    (status, body)
}

/// A row of `table` keyed `key` and valued `value` straight into the store,
/// as a rule older than the save's could have left it.
async fn stored(o: &Operated, staged: &str, table: &str, key: &str, value: &str) {
    let s = o.rig.store();
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, $3, $4, $5, encode(sha256(convert_to($5, 'UTF8')), 'hex'), \
         octet_length($5), false, $6, 'typed', $7, $8)",
    )
    .bind(s.mint_key("sr").await.unwrap())
    .bind(&o.karl)
    .bind(table)
    .bind(key)
    .bind(value)
    .bind(staged)
    .bind(&o.bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
}

/// **An agent declares at most 16 `group` routes** (Spec 6.4; WeaverAgent
/// #829's `GROUP_ROUTES_BOUND` at `ea274ae2`): sixteen save, a seventeenth
/// is refused naming `caller_kind`, a `uid` route is not counted and an
/// edit of a `group` route is; an import is counted with the live rows it
/// leaves standing, refused at the line past the bound; a 17th stored
/// before the rule is warned of on the pane by its key.
///
/// Perturbations: count only the file's rows at an import, or let the
/// bound pass one more, and the seventeenth lands.
#[tokio::test]
async fn sixteen_group_routes_and_no_more_at_a_save_and_an_import() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let routed = staged_routes(s, &o.bea, &karl, &v1).await;
    let mut first = String::new();
    for position in 0..16 {
        let (status, headers, body) = save(
            &o,
            &o.bea_session,
            &routed,
            "",
            0,
            &route_of("group", position),
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{position}: {body}");
        if position == 0 {
            first = row_of(&headers);
        }
    }
    let (status, _, body) = save(&o, &o.bea_session, &routed, "", 0, &route_of("group", 16)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.contains("the column caller_kind is a 17th group route"),
        "{body}"
    );
    let (status, _, body) = save(&o, &o.bea_session, &routed, "", 0, &route_of("uid", 16)).await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "a uid route is not counted: {body}"
    );
    let mut edit = route_of("group", 0).to_vec();
    edit[2].1 = "4000".to_owned();
    let (status, _, body) = save(&o, &o.bea_session, &routed, &first, 1, &edit).await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "an edit of one of the 16: {body}"
    );

    let head = "position,caller_kind,caller,loop\n";
    let (status, body) = import(
        &o,
        &routed,
        "routes",
        &format!("{head}17,uid,1017,main\n18,group,3018,main\n"),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.contains("refused at line 3."),
        "the line past the bound: {body}"
    );
    assert!(body.contains("17th group route"), "{body}");
    let (status, body) = import(
        &o,
        &routed,
        "routes",
        &format!("{head}1,uid,1001,main\n18,group,3018,main\n"),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "a group route the file makes a uid one leaves room: {body}"
    );

    stored(
        &o,
        &routed,
        "routes",
        "19",
        r#"{"position":19,"caller_kind":"group","caller":3019,"loop":"main"}"#,
    )
    .await;
    let page = format!("/agents/{}/prepare/schema?version={routed}&table=0", o.karl);
    let (status, _, body) = plain(&o, "GET", &page, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("The row whose key is 9 is a 17th group route"),
        "the pane names the 17th in the order sent: {body}"
    );
}

/// **A row of a table a named append names holds `origin` `operator`**
/// (Spec 6.4; WeaverAgent's admin Spec section 4 at `ea274ae2`, the
/// Planner's answer of 2026-12-17 that the save writes it): a new row's
/// field reads `operator` beside the pane's note; a save or an import of
/// another origin is refused naming the column; a row stored before the
/// rule is warned of; a table no append names is left alone.
///
/// Perturbation: drop the origin check from `judge_saved`, and the row of
/// origin `turn` saves.
#[tokio::test]
async fn an_appended_tables_row_holds_origin_operator() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let schema_id = s.mint_key("sc").await.unwrap();
    let version = s.mint_key("sv").await.unwrap();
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
            "Appended",
            &version,
            &appended(),
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    stage(s, &o.bea, &karl, &version, Some(&v1)).await;

    let pane = format!(
        "/agents/{}/prepare/schema?version={version}&table=1",
        o.karl
    );
    let (status, _, body) = plain(&o, "GET", &pane, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(crate::surfaces::prepare_rows::ORIGIN_SAID),
        "{body}"
    );
    assert!(
        body.contains("name=\"c_origin\" class=\"mono\" value=\"operator\""),
        "a new row's origin reads operator: {body}"
    );
    let at = format!("/agents/{}/prepare/schema/tables/note/rows", o.karl);
    let note = |origin: &str| {
        row_form(
            &version,
            "",
            0,
            &[("id", "1"), ("origin", origin), ("body", "b")],
        )
    };
    let (status, _, body) = plain(&o, "POST", &at, Some(note("turn")), &o.bea_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("the column origin holds operator"), "{body}");
    let (status, _, body) = plain(&o, "POST", &at, Some(note("operator")), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, body) = import(&o, &version, "note", "id,origin,body\n2,,b\n3,turn,c\n").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("refused at line 2."), "{body}");
    let (status, body) = import(&o, &version, "note", "id,origin,body\n3,turn,c\n").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.contains("<dd class=\"mono\">origin</dd>") && body.contains("holds operator"),
        "{body}"
    );

    stored(
        &o,
        &version,
        "note",
        "4",
        r#"{"id":4,"origin":"turn","body":"d"}"#,
    )
    .await;
    let (status, _, body) = plain(&o, "GET", &pane, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("1 of the table's 2 live rows holds an origin other than operator"),
        "{body}"
    );
    // **A table no append names is left alone**: a route's form carries no
    // origin, and the routes pane says nothing of one.
    let routes_pane = format!(
        "/agents/{}/prepare/schema?version={version}&table=0",
        o.karl
    );
    let (_, _, body) = plain(&o, "GET", &routes_pane, None, &o.bea_session).await;
    assert!(
        !body.contains(crate::surfaces::prepare_rows::ORIGIN_SAID),
        "{body}"
    );
}

/// **Approve is offered on the values shown, and answers where it was
/// pressed**: a refused save's redraw draws the fields as typed and no
/// Approve beside them, since the head's values are not the ones shown,
/// while a plain read draws it; the agent page's Details column draws
/// Approve posting `back=loop`, a landed approval answers 303 to that page
/// at the row, a refused one draws that page again, and any other `back`
/// is refused 400.
///
/// Perturbations (measured 2026-12-17): drop the redraw's condition from
/// `may_approve`, and the stale save's redraw draws Approve; leave
/// `back=loop` out of the Approve form, and the Details column's form
/// carries none; send a landed approval to the Schema tab whatever the
/// form names, and the 303 names the Schema tab.
#[tokio::test]
async fn approve_is_offered_on_the_values_shown_and_answers_where_pressed() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let routed = staged_routes(s, &o.bea, &karl, &v1).await;
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        &routed,
        "",
        0,
        &route("0", "1001", "main"),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = row_of(&headers);
    let (status, _, body) = approve(&o, &o.bea_session, &routed, &row, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");

    // A save over the version the approval moved past is refused, and its
    // redraw draws what was typed with no Approve beside it.
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        &routed,
        &row,
        1,
        &route("0", "1001", "other"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("value=\"other\""), "the fields as typed");
    assert!(!body.contains("id=\"row-approve\""), "{body}");
    // A plain read of the row draws it.
    let page = format!(
        "/agents/{}/prepare/schema?version={routed}&table=0&row={row}",
        o.karl
    );
    let (status, _, body) = plain(&o, "GET", &page, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("id=\"row-approve\""), "{body}");

    // The Details column's Approve posts `back=loop`.
    let details = format!("/agents/{}/loop?rows=routes&row={row}", o.karl);
    let (status, _, body) = plain(&o, "GET", &details, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let form = body
        .split_once("id=\"row-approve\"")
        .and_then(|(_, rest)| rest.split_once("</form>"))
        .map(|(form, _)| form)
        .expect("the Details column's Approve");
    assert!(
        form.contains("<input type=\"hidden\" name=\"back\" value=\"loop\">"),
        "{form}"
    );
    assert!(
        form.contains("<input type=\"hidden\" name=\"read\" value=\"2\">"),
        "{form}"
    );

    let at = format!(
        "/agents/{}/prepare/schema/tables/routes/rows/{row}/approve",
        o.karl
    );
    let posted = |read: i64, back: &str| Some(format!("staged={routed}&read={read}&back={back}"));
    let (status, headers, body) = plain(&o, "POST", &at, posted(2, "loop"), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(headers[header::LOCATION], details.as_str());
    assert_eq!(
        s.state_row_versions(&karl, &row).await.unwrap()[0].version,
        3
    );
    // A refused approval draws the agent page again.
    let (status, _, body) = plain(&o, "POST", &at, posted(2, "loop"), &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("class=\"ring-grid\""), "{body}");
    assert!(body.contains("id=\"rows-outcome\""), "{body}");
    // Any other way back refuses the form.
    let (status, _, _) = plain(&o, "POST", &at, posted(3, "elsewhere"), &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        s.state_row_versions(&karl, &row).await.unwrap().len(),
        3,
        "nothing written by the refusals"
    );
}
