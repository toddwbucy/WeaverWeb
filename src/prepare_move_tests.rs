//! conforms: web-the-move-is-asked-from-the-schemas-page
//!
//! **The move on the schema's page** (Spec 6.4, 7.9): Lay schema sends the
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
use crate::loop_tests::decoded;
use crate::store::audit::Target;
use crate::store::loop_object_tests::session_of;
use crate::store::schema::{self, SchemaWrote, VersionSource};
use crate::store::{AgentId, Store};
use crate::surfaces::prepare_move::{INSTALL_STALE, LAY_STALE, why};
use crate::verbs_tests::{Operated, operated_saying};

/// A schema whose one query proves.
const MOVED: &str = r#"about = "One node table."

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
async fn template(s: &Store, person: &str, agent: &AgentId, name: &str, text: &str) -> String {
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

/// The schema page as bea reads it on `app`.
async fn page_on(o: &Operated, app: &axum::Router) -> String {
    let (status, _, page) = send_as(
        app,
        "GET",
        &format!("/agents/{}/prepare/schema", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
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
async fn row(o: &Operated, version_id: &str, table: &str, key: &str, value: &str) {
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

/// The version `version_id` recorded as laid on karl, as a lay's record
/// and its `schema_laid` answer leave it.
async fn laid(o: &Operated, version_id: &str) {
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
/// answer** (Spec 6.4, 7.9): none staged and a query that does not prove
/// are each refused before any record, said beside a disabled button and
/// the query's sentence; a form not of the page's read is refused 409;
/// then the frame carries the file as saved, its number and its identity
/// as the origin, admin's `schema_laid` is kept beside the lay's record and
/// names the version laid; another version staged after is refused, since
/// a changed schema is a new agent.
///
/// Perturbations (each measured 2026-12-15): drop the proof's refusal in
/// `SchemaLay::new`, and the unproved file's button is not disabled for
/// its query; keep no answer in the lay's task, and the page names no
/// version laid.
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

    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, Some(&unproved)).await;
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
    // agent.
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &unproved, Some(&moved)).await;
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
/// than switched off; keep no save point in the install's task, and the
/// answer's row is missing.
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
    let frame = format!(r#"{{"prompt":"p","entries":[{{"key":"node","value":{rows}}}]}}"#);
    let frame_sha = sha256_hex(frame.as_bytes());
    let said = page_on(&o, &on).await;
    assert!(
        said.contains("<button type=\"submit\" class=\"verb\">Install state</button>"),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "Install state sends the system prompt's version 1 and 1 entry, {} of 262,144 bytes.",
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
                "entries": [{"key": "node", "sha256": sha256_hex(rows.as_bytes()), "bytes": rows.len()}],
            }),
        ))
        .await;
    let (status, _, said) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    let said = decoded(&said);
    assert!(
        said.contains(&format!(
            "Installed: the system prompt's version 1 and 1 entry, save point {SAVED}."
        )),
        "{said}"
    );
    let installs: Vec<(String, i64, i32)> =
        sqlx::query_as("SELECT laid_version_id, prompt_version, entries FROM state_install")
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(installs, [(moved.clone(), 1, 1)]);
    type EntryRow = (String, Option<String>, Option<i32>, String, i32);
    let entries: Vec<EntryRow> = sqlx::query_as(
        "SELECT key, entry_id, table_rows, sha256, bytes FROM state_install_entry ORDER BY ordinal",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [(
            "node".to_owned(),
            None,
            Some(2),
            sha256_hex(rows.as_bytes()),
            rows.len() as i32
        )]
    );
    let answers: Vec<String> = sqlx::query_scalar("SELECT save_point FROM state_install_answer")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    assert_eq!(answers, [SAVED]);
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

/// **A lay's answer naming another origin is refused at the door** (Spec
/// 7.9; the contract's section 8.16): the answer is the connection's fault,
/// and no version is kept as laid.
///
/// Perturbation (measured 2026-12-15): leave the origin out of the door's
/// `schema_laid` check, and the answer is taken, no refusal reaching
/// admin-con.
#[tokio::test]
async fn a_laid_answer_naming_another_origin_is_refused_at_the_door() {
    let Some(mut o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    let moved = template(&s, &bea, &karl, "Moved", MOVED).await;
    crate::prepare_rows_tests::stage(&s, &bea, &karl, &moved, None).await;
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
                "origin": "sv-ffffffffffffffff",
                "again": false,
            }),
        ))
        .await;
    match next(&mut o.admin_con).await {
        ToClient::Refusal { .. } => {}
        other => panic!("expected the answer refused, got {other:?}"),
    }
    let (status, _, said) = asked.await.unwrap();
    assert_ne!(status, StatusCode::OK, "{said}");
    assert_eq!(s.schema_laid(&karl).await.unwrap(), None);
    let answers: i64 = sqlx::query_scalar("SELECT count(*) FROM schema_lay_answer")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(answers, 0);
}
