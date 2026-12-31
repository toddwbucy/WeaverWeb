//! The door of the programs that talk to an agent (`src/surfaces/program_door.rs`,
//! `src/store/program_messages.rs`; Spec 2.18), against the real listener and
//! fake connectors: who is let in, what a message leaves behind, and each
//! refusal by its word. **Where nothing may be sent, the gate is read.**

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::agents_tests::Connector;
use crate::host;
use crate::link::frames::FromClient;
use crate::link::listener::AskPoint;
use crate::store::identity::digest;
use crate::store::programs::{By, KEY_BEGINS, Key};
use crate::surfaces::program_door::{Door, routes};
use crate::verbs_tests::{
    Operated, SAID, answer, ask, bea_asker, close, dial_gate, dial_gate_naming, operated,
    take_names, take_turn, take_verb,
};

pub(crate) const RUN: &str = "2026-12-30T04:19:02.113Z-karl-0123456789abcdef";
pub(crate) const EARLIER: &str = "2026-12-29T04:19:02.113Z-karl-0123456789abcdef";

pub(crate) struct Rig {
    pub(crate) o: Operated,
    pub(crate) gate: Connector,
    pub(crate) door: axum::Router,
    pub(crate) program: String,
    pub(crate) key: String,
    /// The trace store that the door reads.
    pub(crate) traces: tempfile::TempDir,
}

/// An operated agent whose run [`RUN`] is loaded, and bea's program `example`
/// on it, with `most` messages in a day.
pub(crate) async fn rig(most: i32) -> Option<Rig> {
    let o = operated(&["show", "load", "unload"]).await?;
    let gate = dial_gate(&o).await;
    let s = o.rig.store().clone();
    let traces = crate::test_dir::tempdir().unwrap();
    let at = traces.path().to_owned();
    let door = routes(Door::new(o.rig.listener.clone(), at)).with_state(s.clone());
    let (program, key) = made(&o, most).await;
    let mut rig = Rig {
        o,
        gate,
        door,
        program,
        key,
        traces,
    };
    rig.shows(json!({"state": "idle", "load": {"run": RUN}}))
        .await;
    Some(rig)
}

/// Bea's program `example` on karl, and its key.
pub(crate) async fn made(o: &Operated, most: i32) -> (String, String) {
    let s = o.rig.store();
    let program = "pg-0123456789abcdef".to_owned();
    let asker = bea_asker(o).await;
    let by = By {
        session_id: asker.session_id().unwrap(),
        person: &o.bea,
    };
    let of = crate::store::audit::Principal::Person {
        person_id: &o.bea,
        method: crate::store::audit::PersonMethod::Session,
    };
    let target = crate::store::audit::Target::Program(&program);
    let first = s.audit_first(of, target, "program make").await.unwrap();
    let agent = o.karl.parse().unwrap();
    let made = s.make_program(by, &first, &program, &agent, "example", most);
    let Ok(Key(key)) = made.await.unwrap() else {
        panic!("it is made");
    };
    (program, key)
}

impl Rig {
    /// The agent's answer to a `show` that bea asks.
    pub(crate) async fn shows(&mut self, of: Value) {
        let mut state = json!({"kind": "state"});
        state
            .as_object_mut()
            .unwrap()
            .extend(of.as_object().unwrap().clone());
        let asked = ask(&self.o.rig, &self.o.bea_session, &self.o.karl, "show");
        let (id, verb, _) = take_verb(&mut self.o.admin_con).await;
        assert_eq!(verb, "show");
        self.o
            .admin_con
            .send(FromClient::Verb {
                id,
                outcome: Some(answer("show", state, 0)),
                error: None,
            })
            .await;
        assert_eq!(asked.await.unwrap().0, StatusCode::OK);
    }

    pub(crate) async fn asks(&self, request: Request<Body>) -> (StatusCode, Value) {
        let answered = self.door.clone().oneshot(request).await.unwrap();
        let status = answered.status();
        assert_eq!(answered.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(answered.headers()[header::CONTENT_TYPE], "application/json");
        let body = axum::body::to_bytes(answered.into_body(), 1 << 20);
        (
            status,
            serde_json::from_slice(&body.await.unwrap()).unwrap(),
        )
    }

    pub(crate) async fn talk(&self) -> (StatusCode, Value) {
        self.asks(get(&self.key, "/programs/v1/talk")).await
    }

    pub(crate) async fn sends(&self, number: i64, run: &str, text: &str) -> (StatusCode, Value) {
        self.asks(message(
            &self.key,
            json!({"number": number, "run": run, "text": text}),
        ))
        .await
    }

    /// The word of a refusal of that message, nothing of it sent and its
    /// number not used up.
    pub(crate) async fn refused(&mut self, number: i64, run: &str) -> (u16, Value) {
        let before = self.rows().await;
        let (status, said) = self.sends(number, run, SAID).await;
        assert!(said["say"].is_string(), "{said}");
        self.no_turn().await;
        assert_eq!(self.rows().await, before, "a refused message leaves no row");
        (status.as_u16(), said)
    }

    pub(crate) async fn no_turn(&mut self) {
        let (frames, _) = self.gate.frames_within(Duration::from_millis(100)).await;
        let turn = frames
            .iter()
            .any(|f| matches!(f, crate::link::frames::ToClient::Turn { .. }));
        assert!(!turn, "a message was sent");
    }

    /// Its messages: number, state, turn.
    pub(crate) async fn rows(&self) -> Vec<(i64, String, Option<String>)> {
        sqlx::query_as(
            "SELECT number, state, turn FROM program_message WHERE program_id = $1 ORDER BY number",
        )
        .bind(&self.program)
        .fetch_all(&self.o.rig.store().pool)
        .await
        .unwrap()
    }

    /// The gate's close of the turn under `id`, and the message's end.
    pub(crate) async fn closes(&mut self, id: u64, number: i64, kind: &str, state: &str) {
        let mut close = close(kind, Some("yes"), Some("so"), None);
        close.run = Some(RUN.to_owned());
        let (close, error) = (Some(close), None);
        self.gate.send(FromClient::Turn { id, close, error }).await;
        self.comes_to(number, state).await;
    }

    pub(crate) async fn comes_to(&self, number: i64, state: &str) {
        let until = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let rows = self.rows().await;
            if rows.iter().any(|(n, s, _)| *n == number && s == state) {
                return;
            }
            assert!(tokio::time::Instant::now() < until, "{rows:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Every record of the program's: person, method, action, outcome, refusal
    /// and whether it names the program.
    pub(crate) async fn records(&self) -> Vec<Record> {
        sqlx::query_as(
            "SELECT person_id, method, action, outcome, refusal, program_id FROM audit \
             WHERE principal = 'program' ORDER BY at, audit_id",
        )
        .fetch_all(&self.o.rig.store().pool)
        .await
        .unwrap()
    }
}

pub(crate) type Record = (
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub(crate) fn get(key: &str, uri: &str) -> Request<Body> {
    Request::get(uri)
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .body(Body::empty())
        .unwrap()
}

pub(crate) fn message(key: &str, body: Value) -> Request<Body> {
    Request::post("/programs/v1/messages")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// **A message goes to the agent as its owner's program's**: the frame holds
/// its text, its row a digest alone, its record the owner and the program,
/// and the gate's close its end.
#[tokio::test]
async fn a_message_goes_and_its_record_names_the_program() {
    let Some(mut r) = rig(5).await else { return };
    let (status, talk) = r.talk().await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(talk["agent"], json!({"name": "karl", "state": "loaded"}));
    assert_eq!(talk["run"], RUN);
    assert_eq!(talk["takes"], "messages");
    assert_eq!(talk["last_number"], 0);
    assert_eq!(talk["under_way"], Value::Null);
    assert_eq!(
        (&talk["today"]["sent"], &talk["today"]["most"]),
        (&json!(0), &json!(5))
    );

    let (status, said) = r.sends(3, RUN, SAID).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{said}");
    assert_eq!(
        said,
        json!({"number": 3, "run": RUN, "turn": null, "state": "waiting", "text": null,
            "cut": null, "why": null})
    );
    let (id, text) = take_turn(&mut r.gate).await;
    assert_eq!(text, SAID);
    let (_, talk) = r.talk().await;
    assert_eq!(
        (&talk["last_number"], &talk["under_way"]),
        (&json!(3), &json!(3))
    );
    assert_eq!(talk["today"]["sent"], 1);
    r.closes(id, 3, "answered", "answered").await;
    assert_eq!(
        r.rows().await,
        [(3, "answered".to_owned(), Some("t-1".to_owned()))]
    );

    let records = r.records().await;
    assert_eq!(records.len(), 2, "{records:?}");
    let bea = Some(r.o.bea.clone());
    for (person, method, action, ..) in &records {
        assert_eq!(
            (person, method.as_str(), action.as_str()),
            (&bea, "program key", "turn")
        );
    }
    assert_eq!(records[0].5.as_ref(), Some(&r.program));
    assert_eq!(records[1].3.as_deref(), Some("ok"));
    // Neither the text nor the key stands in any row.
    for table in ["program_message", "program", "audit"] {
        for held in [SAID, r.key.as_str()] {
            let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT EXISTS (SELECT 1 FROM {table} t WHERE t::text LIKE '%' || $1 || '%')"
            )))
            .bind(held)
            .fetch_one(&r.o.rig.store().pool)
            .await
            .unwrap();
            assert!(!found, "{table}");
        }
    }
}

/// **The same number with the same run and text sends nothing** and says how
/// it stands, at the same moment and after its end. With another text or run
/// the number is used, and a lower one that was never sent is passed.
#[tokio::test]
async fn a_message_goes_once() {
    let Some(mut r) = rig(5).await else { return };
    let (one, two) = tokio::join!(r.sends(5, RUN, SAID), r.sends(5, RUN, SAID));
    let mut statuses = [one.0.as_u16(), two.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 202], "{one:?} {two:?}");
    assert_eq!(one.1, two.1);
    let (id, _) = take_turn(&mut r.gate).await;
    r.no_turn().await;
    r.closes(id, 5, "ended", "no_reply").await;
    let (status, again) = r.sends(5, RUN, SAID).await;
    assert_eq!(
        (status, &again["state"]),
        (StatusCode::OK, &json!("no_reply"))
    );
    // It stands whatever came of the agent since.
    r.shows(json!({"state": "unloaded"})).await;
    assert_eq!(r.sends(5, RUN, SAID).await, (StatusCode::OK, again));
    r.no_turn().await;
    for (run, text) in [(RUN, "another"), (EARLIER, SAID)] {
        let (status, said) = r.sends(5, run, text).await;
        assert_eq!(
            (status.as_u16(), &said["refused"]),
            (409, &json!("number_used"))
        );
    }
    let (status, said) = r.refused(4, RUN).await;
    assert_eq!((status, &said["refused"]), (409, &json!("number_passed")));
    assert_eq!(said["last_number"], 5);
}

/// **Who may ask is judged before anything is told**: by the key in the header
/// alone, by the entry and by the owner's right, and a program that may not is
/// told no more than that.
#[tokio::test]
async fn the_key_and_the_owners_right_come_first() {
    let Some(mut r) = rig(5).await else { return };
    let bare = |uri: &str| Request::get(uri).body(Body::empty()).unwrap();
    let in_address = format!("/programs/v1/talk?key={}", r.key);
    let mut with_cookie = bare("/programs/v1/talk");
    let cookie = format!("__Host-weaver_session={}", r.o.bea_session);
    let cookie = cookie.parse().unwrap();
    with_cookie.headers_mut().insert(header::COOKIE, cookie);
    let other = format!("{KEY_BEGINS}{}", "0".repeat(64));
    for (what, request) in [
        ("no key", bare("/programs/v1/talk")),
        ("a key in the address", bare(&in_address)),
        ("a person's session", with_cookie),
        ("another key", get(&other, "/programs/v1/talk")),
        // The word comes before any other, whatever else is wrong.
        ("another key, no body", message(&other, Value::Null)),
    ] {
        let (status, said) = r.asks(request).await;
        assert_eq!(
            (status.as_u16(), &said["refused"]),
            (401, &json!("key_unknown")),
            "{what}"
        );
    }
    let (status, said) = r.asks(get(&r.key, &in_address)).await;
    assert_eq!(
        (status.as_u16(), &said["refused"]),
        (400, &json!("malformed"))
    );

    let s = r.o.rig.store().clone();
    let gone = host::grant_remove(&s, &r.o.bea, "operator", Some(&r.o.karl), None).await;
    assert!(gone.ok, "{}", gone.value);
    let (status, said) = r.refused(1, RUN).await;
    assert_eq!((status, &said["refused"]), (403, &json!("owner_may_not")));
    let back = host::grant_add(&s, &r.o.bea, "operator", Some(&r.o.karl), None).await;
    assert!(back.ok, "{}", back.value);
    assert_eq!(r.talk().await.0, StatusCode::OK);

    sqlx::query("UPDATE program SET ended_at = now(), ended_by = owner")
        .execute(&s.pool)
        .await
        .unwrap();
    let (status, said) = r.refused(1, RUN).await;
    assert_eq!((status, &said["refused"]), (403, &json!("program_ended")));
    assert!(r.records().await.is_empty(), "nothing was asked");
}

/// **What the agent's own state refuses, by its word**, nothing sent and no
/// record of an ask left.
#[tokio::test]
async fn the_agent_refuses_by_how_it_stands() {
    let Some(mut r) = rig(5).await else { return };
    let (status, said) = r.refused(1, EARLIER).await;
    assert_eq!((status, &said["refused"]), (409, &json!("another_run")));
    assert_eq!(said["run"], RUN);

    let source = json!({"session": "garden", "run": EARLIER, "through": 1});
    let replay = |session: &str, outcome: Value| {
        json!({"state": "idle", "load": {"run": RUN},
            "replay": {"session": session, "source": source, "turns": 1, "done": 0,
                "outcome": outcome}})
    };
    let kind = |kind: &str| json!({"kind": kind, "divergence": null, "reason": null});
    for (what, stands, word, takes) in [
        (
            "fed again",
            replay("another", Value::Null),
            "takes_none",
            "none",
        ),
        (
            "fed again, whole",
            replay("another", kind("certified")),
            "takes_none",
            "none",
        ),
        (
            "on its way",
            replay("garden", Value::Null),
            "later",
            "later",
        ),
        (
            "not whole",
            replay("garden", kind("diverged")),
            "takes_none",
            "none",
        ),
    ] {
        r.shows(stands).await;
        assert_eq!(r.talk().await.1["takes"], takes, "{what}");
        let (status, said) = r.refused(1, RUN).await;
        assert_eq!((status, &said["refused"]), (409, &json!(word)), "{what}");
    }
    r.shows(replay("garden", kind("certified"))).await;
    let agent = r.o.karl.parse().unwrap();
    let waits = r.o.rig.listener.first_waits(&agent);
    assert_eq!(r.talk().await.1["takes"], "later");
    let (_, said) = r.refused(1, RUN).await;
    assert_eq!(said["refused"], "later", "the first message goes before it");
    drop(waits);
    assert_eq!(r.talk().await.1["takes"], "messages");

    r.shows(json!({"state": "unloaded"})).await;
    let (_, talk) = r.talk().await;
    assert_eq!(talk["agent"]["state"], "ready");
    assert_eq!((&talk["run"], &talk["takes"]), (&Value::Null, &Value::Null));
    let (status, said) = r.refused(1, RUN).await;
    assert_eq!((status, &said["refused"]), (409, &json!("not_loaded")));
    assert!(r.records().await.is_empty(), "nothing was asked");
}

/// **One message at a time, and so many in a day**, a day in UTC.
#[tokio::test]
async fn one_is_under_way_and_the_day_is_counted() {
    let Some(mut r) = rig(2).await else { return };
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    let (status, said) = r.refused(2, RUN).await;
    assert_eq!((status, &said["refused"]), (409, &json!("one_under_way")));
    assert_eq!(said["number"], 1);
    r.closes(id, 1, "stopped", "stopped").await;
    assert_eq!(r.sends(2, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    r.closes(id, 2, "answered", "answered").await;
    let (status, said) = r.refused(3, RUN).await;
    assert_eq!((status, &said["refused"]), (429, &json!("day_used")));
    let again = said["again_at"].as_str().unwrap();
    assert!(again.ends_with("T00:00:00Z"), "{again}");
    // What was sent yesterday does not count.
    sqlx::query("UPDATE program_message SET sent_at = date_trunc('day', now(), 'UTC') - interval '1 second' WHERE number = 1")
        .execute(&r.o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(r.sends(3, RUN, SAID).await.0, StatusCode::ACCEPTED);
}

/// **A message that never left gives its number back**, though its first
/// record and its row stood: the first message of a talk that plays on came
/// before its frame, or its connection went.
#[tokio::test]
async fn a_message_that_never_left_gives_its_number_back() {
    let Some(mut r) = rig(5).await else { return };
    let (reached, release) = r.o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let (door, key) = (r.door.clone(), r.key.clone());
    let ask = message(&key, json!({"number": 1, "run": RUN, "text": SAID}));
    let sent = tokio::spawn(async move { door.oneshot(ask).await.unwrap().status() });
    reached.notified().await;
    assert_eq!(r.rows().await.len(), 1, "its row stands before its frame");
    // The very same ask meanwhile waits for what becomes of this one, and is
    // never told of a message that then does not leave.
    let (door, key) = (r.door.clone(), r.key.clone());
    let ask = message(&key, json!({"number": 1, "run": RUN, "text": SAID}));
    let again = tokio::spawn(async move { door.oneshot(ask).await.unwrap().status() });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!again.is_finished());
    let waits = r.o.rig.listener.first_waits(&r.o.karl.parse().unwrap());
    release.notify_one();
    assert_eq!(sent.await.unwrap(), StatusCode::CONFLICT);
    assert_eq!(again.await.unwrap(), StatusCode::CONFLICT);
    assert_eq!(r.rows().await, [], "it gave its number back");
    r.no_turn().await;
    drop(waits);
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    take_turn(&mut r.gate).await;
}

/// **The right is asked again under the ask's own hold**: a program that was
/// ended, renewed or whose owner lost the right after the door let it in
/// sends nothing, and that refusal is a record of the program's.
#[tokio::test]
async fn the_right_is_asked_again_at_the_ask() {
    let Some(mut r) = rig(5).await else { return };
    let s = r.o.rig.store().clone();
    let renewed = digest("another key");
    for (what, change, word) in [
        (
            "renewed",
            "UPDATE program SET key_digest = $1",
            "key_unknown",
        ),
        (
            "without the owner's right",
            "UPDATE role SET verbs = array_remove(verbs, 'turn') WHERE name = 'operator' AND $1 <> ''",
            "owner_may_not",
        ),
        (
            "ended",
            "UPDATE program SET ended_at = now(), ended_by = owner WHERE $1 <> ''",
            "program_ended",
        ),
    ] {
        let (reached, release) = r.o.rig.listener.pause_ask_at(AskPoint::BeforeHold);
        let (door, key) = (r.door.clone(), r.key.clone());
        let ask = message(&key, json!({"number": 1, "run": RUN, "text": SAID}));
        let sent = tokio::spawn(async move {
            let answered = door.oneshot(ask).await.unwrap().into_body();
            let body = axum::body::to_bytes(answered, 1 << 20).await.unwrap();
            serde_json::from_slice::<Value>(&body).unwrap()
        });
        reached.notified().await;
        sqlx::query(change)
            .bind(&renewed)
            .execute(&s.pool)
            .await
            .unwrap();
        release.notify_one();
        assert_eq!(sent.await.unwrap()["refused"], word, "{what}");
        r.no_turn().await;
        assert_eq!(r.rows().await, []);
        let records = r.records().await;
        let last = records.last().unwrap();
        assert!(
            last.4.is_some() && last.5.as_ref() == Some(&r.program),
            "{records:?}"
        );
        sqlx::query("UPDATE program SET key_digest = $1")
            .bind(digest(&r.key))
            .execute(&s.pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE role SET verbs = array_append(array_remove(verbs, 'turn'), 'turn') \
             WHERE name = 'operator'",
        )
        .execute(&s.pool)
        .await
        .unwrap();
    }
}

/// **The run is judged once more at the frame**: another one that was loaded
/// after the door let the message in gets nothing of it, and neither does an
/// agent whose run is not known. The number is given back.
#[tokio::test]
async fn a_message_never_goes_to_another_run() {
    let Some(mut r) = rig(5).await else { return };
    let newer = RUN.replace("12-30T04", "12-30T05");
    for (seq, kind, run, word) in [
        (1, "load", newer.as_str(), "another_run"),
        (2, "unload", newer.as_str(), "not_loaded"),
    ] {
        let named = if seq == 1 { RUN } else { &newer };
        let (reached, release) = r.o.rig.listener.pause_ask_at(AskPoint::UnderHold);
        let (door, key) = (r.door.clone(), r.key.clone());
        let ask = message(&key, json!({"number": 1, "run": named, "text": SAID}));
        let sent = tokio::spawn(async move {
            let answered = door.oneshot(ask).await.unwrap().into_body();
            let body = axum::body::to_bytes(answered, 1 << 20).await.unwrap();
            serde_json::from_slice::<Value>(&body).unwrap()
        });
        reached.notified().await;
        r.o.admin_con.send(line(seq, kind, run)).await;
        landed(&r, seq).await;
        release.notify_one();
        assert_eq!(sent.await.unwrap()["refused"], word);
        r.no_turn().await;
        assert_eq!(r.rows().await, [], "{word}: it gave its number back");
    }
}

/// **An agent that cannot be reached is `not_connected`**, whichever connector
/// is gone, and its run is not known again until it says it.
#[tokio::test]
async fn an_agent_out_of_reach_takes_nothing() {
    let Some(mut r) = rig(5).await else { return };
    let agent = r.o.karl.parse().unwrap();
    // On its way up or down, the agent names no run.
    r.shows(json!({"kind": "in_transition"})).await;
    assert_eq!(r.o.rig.listener.run_loaded(&agent), None);
    assert_eq!(r.refused(1, RUN).await.1["refused"], "not_loaded");
    r.shows(json!({"state": "idle", "load": {"run": RUN}}))
        .await;
    let Rig {
        o, gate, door, key, ..
    } = r;
    let asks = async |request: Request<Body>| {
        let answered = door.clone().oneshot(request).await.unwrap().into_body();
        let body = axum::body::to_bytes(answered, 1 << 20).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()
    };
    let away = async || {
        let until = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let talk = asks(get(&key, "/programs/v1/talk")).await;
            if talk["agent"]["state"] == "not_connected" {
                break;
            }
            assert!(tokio::time::Instant::now() < until, "{talk}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let ask = message(&key, json!({"number": 1, "run": RUN, "text": SAID}));
        assert_eq!(asks(ask).await["refused"], "not_connected");
    };
    drop(gate);
    away().await;
    assert_eq!(o.rig.listener.run_loaded(&agent).as_deref(), Some(RUN));
    drop(o.admin_con);
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while o.rig.listener.run_loaded(&agent).is_some() {
        assert!(
            tokio::time::Instant::now() < until,
            "its run is still named"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    away().await;
}

/// **The body is this page's or nothing**: each fault has its word, the text
/// is measured as the contract measures it, and no answer repeats the text.
#[tokio::test]
async fn a_body_is_exactly_the_contracts() {
    let Some(mut r) = rig(5).await else { return };
    let long = "\n".repeat(24_001);
    for (body, word) in [
        (json!({"number": 1, "run": RUN}), "malformed"),
        (
            json!({"number": 1, "run": RUN, "text": SAID, "more": 1}),
            "malformed",
        ),
        (json!({"number": 0, "run": RUN, "text": SAID}), "malformed"),
        (
            json!({"number": 9007199254740992_i64, "run": RUN, "text": SAID}),
            "malformed",
        ),
        (
            json!({"number": 1.5, "run": RUN, "text": SAID}),
            "malformed",
        ),
        (json!({"number": 1, "run": "", "text": SAID}), "malformed"),
        (json!({"number": 1, "run": RUN, "text": ""}), "malformed"),
        (json!([1, RUN, SAID]), "malformed"),
        (
            json!({"number": 1, "run": RUN, "text": long}),
            "text_too_long",
        ),
    ] {
        let (status, said) = r.asks(message(&r.key, body)).await;
        assert_eq!(
            (status.as_u16(), &said["refused"]),
            (400, &json!(word)),
            "{said}"
        );
        assert!(!said.to_string().contains(SAID));
        if word == "text_too_long" {
            assert_eq!(
                (&said["bytes"], &said["most"]),
                (&json!(48_002), &json!(48_000))
            );
        }
    }
    let mut plain = message(&r.key, json!({"number": 1, "run": RUN, "text": SAID}));
    plain
        .headers_mut()
        .insert(header::CONTENT_TYPE, "text/plain".parse().unwrap());
    assert_eq!(r.asks(plain).await.1["refused"], "malformed");
    r.no_turn().await;
    assert_eq!(r.rows().await, []);
    // The longest that may go does.
    let longest = "\n".repeat(24_000);
    let (status, said) = r.sends(1, RUN, &longest).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{said}");
    assert_eq!(take_turn(&mut r.gate).await.1, longest);
}

/// **Wrong keys are slowed for the address they come from**, and a good key
/// from the same address is answered at once.
#[tokio::test]
async fn wrong_keys_from_one_address_are_slowed() {
    use crate::surfaces::program_door::Peer;
    let Some(r) = rig(5).await else { return };
    let from = |request: Request<Body>, last: u8| {
        let mut request = request;
        let address = Peer(Some(std::net::Ipv4Addr::new(192, 0, 2, last).into()));
        request
            .extensions_mut()
            .insert(axum::extract::ConnectInfo(address));
        request
    };
    let wrong = |last| from(get("wwp_wrong", "/programs/v1/talk"), last);
    let took = async |request| {
        let began = tokio::time::Instant::now();
        let status = r.asks(request).await.0;
        (status, began.elapsed())
    };
    for _ in 0..5 {
        let (status, took) = took(wrong(1)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(took < Duration::from_secs(1), "{took:?}");
    }
    let good = from(get(&r.key, "/programs/v1/talk"), 1);
    let (slowed, elsewhere, good) = tokio::join!(took(wrong(1)), took(wrong(2)), took(good));
    assert_eq!(slowed.0, StatusCode::UNAUTHORIZED);
    assert!(slowed.1 >= Duration::from_secs(2), "{slowed:?}");
    assert_eq!(elsewhere.0, StatusCode::UNAUTHORIZED);
    assert!(elsewhere.1 < Duration::from_secs(1), "{elsewhere:?}");
    assert_eq!(good.0, StatusCode::OK);
    assert!(good.1 < Duration::from_secs(1), "{good:?}");
    // **No more than 32 answers are held back**: past those it is `busy` at
    // once, and a good key is still answered.
    let many = futures::future::join_all((0..40).map(|_| took(wrong(1))));
    let (many, good) = tokio::join!(many, took(from(get(&r.key, "/programs/v1/talk"), 1)));
    let busy = many
        .iter()
        .filter(|(status, _)| *status == StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(busy.clone().count(), 8, "{many:?}");
    assert!(busy.clone().all(|(_, took)| *took < Duration::from_secs(1)));
    assert_eq!(good.0, StatusCode::OK);
}

/// **The run that is loaded is known by its own `load`**, before the next
/// `show`: a later one takes the name, and a line of an earlier one, landed
/// late, does not.
#[tokio::test]
async fn a_loads_own_line_names_the_run() {
    let Some(mut r) = rig(5).await else { return };
    let agent = r.o.karl.parse().unwrap();
    let newer = RUN.replace("12-30T04", "12-30T05");
    let mut seq = 1;
    for (kind, run, named) in [
        ("load", EARLIER, Some(RUN)),
        ("unload", EARLIER, Some(RUN)),
        ("load", newer.as_str(), Some(newer.as_str())),
        ("unload", newer.as_str(), None),
        // One of an earlier run, landed late, names nothing.
        ("load", RUN, None),
    ] {
        r.o.admin_con.send(line(seq, kind, run)).await;
        seq += 1;
        landed(&r, seq - 1).await;
        assert_eq!(
            r.o.rig.listener.run_loaded(&agent).as_deref(),
            named,
            "{kind} {run}"
        );
    }
}

/// Until the line of that sequence stands in the window, by its own time.
async fn landed(r: &Rig, seq: u64) {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let windows = r.o.rig.listener.windows();
    while windows
        .snapshot(&r.o.karl)
        .is_none_or(|w| !w.iter().any(|e| e.raw["wall_ms"] == json!(seq)))
    {
        assert!(
            tokio::time::Instant::now() < until,
            "line {seq} never landed"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn line(seq: u64, kind: &str, run: &str) -> FromClient {
    FromClient::Event {
        position: crate::link::frames::Position {
            generation: "g-1".into(),
            offset: seq * 100,
            digest: format!("d{seq}"),
        },
        replayed: false,
        event: crate::traceview::TraceEvent {
            seq,
            mark: None,
            run: Some(run.into()),
            turn: None,
            kind: Some(kind.into()),
            raw: json!({"kind": kind, "run": run, "wall_ms": seq, "payload": {}}),
            replayed: false,
        },
    }
}

/// **Two asks at once and no third**, which is told so at once.
#[tokio::test]
async fn a_third_ask_at_once_is_busy() {
    let Some(mut r) = rig(5).await else { return };
    let (reached, release) = r.o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let sent: Vec<_> = (0..2)
        .map(|_| {
            let door = r.door.clone();
            let ask = message(&r.key, json!({"number": 1, "run": RUN, "text": SAID}));
            tokio::spawn(async move { door.oneshot(ask).await.unwrap().status().as_u16() })
        })
        .collect();
    reached.notified().await;
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let (status, said) = r.talk().await;
        if status == StatusCode::SERVICE_UNAVAILABLE {
            assert_eq!(said["refused"], "busy");
            break;
        }
        assert!(tokio::time::Instant::now() < until, "a third was let in");
    }
    release.notify_one();
    let mut statuses = Vec::new();
    for sent in sent {
        statuses.push(sent.await.unwrap());
    }
    statuses.sort();
    assert_eq!(statuses, [200, 202]);
    take_turn(&mut r.gate).await;
    assert_eq!(r.talk().await.0, StatusCode::OK, "the places came back");
}

/// **A program asks a message of its own and nothing else**, and nobody else
/// asks one: the one place that places an ask refuses both.
#[tokio::test]
async fn a_program_asks_its_own_message_and_nothing_else() {
    use crate::link::listener::{Act, Asker, TurnText};
    use crate::store::program_messages::{AsProgram, Message};
    let Some(mut r) = rig(5).await else { return };
    let agent = r.o.karl.parse().unwrap();
    let as_program = |program: &str| {
        let asks = AsProgram {
            program: program.to_owned(),
            key_digest: digest(&r.key),
        };
        Asker::program(&r.o.bea, asks)
    };
    let of = |program: &str| {
        let message = Message::new(program, 1, RUN, SAID);
        Act::Turn(TurnText::of_program(SAID, message))
    };
    let own = as_program(&r.program);
    for (what, asker, act) in [
        ("a verb", &own, Act::Verb("unload".to_owned())),
        ("a bare turn", &own, Act::Turn(TurnText::new(SAID))),
        ("another's message", &own, of("pg-00000000000000aa")),
        ("a person", &bea_asker(&r.o).await, of(&r.program)),
    ] {
        let listener = &r.o.rig.listener;
        let admission = listener.admit_ask(&r.o.bea).unwrap();
        let asked = listener.ask_as_person(admission, asker, &agent, act).await;
        assert!(asked.is_err(), "{what}");
    }
    r.no_turn().await;
    crate::verbs_tests::no_frame(&mut r.o.admin_con).await;
    assert_eq!(r.rows().await, []);
    assert!(r.records().await.is_empty(), "no record of an ask");
}

/// **The store judges a number for the last time by itself**, in the write
/// that takes it, whatever was judged before: the same message stands, another
/// under its number and a passed one are refused, and so is a second under way
/// or one past the day's count.
#[tokio::test]
async fn the_store_judges_a_message_as_it_writes_it() {
    use crate::store::audit::{Principal, Target};
    use crate::store::program_messages::{Came, Message, NotTaken, State};
    let Some(r) = rig(2).await else { return };
    let s = r.o.rig.store().clone();
    let first = async || {
        let of = Principal::Program {
            owner: &r.o.bea,
            program: &r.program,
        };
        let asked = s.audit_first(of, Target::Agent(&r.o.karl), "turn").await;
        asked.unwrap()
    };
    let write = async |number: i64, text: &str| {
        let message = Message::new(&r.program, number, RUN, text);
        let first = first().await;
        let written = s.write_program_message(&message, &first).await.unwrap();
        written.map(|()| first)
    };
    let one = write(2, SAID).await.unwrap();
    let stands = write(2, SAID).await;
    assert!(
        matches!(&stands, Err(NotTaken::Stands(sent)) if sent.first_record == one),
        "{stands:?}"
    );
    assert_eq!(write(2, "another").await, Err(NotTaken::NumberUsed));
    assert_eq!(
        write(1, SAID).await,
        Err(NotTaken::NumberPassed { last: 2 })
    );
    assert_eq!(
        write(3, SAID).await,
        Err(NotTaken::OneUnderWay { number: 2 })
    );
    let end = Came::new(State::NoReply);
    assert!(s.end_program_message(&one, &end).await.unwrap());
    let two = write(3, SAID).await.unwrap();
    assert!(s.end_program_message(&two, &end).await.unwrap());
    let used = write(4, SAID).await;
    assert!(matches!(used, Err(NotTaken::DayUsed { .. })), "{used:?}");
    // **An end is never written over**, and it is never taken back by another
    // ask's first record.
    let late = Came::new(State::NotKnown);
    assert!(!s.end_program_message(&two, &late).await.unwrap());
    s.forget_program_message(&r.program, &first().await)
        .await
        .unwrap();
    let states: Vec<_> = r.rows().await.into_iter().map(|(n, s, _)| (n, s)).collect();
    let no_reply = |n| (n, "no_reply".to_owned());
    assert_eq!(states, [no_reply(2), no_reply(3)]);
}

/// **The app's `Origin` check stands over all but the door's own routes**, a
/// path that nothing serves among them.
///
/// Perturbation: merge the door into the app, and a POST to no route is a 404
/// that no check was asked about.
#[tokio::test]
async fn only_the_doors_own_routes_stand_outside_the_origin_check() {
    let Some(r) = rig(5).await else { return };
    let link = r.o.rig.listener.address();
    let cfg = crate::agents_tests::server_config(r.o.rig.trace_store().as_path(), link);
    let policy = crate::surfaces::gate::Policy::from_config(&cfg);
    let page = axum::Router::new().route("/page", axum::routing::any(async || "the page"));
    let app = crate::surfaces::gate::guard(page, policy);
    let app = crate::surfaces::program_door::beside(r.door.clone(), app);
    let status = async |method: &str, path: &str| {
        let asked = Request::builder().method(method).uri(path);
        let asked = asked.body(Body::empty()).unwrap();
        app.clone().oneshot(asked).await.unwrap().status()
    };
    for path in [
        "/page",
        "/nowhere",
        "/programs/v1/nowhere",
        "/programs/v1",
        "/",
    ] {
        assert_eq!(status("POST", path).await, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(status("GET", "/page").await, StatusCode::OK);
    for path in ["/nowhere", "/programs/v1/nowhere"] {
        assert_eq!(status("GET", path).await, StatusCode::NOT_FOUND, "{path}");
    }
    // The door's own: the key is asked for, and no `Origin`.
    for (method, path) in [
        ("POST", "/programs/v1/messages"),
        ("GET", "/programs/v1/talk"),
    ] {
        assert_eq!(
            status(method, path).await,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
}

/// **A program's message says whose program it is, and its run** (Spec 8, 2.18).
///
/// Perturbation: leave out the run that the program named.
#[tokio::test]
async fn a_programs_message_names_its_owner_and_its_run() {
    let Some(mut r) = rig(5).await else { return };
    r.gate.shut().await;
    r.gate = dial_gate_naming(&r.o).await;
    let (status, said) = r.sends(1, RUN, SAID).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{said}");
    let names = [r.o.bea.as_str(), &RUN.replace(':', "."), RUN].map(|name| Some(name.to_owned()));
    assert_eq!(take_names(&mut r.gate).await.1, names);
}
