//! conforms: web-the-workbench-starts-an-agent-with-a-route-a-person-approved
//!
//! What a new agent starts with (Spec 6.6), against the real listener, a
//! fake admin-con and a fake gate-con. No test reaches an agent.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::form;
use crate::agents_tests::Connector;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{ToClient, capability};
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::state_row::{RowSource, StateRow};
use crate::store::system_prompt::shipped_default;
use crate::surfaces::prepare_move::INSTALL_ACTION;
use crate::verbs_tests::{Operated, dial_gate, operated_saying};
use crate::workbench_build_tests::read_again;
use crate::workbench_load_tests::{field, laid, looped, nothing_asked, posted, said};
use crate::workbench_tests::{drawn, open_step};

const CEILING: [&str; 7] = [
    "show",
    "seed",
    "lay-schema",
    "install-loop",
    "install-state",
    "validate",
    "load",
];

/// The save point the fake admin names.
const SAVED: &str = "0001-20261228T140000Z.save-point";

/// karl with Basic laid and the library's first loop installed.
async fn installed() -> Option<(Operated, String, AgentId)> {
    let states = [capability::LOOP, capability::NAMED, capability::MOVE];
    let mut o = operated_saying(&CEILING, &states).await?;
    let (setup, karl) = laid(&mut o).await;
    looped(&mut o, &setup).await;
    Some((o, setup, karl))
}

async fn page(o: &Operated, setup: &str) -> String {
    let at = format!("/workbench/make/{setup}");
    decoded(&drawn(&o.rig.app, &at, &o.ada_session).await)
}

/// The screen's press, its form as the page holds it but for `uid`.
fn press(
    o: &Operated,
    setup: &str,
    page: &str,
    prompt: &str,
    uid: &str,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (laid, read) = (field(page, "laid"), field(page, "read"));
    let fields = form(&[
        ("laid", laid.as_str()),
        ("read", read.as_str()),
        ("prompt", prompt),
        ("uid", uid),
    ]);
    posted(o, format!("/workbench/make/{setup}/start"), fields)
}

/// The next install of the state admin-con is asked: its id and its frame.
async fn install_taken(o: &mut Operated) -> (u64, Value) {
    loop {
        match o.admin_con.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(ToClient::InstallState {
                id, sha256, bytes, ..
            }) => {
                let bytes = bytes.decode().unwrap();
                assert_eq!(sha256, sha256_hex(&bytes));
                return (id, serde_json::from_slice(&bytes).unwrap());
            }
            other => panic!("expected the install of the state, got {other:?}"),
        }
    }
}

async fn routes(o: &Operated, karl: &AgentId) -> Vec<StateRow> {
    o.rig.store().state_rows(karl, "routes").await.unwrap()
}

/// How many records of `action` stand with the outcome `ok`.
async fn landed(o: &Operated, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE action = $1 AND outcome = 'ok'")
        .bind(action)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

/// **A new agent starts with a route a person approved** (Spec 6.6): with
/// the loop installed Load opens on what the agent starts with, its button
/// held until gate-con is connected; the number gate-con states stands on
/// the screen, and a press naming another is refused with nothing written;
/// so is one of a person who holds no `operator`. One press then saves the
/// prompt, writes the route, approves it under the person's name and asks
/// one install carrying all three; admin's refusal is drawn, and the next
/// press writes nothing twice. Once it landed the step offers the load, and
/// a page left open from before asks nothing over the state that stands.
///
/// Perturbations (each measured 2026-12-28): in `start::pressing`, drop the
/// stated number's check, and the other number is written; drop the role's
/// check, and the refusal leaves no record; in `route_approved`, leave the
/// approval out, and the install is refused before it is asked; drop the
/// reuse of an approved route, and the second press writes more versions;
/// drop the check of a state that stands, and the page left open asks again;
/// in `Past::read`, take the state as standing, and Load opens with no
/// route written; in `start::stage`, drop the wait for gate-con, and the
/// button is offered with no number.
#[tokio::test]
async fn a_new_agent_starts_with_a_route_a_person_approved() {
    let Some((mut o, setup, karl)) = installed().await else {
        return;
    };
    let s = o.rig.store().clone();
    let ada = o.ada_session.clone();
    let app = o.rig.app.clone();

    let drawn_first = page(&o, &setup).await;
    assert_eq!(open_step(&drawn_first), "Load", "{drawn_first}");
    assert!(
        drawn_first.contains("Waiting for gate-con"),
        "{drawn_first}"
    );
    assert!(!drawn_first.contains(r#"name="uid""#), "{drawn_first}");
    let (status, to, body) = read_again(&app, &setup, &ada, "start").await;
    assert_eq!((status, to), (StatusCode::OK, None), "{body}");
    assert!(body.contains("Waiting for gate-con"), "{body}");
    let (status, _, body) = press(&o, &setup, &drawn_first, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let mut gate = Connector::dial_gate_as(&o.gate_config, 4242).await;
    assert!(matches!(
        gate.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let mut led = None;
    for _ in 0..100 {
        (_, led, _) = read_again(&app, &setup, &ada, "start").await;
        if led.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(led, Some(format!("/workbench/make/{setup}")));
    let shown = page(&o, &setup).await;
    assert_eq!(field(&shown, "uid"), "4242");
    assert!(
        shown.contains(r#"class="primary">Approve and install</button>"#),
        "{shown}"
    );
    assert!(shown.contains(shipped_default()), "{shown}");

    let (status, _, body) = press(&o, &setup, &shown, "p", "4243").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("is not the one this page showed"), "{body}");

    // Every verb the press takes, and no operator role.
    let removed = crate::host::grant_remove(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let verbs: Vec<String> = CEILING.iter().map(|v| (*v).to_owned()).collect();
    let set = crate::host::role_set(&s, "observer", &verbs, None).await;
    assert!(set.ok, "{}", set.value);
    let added = crate::host::grant_add(&s, &o.ada, "observer", Some(&o.karl), None).await;
    assert!(added.ok, "{}", added.value);
    let held = page(&o, &setup).await;
    assert!(held.contains("needs the operator role on it"), "{held}");
    let (status, _, body) = press(&o, &setup, &shown, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("needs the operator role"), "{body}");
    let refusals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit WHERE action = $1 AND refusal IS NOT NULL")
            .bind(INSTALL_ACTION)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(refusals, 1, "one record of the one refusal");
    let added = crate::host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(added.ok, "{}", added.value);
    nothing_asked(&mut o).await;
    assert!(routes(&o, &karl).await.is_empty());
    assert!(s.system_prompt_latest(&karl).await.unwrap().is_none());

    let prompt = "You are karl.\nBe brief.";
    let pressed = press(&o, &setup, &shown, "You are karl.\r\nBe brief.", "4242");
    let (id, frame) = install_taken(&mut o).await;
    let rows = routes(&o, &karl).await;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].version, rows[0].source), (2, RowSource::Approve));
    assert!(rows[0].approval_stands());
    let route: Value = serde_json::from_str(rows[0].value.as_deref().unwrap()).unwrap();
    let approved_at = route["approved_at"].clone();
    assert_eq!(
        route,
        json!({"position": 1, "caller_kind": "uid", "caller": 4242, "loop": "default",
               "approved_by": o.ada, "approved_at": approved_at})
    );
    assert_eq!(frame["prompt"], prompt);
    let sent = rows[0].value.clone().unwrap();
    let entries = frame["entries"].as_array().unwrap();
    let of = |key: &str| entries.iter().find(|e| e["key"] == key).unwrap()["value"].clone();
    assert_eq!(of("routes"), json!([route]));
    assert_eq!(of("entries"), json!([]));
    let refusal = json!({"kind": "agent_running"});
    o.admin_con
        .send(said(id, "install-state", refusal, 1))
        .await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("agent_running"), "{body}");
    assert!(
        body.contains("then press Approve and install again"),
        "{body}"
    );
    let again = page(&o, &setup).await;
    assert!(again.contains("Approve and install"), "{again}");
    assert!(again.contains(prompt), "{again}");

    // The page a refusal left as it was names the version before the prompt
    // it saved: an edit made there is the next one, and is not refused.
    let prompt = "You are karl.\nBe very brief.";
    let pressed = press(&o, &setup, &shown, prompt, "4242");
    let (id, frame) = install_taken(&mut o).await;
    assert_eq!(frame["prompt"], prompt);
    let kept: Vec<Value> = [("entries", "[]".to_owned()), ("routes", format!("[{sent}]"))]
        .iter()
        .map(|(key, rows)| {
            json!({"key": key, "sha256": sha256_hex(rows.as_bytes()), "bytes": rows.len()})
        })
        .collect();
    let done = json!({"kind": "state_seeded", "sha256": sha256_hex(prompt.as_bytes()),
                      "bytes": prompt.len(), "save_point": SAVED, "entries": kept});
    o.admin_con.send(said(id, "install-state", done, 0)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(routes(&o, &karl).await[0].version, 2);
    for (action, times) in [
        ("system prompt save", 2),
        ("state row save", 1),
        ("state row approve", 1),
        ("install-state", 1),
    ] {
        assert_eq!(landed(&o, action).await, times, "{action}");
    }
    let load = page(&o, &setup).await;
    assert_eq!(open_step(&load), "Load");
    assert!(
        load.contains(r#"class="primary">Validate and load</button>"#),
        "{load}"
    );

    // The page left open from before presses again: it would replace all the
    // agent remembers.
    let (status, _, body) = press(&o, &setup, &again, prompt, "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("would replace all it remembers"), "{body}");
    nothing_asked(&mut o).await;
}

/// **An older gate-con states no number, and the person types it** (Spec
/// 6.6): the screen asks for it, a word that is no number is refused with
/// nothing written, and the number typed is the route's. Another number
/// typed after a refused install is a new version, approved again. An agent
/// whose `routes` holds another row is led to Prepare state, and nothing is
/// written over it.
///
/// Perturbations (each measured 2026-12-28): in `start::pressed`, take a word
/// that is no number as 0, and it is written; in `route_approved`, hold any
/// approved route as the one shown, and the first number stays; in
/// `start::pressing`, drop the other routes' check, and the press goes on.
#[tokio::test]
async fn the_number_an_older_gate_con_does_not_state_is_typed() {
    let Some((mut o, setup, karl)) = installed().await else {
        return;
    };
    let _gate = dial_gate(&o).await;
    let mut shown = page(&o, &setup).await;
    for _ in 0..100 {
        if shown.contains(r#"id="start-uid""#) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        shown = page(&o, &setup).await;
    }
    assert!(shown.contains(r#"id="start-uid""#), "{shown}");
    let (status, _, body) = press(&o, &setup, &shown, "p", "gate").await.unwrap();
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(routes(&o, &karl).await.is_empty());

    for (uid, version) in [("7001", 2), ("7002", 4)] {
        let shown = page(&o, &setup).await;
        let pressed = press(&o, &setup, &shown, "p", uid);
        let (id, _) = install_taken(&mut o).await;
        let row = &routes(&o, &karl).await[0];
        assert_eq!(row.version, version);
        assert!(row.approval_stands());
        let route: Value = serde_json::from_str(row.value.as_deref().unwrap()).unwrap();
        assert_eq!(route["caller"].to_string(), uid);
        let refusal = json!({"kind": "agent_running"});
        o.admin_con
            .send(said(id, "install-state", refusal, 1))
            .await;
        assert_eq!(pressed.await.unwrap().0, StatusCode::CONFLICT);
    }

    sqlx::query(
        "INSERT INTO state_row SELECT 'sr-00000000000000ff', 1, agent_id, table_name, '2', \
         value, sha256, bytes, removed, version_id, 'typed', import_id, person_id, \
         first_record, saved_at FROM state_row WHERE agent_id = $1 AND version = 1",
    )
    .bind(karl.as_str())
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let shown = page(&o, &setup).await;
    assert!(shown.contains("hold more than the first one"), "{shown}");
    let (status, _, body) = press(&o, &setup, &shown, "p", "7003").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("hold more than the first one"), "{body}");
    nothing_asked(&mut o).await;
}

/// **A press over what moved since the page was read writes nothing** (Spec
/// 6.6): a prompt another person saved after it, a staged schema that is not
/// the one laid, and an agent that has loaded once, whose step offers the
/// load alone. What another person saved is drawn on the next page.
///
/// Perturbations (each measured 2026-12-28): in `start::prompt_saved`, read any
/// newer prompt as the person's own, and the other person's is written over;
/// in `start::pressing`, drop the staged schema's check, and the prompt is
/// saved before the row is refused; in `Store::state_stands`, read the
/// install's record alone, and an agent that has loaded is offered the
/// screen again.
#[tokio::test]
async fn a_press_over_what_moved_since_writes_nothing() {
    let Some((mut o, setup, karl)) = installed().await else {
        return;
    };
    let pool = o.rig.store().pool.clone();
    let _gate = Connector::dial_gate_as(&o.gate_config, 4242).await;
    let mut shown = page(&o, &setup).await;
    for _ in 0..100 {
        if shown.contains("gate-con's own") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        shown = page(&o, &setup).await;
    }
    let theirs = "bea's words";
    sqlx::query(
        "INSERT INTO system_prompt (draft_id, agent_id, version, text, sha256, bytes, person_id, \
         first_record) VALUES ('sp-00000000000000ff', $1, 1, $2, $3, $4, $5, \
         'au-00000000000000ff')",
    )
    .bind(karl.as_str())
    .bind(theirs)
    .bind(sha256_hex(theirs.as_bytes()))
    .bind(theirs.len() as i32)
    .bind(&o.bea)
    .execute(&pool)
    .await
    .unwrap();
    let (status, _, body) = press(&o, &setup, &shown, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("The prompt was saved again"), "{body}");
    let shown = page(&o, &setup).await;
    assert!(shown.contains(theirs), "{shown}");

    for statement in [
        "INSERT INTO schema_version SELECT (json_populate_record(v, \
         '{\"version_id\": \"sv-00000000000000ff\", \"version\": 99}')).* FROM schema_version v \
         JOIN agent_schema_staged USING (version_id) LIMIT 1",
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         SELECT agent_id, 'sv-00000000000000ff', person_id, 'au-00000000000000fe' \
         FROM agent_schema_staged LIMIT 1",
    ] {
        sqlx::query(statement).execute(&pool).await.unwrap();
    }
    let held = page(&o, &setup).await;
    assert!(held.contains("is not the one laid on it"), "{held}");
    assert!(held.contains("Open its Prepare state page"), "{held}");
    let (status, _, body) = press(&o, &setup, &shown, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("is not the one laid on it"), "{body}");
    let newest = o.rig.store().system_prompt_latest(&karl).await.unwrap();
    assert_eq!(newest.unwrap().text, theirs);
    assert!(routes(&o, &karl).await.is_empty());

    sqlx::query("UPDATE agent SET first_loaded_at = now() WHERE agent_id = $1")
        .bind(karl.as_str())
        .execute(&pool)
        .await
        .unwrap();
    let load = page(&o, &setup).await;
    assert!(load.contains("Validate and load"), "{load}");
    let (status, _, body) = press(&o, &setup, &shown, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("would replace all it remembers"), "{body}");
    nothing_asked(&mut o).await;
}
