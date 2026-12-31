//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **The move's pane** (Spec 6.4, 7.9): Lay schema sends the
//! staged version's file once its named queries prove and keeps the answer,
//! the latest laid answer naming the version laid; Install state sends the
//! prompt, every head and each table of the version laid with its rows,
//! every row judged against that version before anything is sent; Install
//! state is switched off unless the config turns it on; each goes only to a
//! connection that stated `move`, and at version 8 the prompt's install is
//! judged on `install-state`'s line. Against the real listener and a fake
//! admin-con at the frame level. No test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::send_as;
use crate::agents_tests::Connector;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{FromClient, Principal, ToClient, VerbOutcome, capability};
use crate::page_words::decoded;
use crate::state_value::Shape;
use crate::store::audit::Target;
use crate::store::schema::{self, SchemaWrote, VersionSource};
use crate::store::state::PersonSource;
use crate::store::state_tests::{declare, save};
use crate::store::test_rows::session_of;
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::seed_why;
use crate::surfaces::prepare_move::{LAY_STALE, LAY_UNKEPT, why};
use crate::surfaces::tables::{INSTALL_STALE, INSTALL_UNCHECKED, INSTALL_UNKEPT};
use crate::verbs_tests::{Operated, operated_saying};

/// A schema whose one query proves.
pub(crate) const MOVED: &str = r#"about = "One node table, and the routes every laid schema declares."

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

[[table.column]]
name = "tags"
type = "json"
required = false

[[table]]
name = "routes"
key = "position"

[[table.column]]
name = "position"
type = "integer"
required = true

[[table.column]]
name = "caller_kind"
type = "text"
required = true

[[table.column]]
name = "caller"
type = "integer"
required = true

[[table.column]]
name = "loop"
type = "text"
required = true

[[table.column]]
name = "approved_by"
type = "text"
required = true

[[table.column]]
name = "approved_at"
type = "text"
required = true

[[query]]
name = "by_label"
sql = "SELECT id FROM node WHERE label = :label"
parameters = [{ name = "label", type = "text" }]
"#;

/// The same tables, its one query reading a table it does not declare.
const UNPROVED: &str = r#"[[table]]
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

[[table]]
name = "routes"
key = "position"

[[table.column]]
name = "position"
type = "integer"
required = true

[[table.column]]
name = "caller_kind"
type = "text"
required = true

[[table.column]]
name = "caller"
type = "integer"
required = true

[[table.column]]
name = "loop"
type = "text"
required = true

[[table.column]]
name = "approved_by"
type = "text"
required = true

[[table.column]]
name = "approved_at"
type = "text"
required = true

[[query]]
name = "nowhere"
sql = "SELECT 1 FROM elsewhere"
"#;

/// The save point the fake admin names.
const SAVED: &str = "0005-20261216T140000Z.save-point";

/// An operator's admin-con stating `move`, its ceiling the move's lines,
/// the agent at rest.
async fn rigged() -> Option<Operated> {
    rigged_with(
        &["show", "seed", "lay-schema", "install-state"],
        &[capability::PROMPT, capability::SEED, capability::MOVE],
    )
    .await
}

async fn rigged_with(ceiling: &[&str], capabilities: &[&str]) -> Option<Operated> {
    let o = operated_saying(ceiling, capabilities).await?;
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    Some(o)
}

/// The next frame admin-con receives, past any acknowledgement.
async fn next(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// No frame but acknowledgements reaches admin-con within its bound.
async fn nothing_asked(c: &mut Connector) {
    while let Some(frame) = c.recv().await {
        assert!(
            matches!(frame, ToClient::Ack { .. }),
            "a frame left the server: {frame:?}"
        );
    }
}

/// admin's answer to the ask `id` on `line`, at exit 0 where `kind` is a
/// success's.
fn answered(id: u64, line: &str, answer: serde_json::Value) -> FromClient {
    let ok = matches!(
        answer["kind"].as_str(),
        Some("schema_laid" | "state_seeded")
    );
    FromClient::Verb {
        id,
        outcome: Some(VerbOutcome {
            verb: line.into(),
            agent: "karl".into(),
            exit_code: Some(if ok { 0 } else { 1 }),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        }),
        error: None,
    }
}

/// `person` makes a template named `name` of `text`, staging nothing; its
/// version 1's identity.
pub(crate) async fn template(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
    text: &str,
) -> String {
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
            text,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    version_id
}

/// The page of rows as bea reads it on `app`, its Move pane open.
async fn page_on(o: &Operated, app: &axum::Router) -> String {
    read_as(
        o,
        app,
        &format!("/agents/{}/prepare/schema?move=open", o.karl),
    )
    .await
}

/// The page at `uri` as bea reads it on `app`.
async fn read_as(o: &Operated, app: &axum::Router, uri: &str) -> String {
    let (status, _, page) = send_as(app, "GET", uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The Seed button disabled with `why`, as the Prepare state page draws it.
fn seed_disabled(why: &str) -> String {
    format!(
        "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"state-seed-why\">Seed</button><span class=\"why\" id=\"state-seed-why\">{why}</span>"
    )
}

/// The records a person's asks wrote.
async fn records(o: &Operated) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE principal = 'person'")
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

/// An entry keyed `key` declared on karl and valued `value`, as text.
async fn entry(o: &Operated, key: &str, value: &str) {
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(s, &o.bea, &karl, key, Shape::Text).await;
    save(s, &o.bea, &karl, &entry, 0, value, PersonSource::Typed).await;
}

/// Every insert into the answer's table refused by a trigger, as a store
/// that cannot keep an answer refuses it: the lay's (`lay`) or the
/// install's.
async fn refusing(o: &Operated, lay: bool) {
    let pool = &o.rig.store().pool;
    sqlx::raw_sql(
        "CREATE FUNCTION wwt_refuse() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'refused for the test'; END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    let trigger = if lay {
        "CREATE TRIGGER wwt_refuse BEFORE INSERT ON schema_lay_answer \
         FOR EACH ROW EXECUTE FUNCTION wwt_refuse()"
    } else {
        "CREATE TRIGGER wwt_refuse BEFORE INSERT ON state_install_answer \
         FOR EACH ROW EXECUTE FUNCTION wwt_refuse()"
    };
    sqlx::raw_sql(trigger).execute(pool).await.unwrap();
}

/// Reading `state_install_answer` fails while writing it does: a policy
/// that raises on every row read, forced on the table's owner.
async fn unreadable(o: &Operated) {
    sqlx::raw_sql(
        "CREATE FUNCTION wwt_unreadable() RETURNS boolean LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'unreadable for the test'; END $$; \
         CREATE POLICY wwt_read ON state_install_answer FOR SELECT USING (wwt_unreadable()); \
         CREATE POLICY wwt_write ON state_install_answer FOR INSERT WITH CHECK (true); \
         ALTER TABLE state_install_answer ENABLE ROW LEVEL SECURITY; \
         ALTER TABLE state_install_answer FORCE ROW LEVEL SECURITY",
    )
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
}

/// The button `label` disabled with `why`, its reason's id `id`.
fn disabled(label: &str, id: &str, why: &str) -> String {
    format!(
        "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"{id}\">{label}</button><span class=\"why\" id=\"{id}\">{why}</span>"
    )
}

/// Lay schema's form.
fn form(read: &str, digest: &str) -> String {
    format!("staged={read}&digest={digest}")
}

/// Install state's form.
fn install_form(read: &str, digest: &str) -> String {
    format!("laid={read}&digest={digest}")
}

/// A row of `table` written as `value` straight into the store, judged by
/// `version_id`, as an older rule or a hand outside this server could have
/// left it: the store's own checks are its digest and length alone.
pub(crate) async fn row(o: &Operated, version_id: &str, table: &str, key: &str, value: &str) {
    let s = o.rig.store();
    let row_id = s.mint_key("sr").await.unwrap();
    let first = s.mint_key("au").await.unwrap();
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, $3, $4, $5, encode(sha256(convert_to($5, 'UTF8')), 'hex'), \
         octet_length($5), false, $6, 'typed', $7, $8)",
    )
    .bind(&row_id)
    .bind(&o.karl)
    .bind(table)
    .bind(key)
    .bind(value)
    .bind(version_id)
    .bind(&o.bea)
    .bind(&first)
    .execute(&s.pool)
    .await
    .unwrap();
}

/// **The one route an install needs** (Spec 7.9): an empty `routes`
/// refuses Install state, and a route not approved does too. The row is
/// written as Approve writes it, its source `approve` and bea its approver.
pub(crate) async fn approved_route(o: &Operated, version_id: &str) {
    let s = o.rig.store();
    let row_id = s.mint_key("sr").await.unwrap();
    let first = s.mint_key("au").await.unwrap();
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, 'routes', '0', $3, encode(sha256(convert_to($3, 'UTF8')), 'hex'), \
         octet_length($3), false, $4, 'approve', $5, $6)",
    )
    .bind(&row_id)
    .bind(&o.karl)
    .bind(route_row(o))
    .bind(version_id)
    .bind(&o.bea)
    .bind(&first)
    .execute(&s.pool)
    .await
    .unwrap();
}

/// The approved route's spelling, as Install state sends it.
pub(crate) fn route_row(o: &Operated) -> String {
    format!(
        r#"{{"position":0,"caller_kind":"uid","caller":1001,"loop":"main","approved_by":"{}","approved_at":"2026-12-17T01:02:03Z"}}"#,
        o.bea
    )
}

/// `routes`'s list as sent: the one approved route.
fn routes_sent(o: &Operated) -> String {
    format!("[{}]", route_row(o))
}

/// The version `version_id` recorded as laid on karl, as a lay's record
/// and its `schema_laid` answer leave it.
pub(crate) async fn laid(o: &Operated, version_id: &str) {
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let first = s.mint_key("au").await.unwrap();
    let text: String = sqlx::query_scalar("SELECT text FROM schema_version WHERE version_id = $1")
        .bind(version_id)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    s.schema_lay_record(
        &first,
        &karl,
        &o.bea,
        version_id,
        1,
        &sha256_hex(text.as_bytes()),
        text.len(),
    )
    .await
    .unwrap();
    s.schema_lay_answered(&first, false).await.unwrap();
}

/// **Lay schema sends the staged file once its queries prove, and keeps the
/// answer** (Spec 6.4, 7.9): none staged, a query that does not prove and
/// a file declaring no `routes` are each refused before any record, said beside a disabled button and
/// the query's sentence; a form not of the page's read is refused 409;
/// then the frame carries the file as saved, its number and its identity
/// as the origin, admin's `schema_laid` is kept beside the lay's record and
/// names the version laid; another version staged after is refused, since
/// a changed schema is a new agent.
///
/// Perturbations (each measured 2026-12-15): drop the proof's refusal in
/// `SchemaLay::new`, and the unproved file's button is not disabled for
/// its query; keep no answer in the lay's task, and the page names no
/// version laid. Measured 2026-12-31: let `move_view` take no notice of the
/// version laid, and the pane offers the lay after it was answered.
#[tokio::test]
async fn lay_schema_sends_the_staged_file_once_its_queries_prove() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let app = o.rig.app.clone();
    let uri = format!("/agents/{}/prepare/schema/lay", o.karl);
    let said = page_on(&o, &app).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::NONE_STAGED)),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &uri,
        Some(form("sv-0000000000000001", &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, why::NONE_STAGED)
    );

    let unproved = template(&s, &bea, &karl, "Unproved", UNPROVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &unproved, None).await;
    let said = page_on(&o, &app).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::UNPROVED)),
        "{said}"
    );
    assert!(
        said.contains("The query nowhere does not prove: "),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &uri,
        Some(form(&unproved, &sha256_hex(UNPROVED.as_bytes()))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(
        said.starts_with("The query nowhere does not prove: "),
        "{said}"
    );
    nothing_asked(&mut o.admin_con).await;

    // **A file declaring no `routes` is not laid**, the agent's lay
    // refusing it naming `routes`: template 1's first version, which the
    // agent's Spec writes, declares none.
    let first = crate::store::schema::TEMPLATE_1_VERSION;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, first, Some(&unproved)).await;
    let said = page_on(&o, &app).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::LAY_REFUSED)),
        "{said}"
    );
    assert!(
        said.contains("the schema file declares no routes table"),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &uri,
        Some(form(
            first,
            &sha256_hex(crate::schema_file::TEMPLATE_1.as_bytes()),
        )),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(
        said.starts_with("the schema file declares no routes table"),
        "{said}"
    );
    nothing_asked(&mut o.admin_con).await;

    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, Some(first)).await;
    let digest = sha256_hex(MOVED.as_bytes());
    let said = page_on(&o, &app).await;
    assert!(
        said.contains("<button type=\"submit\" class=\"verb\">Lay schema</button>"),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "Lay schema sends Moved v1 ({moved}), {} of 65,536 bytes, every named query proved.",
            MOVED.len()
        )),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &uri,
        Some(form(&moved, &"b".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!((status, said.as_str()), (StatusCode::CONFLICT, LAY_STALE));
    nothing_asked(&mut o.admin_con).await;

    let (posting, session, at, posted) = (
        app.clone(),
        o.bea_session.clone(),
        uri.clone(),
        form(&moved, &digest),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &at, Some(posted), &session).await });
    let laid_answer = |origin: &str, again: bool| {
        json!({
            "kind": "schema_laid",
            "sha256": digest,
            "bytes": MOVED.len(),
            "version": 1,
            "origin": origin,
            "again": again,
        })
    };
    let id = match next(&mut o.admin_con).await {
        ToClient::LaySchema {
            id,
            principal,
            sha256,
            version,
            origin,
            bytes,
        } => {
            assert_eq!(bytes.decode().unwrap(), MOVED.as_bytes());
            assert_eq!((sha256.as_str(), version), (digest.as_str(), 1));
            assert_eq!(origin, moved);
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == bea),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the lay, got {other:?}"),
    };
    o.admin_con
        .send(answered(id, "lay-schema", laid_answer(&moved, false)))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let said = decoded(&said);
    assert!(said.contains("Laid: Moved v1."), "{said}");
    assert!(
        said.contains(&format!("Laid: version 1 ({moved}), digest {digest}.")),
        "{said}"
    );
    for page in [said, page_on(&o, &app).await] {
        let held = disabled("Lay schema", "lay-why", why::LAID);
        assert!(page.contains(&held), "{page}");
        assert!(!page.contains("Lay schema sends"), "{page}");
    }
    let kept = s.schema_laid(&karl).await.unwrap().expect("a version laid");
    assert_eq!(
        (kept.version_id.as_str(), kept.sha256.as_str()),
        (moved.as_str(), digest.as_str())
    );
    let lays: Vec<(String, i64, String, String, i32)> = sqlx::query_as(
        "SELECT version_id, version, origin, sha256, bytes FROM schema_lay ORDER BY asked_at",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        lays[0],
        (
            moved.clone(),
            1,
            moved.clone(),
            digest.clone(),
            MOVED.len() as i32
        )
    );

    // **Another version staged is refused**: a changed schema is a new
    // agent. A staging is refused once a lay is answered, so the other
    // version is staged as one made while the lay was in flight leaves it.
    sqlx::query(
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(&o.karl)
    .bind(&unproved)
    .bind(&bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
    let said = page_on(&o, &app).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::LAID_OTHER)),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &uri,
        Some(form(&unproved, &sha256_hex(UNPROVED.as_bytes()))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, why::LAID_OTHER)
    );
    nothing_asked(&mut o.admin_con).await;
}

/// **Install state sends each table of the version laid with its rows,
/// judged first, and keeps the save point** (Spec 6.4, 7.9): switched off,
/// the pane says so and the route answers 403 with no record; on, none
/// laid is refused; then the frame carries the prompt and the table's rows
/// in the order of their keys, in their spelling under the laid version,
/// admin's `state_seeded` is checked against each entry sent and its save
/// point kept beside the install's record, which names the version laid
/// and the table's count of rows, never a value.
///
/// Perturbations (each measured 2026-12-15): drop the route's switch, and
/// the default server's post is judged (422) rather than refused 403; drop
/// the pane's switch, and the default page says no schema is laid rather
/// than switched off. Measured 2026-12-18: give the connection's
/// `record_outcome` no save point, and the answer's row is missing.
#[tokio::test]
async fn install_state_sends_the_laid_tables_rows_and_keeps_the_save_point() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let off = o.rig.app.clone();
    let on = o.rig.with_install_state();
    let uri = format!("/agents/{}/prepare/schema/install", o.karl);
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;

    let said = page_on(&o, &off).await;
    assert!(
        said.contains(&disabled("Install state", "install-why", why::SWITCHED_OFF)),
        "{said}"
    );
    let (status, _, said) = send_as(
        &off,
        "POST",
        &uri,
        Some(install_form(&moved, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, why::SWITCHED_OFF)
    );
    let said = page_on(&o, &on).await;
    assert!(
        said.contains(&disabled("Install state", "install-why", why::NOT_LAID)),
        "{said}"
    );
    let (status, _, said) = send_as(
        &on,
        "POST",
        &uri,
        Some(install_form(&moved, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, why::NOT_LAID)
    );
    nothing_asked(&mut o.admin_con).await;

    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    row(
        &o,
        &moved,
        "node",
        "2",
        r#"{"id":2,"label":"b","tags":{"x":1}}"#,
    )
    .await;
    row(&o, &moved, "node", "1", r#"{"id":1,"label":"a"}"#).await;
    let rows = r#"[{"id":1,"label":"a"},{"id":2,"label":"b","tags":{"x":1}}]"#;
    let frame = format!(
        r#"{{"prompt":"p","entries":[{{"key":"node","value":{rows}}},{{"key":"routes","value":{}}}]}}"#,
        routes_sent(&o)
    );
    let frame_sha = sha256_hex(frame.as_bytes());
    let said = page_on(&o, &on).await;
    assert!(
        said.contains("<button type=\"submit\" class=\"verb\">Install state</button>"),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "Install state sends the system prompt's version 1 and 2 entries, {} of 262,144 bytes.",
            frame.len()
        )),
        "{said}"
    );
    let (status, _, said) = send_as(
        &on,
        "POST",
        &uri,
        Some(install_form(&moved, &"b".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::CONFLICT, INSTALL_STALE)
    );
    nothing_asked(&mut o.admin_con).await;

    let (posting, session, at, posted) = (
        on.clone(),
        o.bea_session.clone(),
        uri.clone(),
        install_form(&moved, &frame_sha),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallState {
            id,
            principal,
            sha256,
            bytes,
        } => {
            assert_eq!(String::from_utf8(bytes.decode().unwrap()).unwrap(), frame);
            assert_eq!(sha256, frame_sha);
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == bea),
                "{principal:?}"
            );
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(answered(
            id,
            "install-state",
            json!({
                "kind": "state_seeded",
                "sha256": sha256_hex(b"p"),
                "bytes": 1,
                "save_point": SAVED,
                "entries": [
                    {"key": "node", "sha256": sha256_hex(rows.as_bytes()), "bytes": rows.len()},
                    {"key": "routes", "sha256": sha256_hex(routes_sent(&o).as_bytes()), "bytes": routes_sent(&o).len()},
                ],
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let said = decoded(&said);
    assert!(
        said.contains(&format!(
            "Installed: the system prompt's version 1 and 2 entries, save point {SAVED}."
        )),
        "{said}"
    );
    let installs: Vec<(String, i64, i32)> =
        sqlx::query_as("SELECT laid_version_id, prompt_version, entries FROM state_install")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(installs, [(moved.clone(), 1, 2)]);
    type EntryRow = (String, Option<String>, Option<i32>, String, i32);
    let entries: Vec<EntryRow> = sqlx::query_as(
        "SELECT key, entry_id, table_rows, sha256, bytes FROM state_install_entry ORDER BY ordinal",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [
            (
                "node".to_owned(),
                None,
                Some(2),
                sha256_hex(rows.as_bytes()),
                rows.len() as i32
            ),
            (
                "routes".to_owned(),
                None,
                Some(1),
                sha256_hex(routes_sent(&o).as_bytes()),
                routes_sent(&o).len() as i32
            )
        ]
    );
    // **Each row sent is kept by its place** (migration 0078): node's two
    // in the order of their keys, then routes's one.
    let sent: Vec<(String, i32, String, i64)> = sqlx::query_as(
        "SELECT i.table_name, i.place, r.key, i.row_version FROM state_install_row i \
         JOIN state_row r ON r.row_id = i.row_id AND r.version = i.row_version \
         ORDER BY i.table_name, i.place",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        sent,
        [
            ("node".to_owned(), 0, "1".to_owned(), 1),
            ("node".to_owned(), 1, "2".to_owned(), 1),
            ("routes".to_owned(), 0, "0".to_owned(), 1),
        ]
    );
    let answers: Vec<String> = sqlx::query_scalar("SELECT save_point FROM state_install_answer")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    assert_eq!(answers, [SAVED]);
}

/// **The rows an install sends are kept in a bounded count of statements**
/// (Spec 7.9, migration 0078): an install of a thousand rows writes its
/// record, each entry and every row sent in a count of statements that
/// does not grow with the rows, counted from sqlx's statement log up to
/// the frame, and keeps each row by its place.
///
/// Perturbation (measured 2026-12-17): write each row sent in a statement
/// of its own, and the install counts a thousand statements more.
#[tokio::test]
async fn an_install_keeps_its_rows_sent_in_a_bounded_count_of_statements() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    let uri = format!("/agents/{}/prepare/schema/install", o.karl);
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    // A thousand rows, keyed 1000 to 1999 so that the keys' order as text
    // is their order as numbers.
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         SELECT 'sr-' || lpad(to_hex(n), 16, '0'), 1, $1, 'node', n::text, v, \
         encode(sha256(convert_to(v, 'UTF8')), 'hex'), octet_length(v), false, $2, 'typed', \
         $3, 'au-' || lpad(to_hex(n), 16, '0') \
         FROM generate_series(1000, 1999) AS n, \
         LATERAL (SELECT '{\"id\":' || n || ',\"label\":\"a\"}' AS v) AS l",
    )
    .bind(&o.karl)
    .bind(&moved)
    .bind(&bea)
    .execute(&s.pool)
    .await
    .unwrap();
    let rows = format!(
        "[{}]",
        (1000..2000)
            .map(|n| format!(r#"{{"id":{n},"label":"a"}}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    let frame = format!(
        r#"{{"prompt":"p","entries":[{{"key":"node","value":{rows}}},{{"key":"routes","value":{}}}]}}"#,
        routes_sent(&o)
    );
    let logged = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(logged.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let (posting, session, posted) = (
        on.clone(),
        o.bea_session.clone(),
        install_form(&moved, &sha256_hex(frame.as_bytes())),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &uri, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallState { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    let text = String::from_utf8_lossy(&logged.0.lock().unwrap()).into_owned();
    let statements = text.lines().filter(|l| l.contains("sqlx::query")).count();
    println!("an install of 1001 rows ran {statements} statements up to its frame");
    assert!(statements > 0, "the statement log is read: {text}");
    assert!(statements <= 40, "{statements} statements for one install");
    o.admin_con
        .send(answered(
            id,
            "install-state",
            json!({
                "kind": "state_seeded",
                "sha256": sha256_hex(b"p"),
                "bytes": 1,
                "save_point": SAVED,
                "entries": [
                    {"key": "node", "sha256": sha256_hex(rows.as_bytes()), "bytes": rows.len()},
                    {"key": "routes", "sha256": sha256_hex(routes_sent(&o).as_bytes()), "bytes": routes_sent(&o).len()},
                ],
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let kept: Vec<(i64, i32, i32)> = sqlx::query_as(
        "SELECT count(*), min(i.place), max(i.place) FROM state_install_row i \
         JOIN state_row r ON r.row_id = i.row_id AND r.version = i.row_version \
         WHERE i.table_name = 'node' AND r.key = (1000 + i.place)::text",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(kept, [(1000, 0, 999)]);
}

/// **A row out of the laid schema is refused before anything is sent**
/// (Spec 7.9; the operator's ruling of 2026-12-15 at 03:37 UTC): a row
/// holding a column its table does not declare, and a row whose integer
/// passes 2^63 - 1, are each said with their table and key beside a
/// disabled Install state, and a post is refused 422 with no record and no
/// frame. A table whose entry passes 61,440 bytes waits for its parts, and
/// a staged version that is not the one laid is refused too.
///
/// Perturbations (each measured 2026-12-15): leave a refused row out of
/// the frame in `StateInstall::new` instead of refusing it, and the extra
/// column's row leaves Install state offered; read an `integer` column's
/// unsigned value as fitting in `judge_object`, and the row past 2^63 - 1
/// does too; drop the table's bound, and the long table is said refused
/// rather than waiting for its parts.
#[tokio::test]
async fn a_row_out_of_the_laid_schema_is_refused_before_anything_is_sent() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    let uri = format!("/agents/{}/prepare/schema/install", o.karl);
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    row(&o, &moved, "node", "1", r#"{"id":1,"label":"a"}"#).await;

    let refused = |key: &str, why: &str| {
        format!("The table node's row {key} does not fit the schema laid: {why}.")
    };
    let mut cases = vec![
        (
            "3",
            r#"{"id":3,"label":"c","colour":"red"}"#.to_owned(),
            refused("3", "colour: is not a column of the table node"),
        ),
        (
            "9223372036854775808",
            r#"{"id":9223372036854775808,"label":"d"}"#.to_owned(),
            refused(
                "9223372036854775808",
                "id: holds an integer from -2^63 to 2^63 - 1",
            ),
        ),
    ];
    for (key, value, said_why) in cases.drain(..) {
        let row_id: Option<String> = {
            row(&o, &moved, "node", key, &value).await;
            sqlx::query_scalar("SELECT row_id FROM state_row WHERE key = $1")
                .bind(key)
                .fetch_optional(&s.pool)
                .await
                .unwrap()
        };
        let said = page_on(&o, &on).await;
        assert!(
            said.contains(&disabled("Install state", "install-why", why::ROW_MISFIT)),
            "{said}"
        );
        assert!(said.contains(&said_why), "{said}");
        let (status, _, said) = send_as(
            &on,
            "POST",
            &uri,
            Some(install_form(&moved, &"a".repeat(64))),
            &o.bea_session,
        )
        .await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, said_why.as_str())
        );
        nothing_asked(&mut o.admin_con).await;
        // The row's removal, as its next version with no value.
        let row_id = row_id.expect("the row stands");
        let first = s.mint_key("au").await.unwrap();
        sqlx::query(
            "INSERT INTO state_row (row_id, version, agent_id, table_name, key, removed, \
             version_id, source, person_id, first_record) \
             VALUES ($1, 2, $2, 'node', $3, true, $4, 'typed', $5, $6)",
        )
        .bind(&row_id)
        .bind(&o.karl)
        .bind(key)
        .bind(&moved)
        .bind(&bea)
        .bind(&first)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    let said = page_on(&o, &on).await;
    assert!(
        said.contains("<button type=\"submit\" class=\"verb\">Install state</button>"),
        "{said}"
    );

    // **A table past an entry's bound waits for its parts.**
    let long = "x".repeat(20_000);
    for n in 2..6 {
        row(
            &o,
            &moved,
            "node",
            &n.to_string(),
            &format!(r#"{{"id":{n},"label":"{long}"}}"#),
        )
        .await;
    }
    let said = page_on(&o, &on).await;
    assert!(
        said.contains(&disabled(
            "Install state",
            "install-why",
            why::TABLE_PAST_BOUND
        )),
        "{said}"
    );
    assert!(said.contains("The table node is "), "{said}");

    // **The staged version must be the one laid.**
    let unproved = template(&s, &bea, &karl, "Other", UNPROVED).await;
    sqlx::query(
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(&o.karl)
    .bind(&unproved)
    .bind(&bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
    let said = page_on(&o, &on).await;
    assert!(
        said.contains(&disabled(
            "Install state",
            "install-why",
            why::STAGED_NOT_LAID
        )),
        "{said}"
    );
    let installs: i64 = sqlx::query_scalar("SELECT count(*) FROM state_install")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(installs, 0);
}

/// **The move goes only to a connection that stated `move`** (Spec 7.9,
/// 8): on a connection at version 7 the page says the appliance's admin is
/// older, and a lay that reaches the held ask is refused as outside what
/// the connection carries, nothing sent.
///
/// Perturbation (measured 2026-12-15): drop the `move` capability's check
/// in `connection_check`, and the lay is asked of the version 7
/// connection, the post answering past the server's wait rather than 403.
#[tokio::test]
async fn the_move_goes_only_to_a_connection_that_stated_move() {
    let Some(mut o) = rigged_with(
        &["show", "seed", "lay-schema", "install-state"],
        &[capability::PROMPT, capability::SEED],
    )
    .await
    else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    let app = o.rig.app.clone();
    let said = page_on(&o, &app).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::BEFORE_EIGHT)),
        "{said}"
    );
    let (status, _, said) = send_as(
        &app,
        "POST",
        &format!("/agents/{}/prepare/schema/lay", o.karl),
        Some(form(&moved, &sha256_hex(MOVED.as_bytes()))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    nothing_asked(&mut o.admin_con).await;
}

/// **At version 8 the prompt's install is judged on `install-state`'s
/// line** (Spec 7.9): admin-con runs it there, so a ceiling carrying `seed`
/// alone refuses it under the hold, nothing sent, and one carrying
/// `install-state` without `seed` sends it.
///
/// Perturbation (measured 2026-12-15): judge the install on `seed` at
/// every version, and the ceiling of `seed` alone sends it, the post
/// answering past the server's wait rather than 403.
#[tokio::test]
async fn at_version_8_the_prompts_install_is_judged_on_install_state() {
    for (ceiling, sent) in [
        (&["show", "seed"][..], false),
        (&["show", "install-state"][..], true),
    ] {
        let Some(mut o) = rigged_with(
            ceiling,
            &[capability::PROMPT, capability::SEED, capability::MOVE],
        )
        .await
        else {
            return;
        };
        let s = o.rig.store().clone();
        let karl: AgentId = o.karl.parse().unwrap();
        crate::store::system_prompt_tests::save(&s, &o.bea, &karl, 0, "p").await;
        let (app, session, at) = (
            o.rig.app.clone(),
            o.bea_session.clone(),
            format!("/agents/{}/prepare/prompt", o.karl),
        );
        let asked = tokio::spawn(async move {
            send_as(&app, "POST", &at, Some("version=1".to_owned()), &session).await
        });
        if sent {
            match next(&mut o.admin_con).await {
                ToClient::InstallPrompt { .. } => {}
                other => panic!("expected the prompt's install, got {other:?}"),
            }
            asked.abort();
        } else {
            let (status, _, said) = asked.await.unwrap();
            assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
            nothing_asked(&mut o.admin_con).await;
        }
    }
}

/// **A lay's answer out of what was sent is refused at the door** (Spec
/// 7.9; the contract's section 8.16): an answer naming another origin,
/// digest, length or version, or whose `again` is not a boolean, is the
/// connection's fault, and no version is kept as laid.
///
/// Perturbations (each measured 2026-12-15): leave the origin, the digest,
/// the length or the version out of the door's `schema_laid` check, or
/// take any `again`, and that answer is taken, no refusal reaching
/// admin-con.
#[tokio::test]
async fn a_laid_answer_out_of_what_was_sent_is_refused_at_the_door() {
    let digest = sha256_hex(MOVED.as_bytes());
    let base = json!({
        "kind": "schema_laid",
        "sha256": digest,
        "bytes": MOVED.len(),
        "version": 1,
        "again": false,
    });
    for (member, value) in [
        ("origin", json!("sv-ffffffffffffffff")),
        ("sha256", json!("f".repeat(64))),
        ("bytes", json!(MOVED.len() + 1)),
        ("version", json!(2)),
        ("again", json!("no")),
    ] {
        let Some(mut o) = rigged().await else {
            return;
        };
        let s = o.rig.store().clone();
        let karl: AgentId = o.karl.parse().unwrap();
        let bea = o.bea.clone();
        let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
        crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
        let (posting, session, at, posted) = (
            o.rig.app.clone(),
            o.bea_session.clone(),
            format!("/agents/{}/prepare/schema/lay", o.karl),
            form(&moved, &digest),
        );
        let asked =
            tokio::spawn(
                async move { send_as(&posting, "POST", &at, Some(posted), &session).await },
            );
        let id = match next(&mut o.admin_con).await {
            ToClient::LaySchema { id, .. } => id,
            other => panic!("{member}: expected the lay, got {other:?}"),
        };
        let mut answer = base.clone();
        answer["origin"] = json!(moved);
        answer[member] = value;
        o.admin_con.send(answered(id, "lay-schema", answer)).await;
        match next(&mut o.admin_con).await {
            ToClient::Refusal { .. } => {}
            other => panic!("{member}: expected the answer refused, got {other:?}"),
        }
        let (status, _, said) = asked.await.unwrap();
        assert_ne!(status, StatusCode::OK, "{member}: {said}");
        assert_eq!(s.schema_laid(&karl).await.unwrap(), None, "{member}");
        let answers: i64 = sqlx::query_scalar("SELECT count(*) FROM schema_lay_answer")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(answers, 0, "{member}");
    }
}

/// **A key names a laid table or a part of one** (Spec 7.9; the operator
/// contract's section 8.16): the table's name, or that name, a `.` and
/// digits, a leading zero among them; never another table's prefix, a name
/// with nothing or anything but digits after its `.`.
#[test]
fn a_key_names_a_table_or_a_part_of_one() {
    use crate::link::state_install::names_a_table;
    for (key, names) in [
        ("node", true),
        ("node.2", true),
        ("node.02", true),
        ("node.1", true),
        ("node.", false),
        ("node.x", false),
        ("node.2x", false),
        ("nodes", false),
        ("nod", false),
        ("edge.2", false),
    ] {
        assert_eq!(names_a_table(key, ["node", "other"]), names, "{key}");
    }
}

/// **Once a schema is laid, Seed waits for Install state's switch, and
/// never sends an entry named as a laid table or a part of one** (Spec
/// 7.9; the Planner's ruling of 2026-12-15 on #447): a seed replaces all
/// of state, the tables' rows among it, and the agent lands an entry keyed
/// by a laid table as that table's rows. Switched off, Seed is disabled
/// with its reason and its post refused 403; on, it is offered, and an
/// entry keyed `node` or `node.2` disables it and refuses its post 422;
/// each refusal with no record and nothing sent.
///
/// Perturbations (each measured 2026-12-15): drop the switch's check in
/// Seed's `prepared`, and the default server's Seed is not refused for
/// the switch; drop the table-name check, and the entry keyed by the
/// table is offered.
#[tokio::test]
async fn once_laid_seed_waits_for_the_switch_and_sends_no_table_named_entry() {
    for key in ["node", "node.2"] {
        let Some(mut o) = rigged().await else {
            return;
        };
        let s = o.rig.store().clone();
        let karl: AgentId = o.karl.parse().unwrap();
        let bea = o.bea.clone();
        let off = o.rig.app.clone();
        let on = o.rig.with_install_state();
        let prepare = format!("/agents/{}/loop?database=open", o.karl);
        let uri = format!("/agents/{}/prepare/seed", o.karl);
        let posted = format!("prompt=1&frame={}", "a".repeat(64));
        crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
        entry(&o, "k", "\"v\"").await;
        let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
        crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
        laid(&o, &moved).await;

        let said = read_as(&o, &off, &prepare).await;
        assert!(
            said.contains(&seed_disabled(seed_why::LAID_SWITCHED_OFF)),
            "{said}"
        );
        let before = records(&o).await;
        let (status, _, said) =
            send_as(&off, "POST", &uri, Some(posted.clone()), &o.bea_session).await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::FORBIDDEN, seed_why::LAID_SWITCHED_OFF)
        );
        assert_eq!(records(&o).await, before, "no record");
        let said = read_as(&o, &on, &prepare).await;
        assert!(
            said.contains("<button type=\"submit\" class=\"verb\">Seed</button>"),
            "{said}"
        );

        entry(&o, key, "\"[]\"").await;
        let said = read_as(&o, &on, &prepare).await;
        assert!(
            said.contains(&seed_disabled(seed_why::ENTRY_NAMES_TABLE)),
            "{key}: {said}"
        );
        let before = records(&o).await;
        let (status, _, said) = send_as(&on, "POST", &uri, Some(posted), &o.bea_session).await;
        assert_eq!(
            (status, said.as_str()),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                seed_why::ENTRY_NAMES_TABLE
            ),
            "{key}"
        );
        assert_eq!(records(&o).await, before, "{key}: no record");
        nothing_asked(&mut o.admin_con).await;
        let seeds: i64 = sqlx::query_scalar("SELECT count(*) FROM state_seed")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(seeds, 0, "{key}");
    }
}

/// **A person whose roles lack the move's lines is refused under the
/// hold** (Spec 2.13, 7.9): the grant is read on `lay-schema` and
/// `install-state`, never on `seed`, so with the operator narrowed to
/// 0066's fifteen both buttons are disabled with their grant's reason, and
/// each post that reaches the held ask is refused 403 with one refusal
/// record and nothing sent; Install state's grant is judged before the
/// form, so a stale form is 403 too, never 409 (CodeRabbit on #486).
///
/// Perturbation (measured 2026-12-15): read Install state's grant on
/// `seed`, and the install is sent. Measured 2026-12-20: judge Install
/// state's grant before the store's install on `show`, and the stale form
/// is answered 409.
#[tokio::test]
async fn a_person_without_the_moves_lines_is_refused_under_the_hold() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    sqlx::query(
        "UPDATE role SET verbs = array_remove(array_remove(verbs, 'lay-schema'), 'install-state'), \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let said = page_on(&o, &on).await;
    assert!(
        said.contains(&disabled("Lay schema", "lay-why", why::LAY_NOT_GRANTED)),
        "{said}"
    );
    assert!(
        said.contains(&disabled(
            "Install state",
            "install-why",
            why::INSTALL_NOT_GRANTED
        )),
        "{said}"
    );
    let before = records(&o).await;
    let (status, _, said) = send_as(
        &on,
        "POST",
        &format!("/agents/{}/prepare/schema/lay", o.karl),
        Some(form(&moved, &sha256_hex(MOVED.as_bytes()))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(records(&o).await, before + 1, "one refusal record");
    nothing_asked(&mut o.admin_con).await;

    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    let frame = format!(
        r#"{{"prompt":"p","entries":[{{"key":"node","value":[]}},{{"key":"routes","value":{}}}]}}"#,
        routes_sent(&o)
    );
    let before = records(&o).await;
    let (status, _, said) = send_as(
        &on,
        "POST",
        &format!("/agents/{}/prepare/schema/install", o.karl),
        Some(install_form(&moved, &sha256_hex(frame.as_bytes()))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(records(&o).await, before + 1, "one refusal record");
    nothing_asked(&mut o.admin_con).await;

    // A stale form is judged only once the grant is: 403, never 409.
    let before = records(&o).await;
    let (status, _, said) = send_as(
        &on,
        "POST",
        &format!("/agents/{}/prepare/schema/install", o.karl),
        Some(install_form(&moved, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, why::INSTALL_NOT_GRANTED)
    );
    assert_eq!(records(&o).await, before + 1, "one refusal record");
    nothing_asked(&mut o.admin_con).await;
}

/// **Install state's other refusals come before any record** (Spec 7.9):
/// an entry keyed by a laid table or a part of one, more than 32 entries,
/// a frame past 262,144 bytes and two rows holding one key are each said
/// beside a disabled Install state and refused 422 with their sentence, no
/// record and nothing sent.
///
/// Perturbation (measured 2026-12-15): drop the table-name check in
/// `StateInstall::new`, and the entry keyed `node.2` is offered.
#[tokio::test]
async fn install_states_other_refusals_come_before_any_record() {
    let big = format!("\"{}\"", "a".repeat(crate::state_value::WRITTEN_BOUND - 2));
    let names = |key: &str| {
        format!(
            "The entry {key} names a table of the schema laid, or a part of one; rename or retire it."
        )
    };
    let cases: [(&str, &'static str, String); 5] = [
        ("node", why::ENTRY_NAMES_TABLE, names("node")),
        ("node.2", why::ENTRY_NAMES_TABLE, names("node.2")),
        ("33", why::TOO_MANY, why::TOO_MANY.to_owned()),
        ("big", why::PAST_BOUND, why::PAST_BOUND.to_owned()),
        (
            "twice",
            why::ROW_MISFIT,
            crate::link::state_install::row_said("node", "1b", "another row holds its key"),
        ),
    ];
    for (case, why_said, body) in cases {
        let Some(mut o) = rigged().await else {
            return;
        };
        let s = o.rig.store().clone();
        let karl: AgentId = o.karl.parse().unwrap();
        let bea = o.bea.clone();
        let on = o.rig.with_install_state();
        crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
        let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
        crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
        laid(&o, &moved).await;
        approved_route(&o, &moved).await;
        match case {
            "33" => {
                for n in 0..32 {
                    entry(&o, &format!("k{n}"), "\"v\"").await;
                }
            }
            "big" => {
                for n in 0..5 {
                    entry(&o, &format!("k{n}"), &big).await;
                }
            }
            "twice" => {
                row(&o, &moved, "node", "1", r#"{"id":1,"label":"a"}"#).await;
                row(&o, &moved, "node", "1b", r#"{"id":1,"label":"b"}"#).await;
            }
            key => entry(&o, key, "\"[]\"").await,
        }
        let said = page_on(&o, &on).await;
        assert!(
            said.contains(&disabled("Install state", "install-why", why_said)),
            "{case}: {said}"
        );
        let before = records(&o).await;
        let (status, _, said) = send_as(
            &on,
            "POST",
            &format!("/agents/{}/prepare/schema/install", o.karl),
            Some(install_form(&moved, &"a".repeat(64))),
            &o.bea_session,
        )
        .await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, body.as_str()),
            "{case}"
        );
        assert_eq!(records(&o).await, before, "{case}: no record");
        nothing_asked(&mut o.admin_con).await;
    }
}

/// **Install state waits while a change is held** (Spec 6.4, 7.9): with
/// the version laid and staged, a change Claude Code made over a head it
/// did not read refuses Install state's post 409 with Seed's reason, before
/// the form is compared, no record and nothing sent.
///
/// Perturbation (measured 2026-12-15): answer the held change 422, and
/// the post's status is not the conflict.
#[tokio::test]
async fn install_state_waits_while_a_change_is_held() {
    use crate::store::state::FromClaude;
    use crate::store::state_tests::from_claude;
    let Some((mut o, _, turn_id)) = crate::prepare_tests::turned().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let (plan, _) = declare(&s, &bea, &karl, "plan", Shape::Object).await;
    save(
        &s,
        &bea,
        &karl,
        &plan,
        0,
        "{\"step\":1}",
        PersonSource::Typed,
    )
    .await;
    let FromClaude::Held(_) =
        from_claude(&s, &karl, &plan, 0, "{\"step\":2}", &turn_id, &bea).await
    else {
        panic!("held")
    };
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    laid(&o, &moved).await;
    let before = records(&o).await;
    let (status, _, said) = send_as(
        &on,
        "POST",
        &format!("/agents/{}/prepare/schema/install", o.karl),
        Some(install_form(&moved, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!((status, said.as_str()), (StatusCode::CONFLICT, why::HELD));
    assert_eq!(records(&o).await, before, "no record");
    nothing_asked(&mut o.admin_con).await;
}

/// **A staging of another version is refused once a lay is answered**
/// (Spec 6.4, 7.9): a staged version is replaceable only until then, since
/// a changed schema is a new agent; the staging from the data cycle's column
/// is refused 409 on its page, and the version laid stays staged.
///
/// Perturbation (measured 2026-12-15): drop the lay's check in
/// `stage_schema`, and the other version is staged.
#[tokio::test]
async fn a_staging_of_another_version_is_refused_once_a_lay_is_answered() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    let other = template(&s, &bea, &karl, "Other", UNPROVED).await;
    laid(&o, &moved).await;
    let (status, _, said) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/cycle/schema/stage", o.karl),
        Some(format!("version={other}&read={moved}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        decoded(&said).contains(&format!(
            "{moved} is laid on the agent, so no other version is staged"
        )),
        "{said}"
    );
    let staged = s.staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, moved);
}

/// **An answer this server cannot keep is said on the page** (Spec 7.9):
/// where the lay's answer cannot be written the page names no version
/// laid, so it says so and how to ask again; where an install's save point
/// cannot be written, it says that too; and where the save point was kept
/// but cannot be read back, it says it could not check, never that it was
/// not kept (CodeRabbit on #469).
///
/// Perturbations (each measured 2026-12-15): say nothing of an unkept lay
/// answer, and the page's outcome lacks the sentence; the same for an
/// install's save point. Measured 2026-12-18: read a failed read back as
/// unkept, and the unreadable install's page says it was not kept.
#[tokio::test]
async fn an_answer_this_server_cannot_keep_is_said_on_the_page() {
    // The lay.
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    refusing(&o, true).await;
    let digest = sha256_hex(MOVED.as_bytes());
    let (posting, session, at, posted) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        format!("/agents/{}/prepare/schema/lay", o.karl),
        form(&moved, &digest),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::LaySchema { id, .. } => id,
        other => panic!("expected the lay, got {other:?}"),
    };
    o.admin_con
        .send(answered(
            id,
            "lay-schema",
            json!({
                "kind": "schema_laid",
                "sha256": digest,
                "bytes": MOVED.len(),
                "version": 1,
                "origin": moved,
                "again": false,
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(decoded(&said).contains(LAY_UNKEPT), "{said}");
    assert_eq!(s.schema_laid(&karl).await.unwrap(), None);

    // The install.
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    refusing(&o, false).await;
    let frame = format!(
        r#"{{"prompt":"p","entries":[{{"key":"node","value":[]}},{{"key":"routes","value":{}}}]}}"#,
        routes_sent(&o)
    );
    let (session, at, posted) = (
        o.bea_session.clone(),
        format!("/agents/{}/prepare/schema/install", o.karl),
        install_form(&moved, &sha256_hex(frame.as_bytes())),
    );
    let asked =
        tokio::spawn(async move { send_as(&on, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallState { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(answered(
            id,
            "install-state",
            json!({
                "kind": "state_seeded",
                "sha256": sha256_hex(b"p"),
                "bytes": 1,
                "save_point": SAVED,
                "entries": [
                    {"key": "node", "sha256": sha256_hex(b"[]"), "bytes": 2},
                    {"key": "routes", "sha256": sha256_hex(routes_sent(&o).as_bytes()), "bytes": routes_sent(&o).len()},
                ],
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(decoded(&said).contains(INSTALL_UNKEPT), "{said}");

    // The install whose kept save point cannot be read back: kept, and
    // said as unchecked rather than as unkept.
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    laid(&o, &moved).await;
    approved_route(&o, &moved).await;
    unreadable(&o).await;
    let frame = format!(
        r#"{{"prompt":"p","entries":[{{"key":"node","value":[]}},{{"key":"routes","value":{}}}]}}"#,
        routes_sent(&o)
    );
    let (session, at, posted) = (
        o.bea_session.clone(),
        format!("/agents/{}/prepare/schema/install", o.karl),
        install_form(&moved, &sha256_hex(frame.as_bytes())),
    );
    let asked =
        tokio::spawn(async move { send_as(&on, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallState { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(answered(
            id,
            "install-state",
            json!({
                "kind": "state_seeded",
                "sha256": sha256_hex(b"p"),
                "bytes": 1,
                "save_point": SAVED,
                "entries": [
                    {"key": "node", "sha256": sha256_hex(b"[]"), "bytes": 2},
                    {"key": "routes", "sha256": sha256_hex(routes_sent(&o).as_bytes()), "bytes": routes_sent(&o).len()},
                ],
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(decoded(&said).contains(INSTALL_UNCHECKED), "{said}");
    assert!(!decoded(&said).contains(INSTALL_UNKEPT), "{said}");
    sqlx::raw_sql("ALTER TABLE state_install_answer NO FORCE ROW LEVEL SECURITY")
        .execute(&s.pool)
        .await
        .unwrap();
    let kept: Vec<String> = sqlx::query_scalar("SELECT save_point FROM state_install_answer")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    assert_eq!(kept, [SAVED]);
}

/// **The Move pane is read only when it is opened** (Spec 7.9): a draw of
/// the page proves no query and judges no row; closed, the pane
/// names the version laid and a link that opens it, and opened, or after a
/// move, it shows what each button would send.
///
/// Perturbation (measured 2026-12-15): read the pane open on every draw,
/// and the closed page offers Lay schema.
#[tokio::test]
async fn the_move_pane_is_read_only_when_it_is_opened() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
    let app = o.rig.app.clone();
    let closed = read_as(&o, &app, &format!("/agents/{}/prepare/schema", o.karl)).await;
    assert!(
        closed.contains(&format!(
            "<a href=\"/agents/{}/prepare/schema?move=open#move\" id=\"move-open\">Read the move</a>",
            o.karl
        )),
        "{closed}"
    );
    assert!(!closed.contains("Lay schema</button>"), "{closed}");
    assert!(!closed.contains("every named query proved"), "{closed}");
    let open = page_on(&o, &app).await;
    assert!(
        open.contains("<button type=\"submit\" class=\"verb\">Lay schema</button>"),
        "{open}"
    );
    assert!(open.contains("every named query proved"), "{open}");
    laid(&o, &moved).await;
    let closed = read_as(&o, &app, &format!("/agents/{}/prepare/schema", o.karl)).await;
    assert!(
        closed.contains(&format!("Laid: version 1 ({moved})")),
        "{closed}"
    );
}

/// The moved schema, and a table `note` its one named append names.
fn appended_schema() -> String {
    format!(
        "{MOVED}\n[[table]]\nname = \"note\"\nkey = \"id\"\n\n\
         [[table.column]]\nname = \"id\"\ntype = \"integer\"\nrequired = true\n\n\
         [[table.column]]\nname = \"origin\"\ntype = \"text\"\nrequired = true\n\n\
         [[table.column]]\nname = \"body\"\ntype = \"text\"\nrequired = true\n\n\
         [[append]]\nname = \"keep\"\ntable = \"note\"\n\
         binding = [{{ column = \"origin\", input = \"origin\" }}, {{ column = \"body\", input = \"received\" }}]\n"
    )
}

/// **A route at `position` of `kind` naming `caller`, approved by bea**,
/// written as Approve writes it.
async fn approved_route_at(o: &Operated, version_id: &str, position: i64, kind: &str) {
    let s = o.rig.store();
    let row_id = s.mint_key("sr").await.unwrap();
    let first = s.mint_key("au").await.unwrap();
    let value = format!(
        r#"{{"position":{position},"caller_kind":"{kind}","caller":{},"loop":"main","approved_by":"{}","approved_at":"2026-12-17T01:02:03Z"}}"#,
        3000 + position,
        o.bea
    );
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, 'routes', $3, $4, encode(sha256(convert_to($4, 'UTF8')), 'hex'), \
         octet_length($4), false, $5, 'approve', $6, $7)",
    )
    .bind(&row_id)
    .bind(&o.karl)
    .bind(position.to_string())
    .bind(&value)
    .bind(version_id)
    .bind(&o.bea)
    .bind(&first)
    .execute(&s.pool)
    .await
    .unwrap();
}

/// The row of `table` keyed `key` removed, as its next version with no
/// value.
async fn removed(o: &Operated, version_id: &str, table: &str, key: &str) {
    let s = o.rig.store();
    let (row_id, version): (String, i64) = sqlx::query_as(
        "SELECT row_id, max(version) FROM state_row WHERE table_name = $1 AND key = $2 \
         GROUP BY row_id",
    )
    .bind(table)
    .bind(key)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, removed, \
         version_id, source, person_id, first_record) \
         VALUES ($1, $2, $3, $4, $5, true, $6, 'typed', $7, $8)",
    )
    .bind(&row_id)
    .bind(version + 1)
    .bind(&o.karl)
    .bind(table)
    .bind(key)
    .bind(version_id)
    .bind(&o.bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
}

/// **The agent's refusals of a laying are said, and two of its checks run
/// before anything is sent** (Spec 6.4, 7.9; WeaverAgent's act S15-B at
/// `ea274ae2`, B4 #830 and B8 #829): a lay refused naming `routes`, and
/// naming a query by its place from 0, each in its sentence; a stored row
/// of an appended table whose `origin` is not `operator`, and a 17th
/// `group` route in the order sent, each refusing Install state before any
/// record, nothing sent; and an install refused by a check, said with the
/// table, the row by its key and the column.
///
/// Perturbations: drop the origin check from `StateInstall::new`, and the
/// row is sent; count group routes past 17, and the seventeenth is sent;
/// read a refusal's row from 1, and another key is named.
#[tokio::test]
async fn the_agents_laying_refusals_are_said_and_two_of_its_checks_run_first() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    let lay_uri = format!("/agents/{}/prepare/schema/lay", o.karl);
    let uri = format!("/agents/{}/prepare/schema/install", o.karl);
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let text = appended_schema();
    let version = template(&s, &bea, &karl, "Appended", &text).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &version, None).await;

    // **A lay refused naming `routes`, then a query by its place.**
    let column = format!("/agents/{}/cycle?open=schema", o.karl);
    let page = read_as(&o, &on, &column).await;
    assert!(
        page.contains(crate::surfaces::tables_refused::QUERY_FORMS),
        "{page}"
    );
    for (answer, expected) in [
        (
            json!({"kind": "schema_refused", "cause": "routes"}),
            crate::surfaces::tables_refused::ROUTES_REFUSED.to_owned(),
        ),
        (
            json!({"kind": "schema_refused", "cause": "grammar", "field": "query.0"}),
            "admin refused the schema on its reading of the query by_label".to_owned(),
        ),
        // **An agent that does not know the file's newer members.**
        (
            json!({"kind": "schema_refused", "cause": "grammar", "field": "write"}),
            "The agent is older than the template: it does not know prepared writes.".to_owned(),
        ),
    ] {
        let (posting, session, at, posted) = (
            on.clone(),
            o.bea_session.clone(),
            lay_uri.clone(),
            form(&version, &sha256_hex(text.as_bytes())),
        );
        let asked =
            tokio::spawn(
                async move { send_as(&posting, "POST", &at, Some(posted), &session).await },
            );
        let id = match next(&mut o.admin_con).await {
            ToClient::LaySchema { id, .. } => id,
            other => panic!("expected the lay, got {other:?}"),
        };
        o.admin_con.send(answered(id, "lay-schema", answer)).await;
        let (status, _, said) = asked.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{said}");
        assert!(decoded(&said).contains(&expected), "{said}");
    }

    // **The same from a connector older than the file**, whose own check
    // meets the member before the agent is asked.
    let (posting, session, at, posted) = (
        on.clone(),
        o.bea_session.clone(),
        lay_uri.clone(),
        form(&version, &sha256_hex(text.as_bytes())),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::LaySchema { id, .. } => id,
        other => panic!("expected the lay, got {other:?}"),
    };
    let older = "the lay_schema frame was malformed: the schema file is refused: UnknownField at \
                 table.2.access: is not a member the schema file's grammar holds; lay-schema did \
                 not run";
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: None,
            error: Some(crate::link::frames::VerbFault {
                kind: crate::link::frames::VerbFault::NOT_STARTED.into(),
                message: older.into(),
            }),
        })
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let older = "The agent is older than the template: it does not know a table's access.";
    assert!(decoded(&said).contains(older), "{said}");

    laid(&o, &version).await;
    approved_route(&o, &version).await;

    // **A stored row whose origin is not `operator`** refuses Install
    // state naming it, nothing sent.
    row(
        &o,
        &version,
        "note",
        "1",
        r#"{"id":1,"origin":"turn","body":"b"}"#,
    )
    .await;
    let origin_said = "The table note's row 1 does not fit the schema laid: origin: holds operator";
    let page = page_on(&o, &on).await;
    assert!(
        page.contains(&disabled("Install state", "install-why", why::ROW_MISFIT)),
        "{page}"
    );
    assert!(page.contains(origin_said), "{page}");
    let (status, _, said) = send_as(
        &on,
        "POST",
        &uri,
        Some(install_form(&version, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.starts_with(origin_said), "{said}");
    nothing_asked(&mut o.admin_con).await;
    removed(&o, &version, "note", "1").await;
    row(
        &o,
        &version,
        "note",
        "2",
        r#"{"id":2,"origin":"operator","body":"b"}"#,
    )
    .await;

    // **A 17th `group` route, in the order sent** (keys by their
    // spelling: 1, 10 to 17, then 2 to 9, so the seventeenth is 9),
    // refuses naming it, nothing sent.
    for position in 1..=17 {
        approved_route_at(&o, &version, position, "group").await;
    }
    let group_said =
        "The table routes's row 9 does not fit the schema laid: caller_kind: is a 17th group route";
    let page = page_on(&o, &on).await;
    assert!(page.contains(group_said), "{page}");
    let (status, _, said) = send_as(
        &on,
        "POST",
        &uri,
        Some(install_form(&version, &"a".repeat(64))),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.starts_with(group_said), "{said}");
    nothing_asked(&mut o.admin_con).await;
    let installs: i64 = sqlx::query_scalar("SELECT count(*) FROM state_install")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(installs, 0, "no install refused before sending is recorded");

    // **Sixteen pass, and admin's refusal by a check is said** with the
    // row's key at its place among the rows sent.
    removed(&o, &version, "routes", "17").await;
    let page = page_on(&o, &on).await;
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Install state</button>"),
        "{page}"
    );
    let digest = page
        .split("name=\"digest\" value=\"")
        .nth(2)
        .and_then(|rest| rest.get(..64))
        .expect("the install form's digest")
        .to_owned();
    let (posting, session, at, posted) = (
        on.clone(),
        o.bea_session.clone(),
        uri.clone(),
        install_form(&version, &digest),
    );
    let asked =
        tokio::spawn(async move { send_as(&posting, "POST", &at, Some(posted), &session).await });
    let id = match next(&mut o.admin_con).await {
        ToClient::InstallState { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(answered(
            id,
            "install-state",
            json!({"kind": "tables_refused", "cause": "check", "table": "routes", "row": 2, "check": "spelling", "column": "caller_kind"}),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let said = decoded(&said);
    assert!(
        said.contains(
            "admin refused the install: in the table routes, the row whose key is 10 (row 2, counted from 0) fails the check spelling, at the column caller_kind: a value is missing or not one its column admits."
        ),
        "{said}"
    );
}

/// **The grant of `lay-schema` is judged before the store's lay** (Spec
/// 7.9; #489): with the operator narrowed to lack the line, a lay with
/// nothing staged and a stale one are refused 403 with one refusal record
/// each, the answer saying the grant's lack and nothing of what the store
/// holds; nothing is asked.
///
/// Perturbation (measured 2026-12-20): judge the grant on `show`, a line
/// the operator holds, and the lay with nothing staged is answered 422.
#[tokio::test]
async fn the_grant_of_lay_schema_is_judged_before_the_lay() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    sqlx::query(
        "UPDATE role SET verbs = array_remove(verbs, 'lay-schema'), \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    for staged in [false, true] {
        if staged {
            crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
        }
        let before = records(&o).await;
        let (status, _, said) = send_as(
            &on,
            "POST",
            &format!("/agents/{}/prepare/schema/lay", o.karl),
            Some(form(&moved, &"a".repeat(64))),
            &o.bea_session,
        )
        .await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::FORBIDDEN, why::LAY_NOT_GRANTED),
            "staged {staged}"
        );
        assert_eq!(records(&o).await, before + 1, "one refusal record");
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **A table a rule fills is said where the State is read** (Spec 6.4, 6.5
/// and 7.9): with a version holding the agent's rule fixture laid, a stored
/// row under the rule's table does not stop Install state, which is offered
/// saying the table is left out, and the cycle's State lane says a rule
/// fills it.
///
/// Perturbations: send every table from `StateInstall::new`, and the stored
/// row refuses the install; drop `ruled` from the lane's source, and the
/// lane says no rows were sent.
#[tokio::test]
async fn a_rules_table_is_left_out_of_the_install_and_said() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let on = o.rig.with_install_state();
    crate::store::system_prompt_tests::save(&s, &bea, &karl, 0, "p").await;
    let text = format!("{MOVED}\n{}", weaver_link::examples::RULE);
    let version = template(&s, &bea, &karl, "Ruled", &text).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &version, None).await;
    laid(&o, &version).await;
    approved_route(&o, &version).await;
    row(&o, &version, "seen", "1", r#"{"id":1,"stale":true}"#).await;
    let page = page_on(&o, &on).await;
    assert!(
        page.contains("Left out, since the trace's rules fill them: seen."),
        "{page}"
    );
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Install state</button>"),
        "{page}"
    );
    let lane = read_as(&o, &on, &format!("/agents/{}/cycle", o.karl)).await;
    assert!(
        lane.contains(">seen</a>: <span class=\"absent\">absent</span>, filled by a rule from the trace, never at install"),
        "{lane}"
    );
    assert!(
        lane.contains(">notes</a>: <span class=\"absent\">absent</span>, no rows sent at install"),
        "{lane}"
    );
}
