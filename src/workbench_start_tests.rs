//! conforms: web-the-workbench-starts-an-agent-with-a-route-a-person-approved
//! conforms: web-the-press-approves-the-queries-it-showed
//!
//! What a new agent starts with (Spec 6.6), against the real listener, a
//! fake admin-con and a fake gate-con. No test reaches an agent.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::form;
use crate::agents_tests::Connector;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{FromClient, ToClient, capability};
use crate::link::state_install::TablesEntry;
use crate::loop_library::LOOPS;
use crate::page_words::decoded;
use crate::store::AgentId;
use crate::store::state_row::{RowSource, StateRow};
use crate::store::system_prompt::shipped_default;
use crate::surfaces::prepare_move::INSTALL_ACTION;
use crate::template_library::TEMPLATES;
use crate::verbs_tests::{Operated, dial_gate, operated_saying};
use crate::workbench_build_tests::read_again;
use crate::workbench_load_tests::{
    field, laid, laid_from, looped, looped_with, nothing_asked, posted, said, started,
};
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
    let (looped, queries) = (field(page, "loop"), field(page, "queries"));
    let fields = form(&[
        ("laid", laid.as_str()),
        ("read", read.as_str()),
        ("loop", looped.as_str()),
        ("queries", queries.as_str()),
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
    let mut refused = said(id, "install-state", refusal, 1);
    if let FromClient::Verb { outcome, .. } = &mut refused {
        outcome.as_mut().unwrap().stderr = Some("weaver-admin: wait a minute\n".into());
    }
    o.admin_con.send(refused).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("agent_running"), "{body}");
    assert!(
        body.contains("The appliance also wrote: weaver-admin: wait a minute"),
        "{body}"
    );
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
/// approved route as the one shown, and the first number stays; leave the
/// number open while the page waits, and what is typed is lost (measured
/// 2026-12-29); in
/// `start::pressing`, drop the other routes' check, and the press goes on.
#[tokio::test]
async fn the_number_an_older_gate_con_does_not_state_is_typed() {
    let Some((mut o, setup, karl)) = installed().await else {
        return;
    };
    let _gate = dial_gate(&o).await;
    // **While the page reads itself again, nothing typed can be lost**: the
    // number is held as the prompt is.
    let mut waits = page(&o, &setup).await;
    sqlx::query("UPDATE agent SET admin_ceiling = array_remove(admin_ceiling, 'install-state')")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    for _ in 0..100 {
        if waits.contains(r#"id="start-uid""#) && waits.contains("/now?step=load") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        waits = page(&o, &setup).await;
    }
    let box_of = |page: &str| {
        let rest = &page[page.find(r#"id="start-uid""#).expect("the number")..];
        rest[..rest.find('>').unwrap()].to_owned()
    };
    assert!(box_of(&waits).contains(" readonly"), "{waits}");
    assert!(waits.contains("once the button is ready"), "{waits}");
    sqlx::query("UPDATE agent SET admin_ceiling = admin_ceiling || '{install-state}'")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let mut shown = page(&o, &setup).await;
    for _ in 0..100 {
        if shown.contains(r#"id="start-uid""#) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        shown = page(&o, &setup).await;
    }
    assert!(!box_of(&shown).contains("readonly"), "{shown}");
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
    // The way on is the data cycle's schema column, on the version laid.
    let laid = o.rig.store().schema_laid(&karl).await.unwrap().unwrap();
    let column = format!(
        "<a href=\"/agents/{karl}/cycle?open=schema&version={}\">Open the schema on the data cycle</a>",
        laid.version_id
    );
    assert!(held.contains(&column), "{column}: {held}");
    assert!(!held.contains("Open its Rows and install page"), "{held}");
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

/// karl made from the Chat template, its loop installed and gate-con
/// connected with its number: the setup, and the first screen as drawn.
async fn chat() -> Option<(Operated, String, AgentId, String, Connector)> {
    let states = [capability::LOOP, capability::NAMED, capability::MOVE];
    let mut o = operated_saying(&CEILING, &states).await?;
    let (setup, karl) = laid_from(&mut o, TEMPLATES[0].version_id).await;
    let step = page(&o, &setup).await;
    assert_eq!(open_step(&step), "Loop", "{step}");
    // **The Loop step is filled in from the schema laid.**
    assert_eq!(field(&step, "sha256"), LOOPS[1].sha256, "{step}");
    assert!(step.contains(LOOPS[1].text.trim_end()), "{step}");
    looped_with(&mut o, &setup, &LOOPS[1], "chat").await;
    let gate = Connector::dial_gate_as(&o.gate_config, 4242).await;
    let mut shown = page(&o, &setup).await;
    for _ in 0..100 {
        if shown.contains("gate-con's own") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        shown = page(&o, &setup).await;
    }
    Some((o, setup, karl, shown, gate))
}

async fn queries(o: &Operated, karl: &AgentId) -> Vec<StateRow> {
    o.rig.store().state_rows(karl, "queries").await.unwrap()
}

/// The install a press asks, refused by admin: its frame.
async fn refused_install(
    o: &mut Operated,
    pressed: tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)>,
) -> Value {
    let (id, frame) = install_taken(o).await;
    let refusal = json!({"kind": "agent_running"});
    let refused = said(id, "install-state", refusal, 1);
    o.admin_con.send(refused).await;
    assert_eq!(pressed.await.unwrap().0, StatusCode::CONFLICT);
    frame
}

/// `page` with its hidden field `name` holding `value`.
fn holding(page: &str, name: &str, value: &str) -> String {
    let held = format!(r#"name="{name}" value="{}""#, field(page, name));
    page.replace(&held, &format!(r#"name="{name}" value="{value}""#))
}

/// **An agent made from a template starts with the template's prompt, its
/// queries and a route to its loop** (Spec 6.6): with Chat's schema laid
/// the Loop step opens on Chat's loop, laid under its own name; Load's first
/// screen holds its prompt and every query whole, and says "Chat 1" and how
/// many queries the press approves. A press naming other queries or another
/// loop writes nothing. One press writes and approves the route and the
/// eleven queries under the person's name, each
/// with its own records, and asks one install that carries them; after a
/// refusal the next press writes nothing twice.
///
/// Perturbations (each measured 2026-12-28): in `start::pressing`, drop the
/// digest's comparison, and the other queries' press goes on; drop the
/// loop's, and the other loop's does; approve no query, and the install
/// carries none; in `loops::stage`, leave the schema laid out
/// of the choice, and the step opens on Bare; in `loops::install`, lay every
/// loop as `default`, and the install names another.
#[tokio::test]
async fn an_agent_made_from_chat_starts_with_its_queries_approved() {
    let Some((mut o, setup, karl, shown, _gate)) = chat().await else {
        return;
    };
    let template = &TEMPLATES[0];
    assert!(shown.contains("Template: Chat 1."), "{shown}");
    assert!(shown.contains(template.prompt), "{shown}");
    assert!(
        shown.contains("<dt>Template</dt><dd>Chat 1</dd>"),
        "{shown}"
    );
    assert_eq!(field(&shown, "loop"), "chat");
    let rows = template.rows().unwrap();
    assert_eq!(rows.len(), 11);
    // How many stand in a box that may show fewer.
    for said in [
        "this line and all 11 queries under it",
        "What it may ask its memory, 11 queries",
    ] {
        assert!(shown.contains(said), "{shown}");
    }
    for query in &rows {
        for column in ["name", "purpose", "sql"] {
            let text = query[column].as_str().unwrap();
            assert!(shown.contains(text), "{text}: {shown}");
        }
    }
    for (name, value, why) in [
        ("queries", sha256_hex(b"others"), "queries changed since"),
        (
            "loop",
            "default".to_owned(),
            "is not the one this page named",
        ),
    ] {
        let moved = holding(&shown, name, &value);
        let (status, _, body) = press(&o, &setup, &moved, "p", "4242").await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains(why), "{body}");
    }
    nothing_asked(&mut o).await;
    assert!(routes(&o, &karl).await.is_empty());
    assert!(queries(&o, &karl).await.is_empty());
    assert!(
        o.rig
            .store()
            .system_prompt_latest(&karl)
            .await
            .unwrap()
            .is_none(),
        "nothing saved"
    );

    for _ in 0..2 {
        let pressed = press(&o, &setup, &shown, template.prompt, "4242");
        let (id, frame) = install_taken(&mut o).await;
        assert_eq!(frame["prompt"], template.prompt);
        let entries = frame["entries"].as_array().unwrap();
        let of = |key: &str| entries.iter().find(|e| e["key"] == key).unwrap()["value"].clone();
        assert_eq!(of("routes")[0]["loop"], "chat");
        let sent = of("queries");
        assert_eq!(sent.as_array().unwrap().len(), 11);
        for query in &rows {
            let sent = sent.as_array().unwrap();
            let one = sent.iter().find(|q| q["name"] == query["name"]).unwrap();
            let mut one = one.as_object().unwrap().clone();
            assert_eq!(one.remove("approved_by"), Some(json!(o.ada)));
            assert!(one.remove("approved_at").is_some());
            assert_eq!(&one, query);
        }
        for row in queries(&o, &karl).await {
            assert_eq!((row.version, row.source), (2, RowSource::Approve));
        }
        let refusal = json!({"kind": "agent_running"});
        o.admin_con
            .send(said(id, "install-state", refusal, 1))
            .await;
        assert_eq!(pressed.await.unwrap().0, StatusCode::CONFLICT);
        assert_eq!(
            landed(&o, "state row save").await,
            12,
            "a route, eleven queries"
        );
        assert_eq!(landed(&o, "state row approve").await, 12);
        assert_eq!(landed(&o, "system prompt save").await, 1);
    }
    let after = page(&o, &setup).await;
    assert!(after.contains("Template: Chat 1."), "{after}");
}

/// **What a person changed of a template is what stands** (Spec 6.6): a
/// query changed on the older page is shown as changed and one removed or
/// renamed stays out, both here and in the install, and the page says "Chat
/// 1, changed"; so does another prompt. The page drawn before is refused,
/// and so, with nothing written, is one whose query has a name the schema
/// gives another.
///
/// Perturbations (each measured 2026-12-28): in `queries::shown`, take the template's
/// rows alone, and the next press is refused over the rows the first wrote; drop the
/// removed keys, and the query a person took out comes back; in
/// `queries::template_said`, compare the loop and the prompt alone, and the
/// page says "Chat 1"; in `Store::state_keys_gone`, read the removed rows
/// alone, and the renamed query's old name comes back; in `start::pressing`,
/// drop `query_misplaced`, and the prompt is saved before the refusal.
#[tokio::test]
async fn a_template_a_person_changed_is_said_and_sent_as_changed() {
    let Some((mut o, setup, karl, shown, _gate)) = chat().await else {
        return;
    };
    let pool = o.rig.store().pool.clone();
    for (prompt, said_as) in [
        ("p", "Template: Chat 1, changed."),
        (TEMPLATES[0].prompt, "Template: Chat 1."),
    ] {
        let shown = page(&o, &setup).await;
        let pressed = press(&o, &setup, &shown, prompt, "4242");
        refused_install(&mut o, pressed).await;
        let now = page(&o, &setup).await;
        assert!(now.contains(said_as), "{now}");
    }

    let live = queries(&o, &karl).await;
    let (changed, removed) = (&live[0], &live[1]);
    let mut value: Value = serde_json::from_str(changed.value.as_deref().unwrap()).unwrap();
    value["purpose"] = json!("Another purpose.");
    let text = value.to_string();
    let next = "INSERT INTO state_row SELECT row_id, version + 1, agent_id, table_name, $7, \
                $3, $4, $5, $6, version_id, 'typed', import_id, person_id, first_record, saved_at \
                FROM state_row WHERE row_id = $1 AND version = $2";
    // Renamed to the name of a query the schema declares.
    let renamed = &live[2];
    let mut other: Value = serde_json::from_str(renamed.value.as_deref().unwrap()).unwrap();
    other["name"] = json!("query_for");
    for (row, text, key) in [
        (changed, Some(text), changed.key.clone()),
        (removed, None, removed.key.clone()),
        (
            renamed,
            Some(other.to_string()),
            r#""query_for""#.to_owned(),
        ),
    ] {
        sqlx::query(next)
            .bind(&row.row_id)
            .bind(row.version)
            .bind(&text)
            .bind(text.as_ref().map(|t| sha256_hex(t.as_bytes())))
            .bind(text.as_ref().map(|t| t.len() as i32))
            .bind(text.is_none())
            .bind(key)
            .execute(&pool)
            .await
            .unwrap();
    }
    let now = page(&o, &setup).await;
    assert!(now.contains("Template: Chat 1, changed."), "{now}");
    assert!(now.contains("Another purpose."), "{now}");
    for row in [removed, renamed] {
        let name: String = serde_json::from_str(&row.key).unwrap();
        let gone = format!(r#"<b class="mono">{name}</b>"#);
        assert!(shown.contains(&gone) && !now.contains(&gone), "{now}");
    }

    let (status, _, body) = press(&o, &setup, &shown, "p", "4242").await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("queries changed since"), "{body}");
    // **What the install would refuse is refused before a write.**
    let (s, rows) = (o.rig.store().clone(), queries(&o, &karl).await);
    let said = crate::surfaces::prepare_rows::warnings_of(&s, &karl, "queries", false, &rows);
    let said = said.await.unwrap().join(" ");
    assert!(said.contains("a query the schema declares"), "{said}");
    let before = landed(&o, "system prompt save").await;
    let (status, _, body) = press(&o, &setup, &now, "q", "4242").await.unwrap();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("The query query_for does not fit"), "{body}");
    assert_eq!(landed(&o, "system prompt save").await, before);
    nothing_asked(&mut o).await;
    sqlx::query(next)
        .bind(&renamed.row_id)
        .bind(renamed.version + 1)
        .bind(None::<String>)
        .bind(None::<String>)
        .bind(None::<i32>)
        .bind(true)
        .bind(r#""query_for""#)
        .execute(&pool)
        .await
        .unwrap();

    let now = page(&o, &setup).await;
    let pressed = press(&o, &setup, &now, "p", "4242");
    let frame = refused_install(&mut o, pressed).await;
    let entries = frame["entries"].as_array().unwrap();
    let sent = &entries.iter().find(|e| e["key"] == "queries").unwrap()["value"];
    let purposes: Vec<&str> = sent
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["purpose"].as_str().unwrap())
        .collect();
    assert_eq!(purposes.len(), 9);
    assert!(purposes.contains(&"Another purpose."), "{purposes:?}");
}

/// **The route the agent has is the one its last install sent** (Spec 6.6):
/// a route edited after it leads nowhere until the next install, so a loop
/// is still laid, and the strip still read, under the name installed.
///
/// Perturbations (each measured 2026-12-29): in `loops::routed`, read the live
/// rows, and the loop is laid under the edited name; in
/// `Store::routes_installed`, leave out the tables installed alone, and it is
/// laid under the name the state's install sent.
#[tokio::test]
async fn a_route_edited_after_the_install_leads_nowhere_yet() {
    let Some((mut o, setup, karl, shown, _gate)) = chat().await else {
        return;
    };
    let pressed = press(&o, &setup, &shown, TEMPLATES[0].prompt, "4242");
    let (id, frame) = install_taken(&mut o).await;
    let entries = frame["entries"].as_array().unwrap();
    // Each table's digest as the install's own record holds it.
    let mut kept = Vec::new();
    for entry in entries {
        let (sha256, bytes): (String, i64) =
            sqlx::query_as("SELECT sha256, bytes::bigint FROM state_install_entry WHERE key = $1")
                .bind(entry["key"].as_str().unwrap())
                .fetch_one(&o.rig.store().pool)
                .await
                .unwrap();
        kept.push(json!({"key": entry["key"], "sha256": sha256, "bytes": bytes}));
    }
    let prompt = frame["prompt"].as_str().unwrap();
    let done = json!({"kind": "state_seeded", "sha256": sha256_hex(prompt.as_bytes()),
                      "bytes": prompt.len(), "save_point": SAVED, "entries": kept});
    o.admin_con.send(said(id, "install-state", done, 0)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");

    let sent = routes(&o, &karl).await.remove(0);
    let edited = sent.value.as_deref().unwrap().replace("chat", "other");
    assert_ne!(Some(edited.as_str()), sent.value.as_deref());
    sqlx::query(
        "INSERT INTO state_row SELECT row_id, version + 1, agent_id, table_name, key, $3, \
         encode(sha256(convert_to($3, 'UTF8')), 'hex'), octet_length($3), removed, version_id, \
         'typed', import_id, person_id, first_record, saved_at \
         FROM state_row WHERE row_id = $1 AND version = $2",
    )
    .bind(&sent.row_id)
    .bind(sent.version)
    .bind(&edited)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let head = routes(&o, &karl).await.remove(0);
    assert_eq!(head.value.as_deref(), Some(edited.as_str()));
    let now = page(&o, &setup).await;
    assert!(now.contains("Chat, cap"), "{now}");
    looped_with(&mut o, &setup, &LOOPS[0], "chat").await;

    // **The tables installed alone carry the routes too**, and are then the
    // last to have sent them; asked and not answered, they are not.
    use crate::store::audit::{PersonMethod, Principal, Target};
    let s = o.rig.store().clone();
    let laid = s.schema_laid(&karl).await.unwrap().unwrap().version_id;
    let person = Principal::Person {
        person_id: &o.ada,
        method: PersonMethod::Session,
    };
    let of_karl = Target::Agent(karl.as_str());
    let first = s
        .audit_first(person, of_karl, "install-tables")
        .await
        .unwrap();
    let rows = format!("[{edited}]");
    let sent = TablesEntry {
        table: "routes".to_owned(),
        table_rows: 1,
        sha256: sha256_hex(rows.as_bytes()),
        bytes: rows.len() as i32,
        rows: vec![(head.row_id.clone(), head.version)],
    };
    s.tables_install_record(&first, &karl, &o.ada, &laid, &[sent])
        .await
        .unwrap();
    let live = || async { s.routes_installed(&karl).await.unwrap() };
    assert!(live().await[0].contains("chat"), "it is not answered");
    sqlx::query("INSERT INTO tables_install_answer (first_record, save_point) VALUES ($1, $2)")
        .bind(&first)
        .bind(SAVED)
        .execute(&s.pool)
        .await
        .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
    assert_eq!(live().await, [edited]);
    looped_with(&mut o, &setup, &LOOPS[1], "other").await;
}

/// **A loop changed after the first start is laid where the route leads**
/// (Spec 6.6): once karl's state stands with its route to `chat`, Bare is
/// installed under that name, so it is the one that answers; the strip names
/// it, and the template is said as changed. A loop laid under another name
/// changes neither, and with the route's own removed no loop stands.
///
/// Perturbations (each measured 2026-12-28): in `loops::install`, lay Bare
/// under its own name, and the install names `default`; in `loops::talks`,
/// read the loop installed last under any name, and the strip names Chat; in
/// `queries::template_said`, leave the loop out, and the page says "Chat 1";
/// in `Store::loop_installed`, drop the removals, and the strip still names
/// Bare.
#[tokio::test]
async fn a_loop_changed_after_the_start_is_laid_where_the_route_leads() {
    use crate::store::audit::{PersonMethod, Principal, Target};
    let Some((mut o, setup, karl, shown, _gate)) = chat().await else {
        return;
    };
    let pressed = press(&o, &setup, &shown, TEMPLATES[0].prompt, "4242");
    refused_install(&mut o, pressed).await;
    started(&o, &karl).await;
    looped_with(&mut o, &setup, &LOOPS[0], "chat").await;
    let now = page(&o, &setup).await;
    assert!(now.contains("Bare, cap 8"), "{now}");
    assert!(now.contains("<dd>Chat 1, changed</dd>"), "{now}");

    // Chat's text laid under another name, as the older page can.
    let s = o.rig.store().clone();
    let person = || Principal::Person {
        person_id: &o.ada,
        method: PersonMethod::Session,
    };
    let of_karl = Target::Agent(karl.as_str());
    let first = s
        .audit_first(person(), of_karl, "install-loop")
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO loop_install (first_record, agent_id, person_id, loop_id, sha256, bytes, name, \
         max_decodes) SELECT $1, agent_id, person_id, loop_id, sha256, bytes, 'other', 8 \
         FROM loop_install WHERE agent_id = $2 AND sha256 = $3",
    )
    .bind(&first)
    .bind(karl.as_str())
    .bind(LOOPS[1].sha256)
    .execute(&s.pool)
    .await
    .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
    let last = s.loop_installed(&karl, None).await.unwrap().unwrap();
    assert_eq!(last.0, "other");
    let now = page(&o, &setup).await;
    assert!(now.contains("Bare, cap 8"), "{now}");

    let of_karl = Target::Agent(karl.as_str());
    let first = s
        .audit_first(person(), of_karl, "remove-loop")
        .await
        .unwrap();
    s.record_loop_removal(&first, &karl, &o.ada, "chat", None)
        .await
        .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
    assert_eq!(s.loop_installed(&karl, Some("chat")).await.unwrap(), None);
    let now = page(&o, &setup).await;
    assert!(!now.contains("Bare, cap 8"), "{now}");
}
