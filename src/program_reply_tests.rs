//! What came of a program's message (`src/surfaces/program_door.rs`,
//! `src/store/program_messages.rs`; Spec 2.18), against the real listener,
//! fake connectors and run files in a temporary trace store: the reply, the
//! message whose answer was lost, and the last turn of a talk.

use std::time::Duration;

use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::link::frames::FromClient;
use crate::link::listener::AskPoint;
use crate::program_door_tests::{RUN, Rig, get, message, rig};
use crate::store::identity::digest;
use crate::surfaces::program_door::{Door, lost_told, routes};
use crate::verbs_tests::{SAID, close, take_turn};

/// A server that has stood long enough to say that a message is not known.
const LONG: Duration = Duration::from_secs(61);

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn event(turn: &str, kind: &str, payload: Value) -> String {
    let event = json!({
        "session": "s", "run": RUN, "turn": turn, "sequence": "1", "kind": kind,
        "wall_ms": now(), "payload": payload,
    });
    format!(
        "{{\"n\":1,\"prev\":\"{}\",\"event\":{event}}}\n",
        "0".repeat(64)
    )
}

fn opened(turn: &str, asked: Option<&str>) -> String {
    let payload = asked.map_or(json!({}), |asked| json!({"request": asked}));
    event(turn, "turn.started", payload)
}

/// A whole turn that closed clean, its last generation finished as `finish`.
fn whole(turn: &str, asked: &str, said: &str, finish: &str) -> String {
    [
        opened(turn, Some(asked)),
        event(
            turn,
            "model.output",
            json!({"emission": said, "finish": finish}),
        ),
        event(
            turn,
            "message.assistant",
            json!({"content": [{"type": "text", "text": said}]}),
        ),
        event(
            turn,
            "turn.closed",
            json!({"close": "clean", "reason": null}),
        ),
    ]
    .concat()
}

impl Rig {
    /// The door of a server that started `ago`, with nothing in its memory.
    fn restarts(&mut self, ago: Duration) -> Door {
        let at = self.traces.path().to_owned();
        let door = Door::new(self.o.rig.listener.clone(), at).started_ago(ago);
        self.door = routes(door.clone()).with_state(self.o.rig.store().clone());
        door
    }

    /// [`RUN`]'s trace as the store holds it now, `more` said of its row.
    async fn record(&self, lines: &str, more: &str) {
        let s = self.o.rig.store();
        let feed = "tf-0000000000000001";
        sqlx::query(
            "INSERT INTO trace.feed (feed_id, agent_id, instance, place, joined) \
             VALUES ($1, $2, '0000000000000001', 1, NULL) ON CONFLICT DO NOTHING",
        )
        .bind(feed)
        .bind(&self.o.karl)
        .execute(&s.pool)
        .await
        .unwrap();
        // The store keeps every row of a run: a test alone writes one anew.
        for statement in [
            "ALTER TABLE trace.run DISABLE TRIGGER USER",
            "DELETE FROM trace.run",
        ] {
            sqlx::query(statement).execute(&s.pool).await.unwrap();
        }
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, \
             file_bytes) VALUES ($1, 1, $2, repeat('0', 64), 1, false, $3)",
        )
        .bind(feed)
        .bind(RUN)
        .bind(i64::try_from(lines.len()).unwrap())
        .execute(&s.pool)
        .await
        .unwrap();
        if !more.is_empty() {
            let more = format!("UPDATE trace.run SET {more}");
            sqlx::query(sqlx::AssertSqlSafe(more))
                .execute(&s.pool)
                .await
                .unwrap();
        }
        let dir = self.traces.path().join(&self.o.karl).join(feed);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("run-1.ndjson"), lines).unwrap();
    }

    /// A message that a server before this one sent and never heard of.
    async fn lost(&self, number: i64, text: &str) {
        let s = self.o.rig.store();
        let first = self.record_of_a_turn(Some(&self.program)).await;
        sqlx::query(
            "INSERT INTO program_message (program_id, number, run, text_sha256, text_bytes, \
             first_record) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&self.program)
        .bind(number)
        .bind(RUN)
        .bind(digest(text))
        .bind(i32::try_from(text.len()).unwrap())
        .bind(first)
        .execute(&s.pool)
        .await
        .unwrap();
    }

    /// The first record of a turn that the program, or bea, asked for.
    async fn record_of_a_turn(&self, program: Option<&str>) -> String {
        sqlx::query_scalar(
            "INSERT INTO audit (principal, method, person_id, program_id, target_kind, \
             target_id, action) VALUES ($1, $2, $3, $4, 'agent', $5, 'turn') RETURNING audit_id",
        )
        .bind(program.map_or("person", |_| "program"))
        .bind(program.map_or("session", |_| "program key"))
        .bind(&self.o.bea)
        .bind(program)
        .bind(&self.o.karl)
        .fetch_one(&self.o.rig.store().pool)
        .await
        .unwrap()
    }

    async fn reads(&self, number: i64) -> Value {
        let (status, said) = self.asks(self.held(number, 0)).await;
        assert_eq!(status, StatusCode::OK, "{said}");
        said
    }

    fn held(&self, number: i64, wait: u64) -> Request<axum::body::Body> {
        get(
            &self.key,
            &format!("/programs/v1/messages/{number}?wait={wait}"),
        )
    }

    /// The gate's close of the turn under `id`, whole or cut.
    async fn answers(&mut self, id: u64, text: &str, finish: Option<&str>) {
        let mut close = close("answered", Some(text), None, finish);
        close.run = Some(RUN.to_owned());
        let (close, error) = (Some(close), None);
        self.gate.send(FromClient::Turn { id, close, error }).await;
    }
}

/// The lines as an agent wrote them `ago`, by its own clock.
fn aged(lines: &str, ago: Duration) -> String {
    let (now, then) = (now(), now() - i64::try_from(ago.as_millis()).unwrap());
    let old = |line: &str| {
        let (head, tail) = line.split_once("\"wall_ms\":").unwrap();
        let end = tail.find(|c: char| !c.is_ascii_digit()).unwrap();
        assert!(now - tail[..end].parse::<i64>().unwrap() < 60_000);
        format!("{head}\"wall_ms\":{then}{}\n", &tail[end..])
    };
    lines.lines().map(old).collect()
}

/// State, turn, text and cut, as a message's answer holds them.
fn of(said: &Value) -> [&Value; 4] {
    [&said["state"], &said["turn"], &said["text"], &said["cut"]]
}

/// **A held ask is answered as soon as the message has its end**, with the
/// reply as the gate gave it. A server that started since reads it from the
/// agent's record, waits for one that has not come yet, and says `gone` once
/// a person removed it.
#[tokio::test]
async fn a_held_ask_gets_the_reply_and_the_record_keeps_it() {
    let Some(mut r) = rig(5).await else { return };
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    let waits = json!(["waiting", null, null, null]);
    assert_eq!(json!(of(&r.reads(1).await)), waits);
    let began = tokio::time::Instant::now();
    let (door, ask) = (r.door.clone(), r.held(1, 30));
    let held = tokio::spawn(async move {
        let answered = tower::ServiceExt::oneshot(door, ask)
            .await
            .unwrap()
            .into_body();
        let body = axum::body::to_bytes(answered, 1 << 20).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!held.is_finished(), "it is held open");
    r.answers(id, "I swim across.", Some("length")).await;
    let said = held.await.unwrap();
    let whole_one = json!(["answered", "t-1", "I swim across.", "length"]);
    assert_eq!(json!(of(&said)), whole_one);
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "at its end and not at its time"
    );
    assert_eq!((&said["number"], &said["run"]), (&json!(1), &json!(RUN)));
    assert_eq!(r.sends(1, RUN, SAID).await, (StatusCode::OK, said));

    // After a restart nothing is held, and the record has not come yet.
    r.restarts(Duration::ZERO);
    assert_eq!(
        json!(of(&r.reads(1).await)),
        json!(["waiting", "t-1", null, null])
    );
    r.record(&whole("t-1", SAID, "I swim across.", "length"), "")
        .await;
    assert_eq!(json!(of(&r.reads(1).await)), whole_one);
    // A person dropped the trace: the reply is gone, though the file lags.
    let dropped = format!(
        "closed = true, dropped_by = '{}', dropped_at = now(), dropped_record = '{}'",
        r.o.bea,
        r.record_of_a_turn(None).await
    );
    let turn = whole("t-1", SAID, "I swim across.", "length");
    r.record(&turn, &dropped).await;
    let gone = json!(["gone", "t-1", null, null]);
    assert_eq!(json!(of(&r.reads(1).await)), gone);
    // One that never comes is gone too, once its run is over.
    r.record("", "closed = true").await;
    assert_eq!(json!(of(&r.reads(1).await)), gone);
}

/// **A message whose answer was lost gets the one turn that can be its own**,
/// and nothing is sent again for it. Until the record can hold it, it waits.
///
/// Perturbations: let a record that cannot be read end the look with its
/// error, or give its reply as gone.
#[tokio::test]
async fn a_lost_message_is_found_in_the_record() {
    let Some(mut r) = rig(5).await else { return };
    r.lost(1, SAID).await;
    r.restarts(Duration::ZERO);
    assert_eq!(r.reads(1).await["state"], "waiting", "it may come yet");
    let earlier = whole("t-1", "another", "no", "completed");
    // Its turn stands and is not over, so it is under way.
    r.record(&(earlier.clone() + &opened("t-2", Some(SAID))), "")
        .await;
    assert_eq!(
        json!(of(&r.reads(1).await)),
        json!(["waiting", "t-2", null, null])
    );
    assert_eq!(r.talk().await.1["under_way"], 1);
    assert_eq!(r.refused(2, RUN).await.1["refused"], "one_under_way");
    // A record that cannot be read now keeps nothing under way.
    let file = r.traces.path().join(&r.o.karl);
    let file = file.join("tf-0000000000000001/run-1.ndjson");
    let mode = |mode| {
        let mode = std::os::unix::fs::PermissionsExt::from_mode(mode);
        std::fs::set_permissions(&file, mode).unwrap();
    };
    r.restarts(LONG);
    mode(0o000);
    assert_eq!(r.reads(1).await["state"], "not_known");
    // Nor is it told that the run has no turn yet.
    let read = get(&r.key, "/programs/v1/talk");
    let read = r.door.clone().oneshot(read).await.unwrap();
    assert_eq!(read.status(), StatusCode::SERVICE_UNAVAILABLE);
    mode(0o600);
    let (_, talk) = r.talk().await;
    assert_eq!(talk["under_way"], Value::Null);
    assert_eq!(talk["last_turn"]["turn"], "t-2");
    let turn = whole("t-2", SAID, "yes", "stopped");
    r.record(&(earlier + &turn), "").await;
    let told = json!(["answered", "t-2", "yes", "capacity"]);
    assert_eq!(json!(of(&r.reads(1).await)), told);
    // And no reply is gone for it.
    mode(0o000);
    let uri = "/programs/v1/messages/1";
    let read = r.door.clone().oneshot(get(&r.key, uri)).await.unwrap();
    assert_eq!(read.status(), StatusCode::SERVICE_UNAVAILABLE);
    mode(0o600);
    assert_eq!(json!(of(&r.reads(1).await)), told);
    assert_eq!(r.talk().await.1["under_way"], Value::Null);
    r.no_turn().await;
}

/// **A message that a stopped server left waiting is not known a minute after
/// the next start**, though its program never asks. One that is followed waits
/// on.
#[tokio::test]
async fn a_message_that_a_stopped_server_left_is_not_known_after_the_next_start() {
    let Some(mut r) = rig(5).await else { return };
    let s = r.o.rig.store().clone();
    let state = |n: i64, state: &str| (n, state.to_owned(), None);
    r.lost(1, SAID).await;
    let door = r.restarts(Duration::ZERO);
    lost_told(&s, &door).await.unwrap();
    assert_eq!(r.rows().await, [state(1, "waiting")], "it may come yet");
    let door = r.restarts(LONG);
    lost_told(&s, &door).await.unwrap();
    assert_eq!(r.rows().await, [(1, "not_known".to_owned(), None)]);
    // The next one goes, and it is followed.
    assert_eq!(r.sends(2, RUN, SAID).await.0, StatusCode::ACCEPTED);
    take_turn(&mut r.gate).await;
    lost_told(&s, &door).await.unwrap();
    let rows = [state(1, "not_known"), state(2, "waiting")];
    assert_eq!(r.rows().await, rows);
}

/// **A number that could not be given back** ends its message where it is
/// known that it never left: it is told as refused with its number used, and
/// not by a refusal of the ask, which would say that the number is free (the
/// contract's section 7). Nobody looks for it, and the next one goes.
///
/// Perturbations: answer the refusal without reading the row again; look for
/// the message instead of giving it its end.
#[tokio::test]
async fn a_number_that_could_not_be_given_back_ends_its_message() {
    let Some(mut r) = rig(5).await else { return };
    let s = r.o.rig.store().clone();
    r.restarts(LONG);
    for statement in [
        "CREATE FUNCTION no_delete() RETURNS trigger LANGUAGE plpgsql AS \
         $$BEGIN RAISE 'a planned fault'; END$$",
        "CREATE TRIGGER no_delete BEFORE DELETE ON program_message \
         FOR EACH ROW EXECUTE FUNCTION no_delete()",
    ] {
        sqlx::query(statement).execute(&s.pool).await.unwrap();
    }
    let (reached, release) = r.o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let (door, key) = (r.door.clone(), r.key.clone());
    let body = json!({"number": 1, "run": RUN, "text": SAID});
    let sent = tokio::spawn(async move { door.oneshot(message(&key, body)).await.unwrap() });
    reached.notified().await;
    let waits = r.o.rig.listener.first_waits(&r.o.karl.parse().unwrap());
    release.notify_one();
    assert_eq!(sent.await.unwrap().status(), StatusCode::OK);
    drop(waits);
    r.no_turn().await;
    assert_eq!(r.rows().await, [(1, "refused".to_owned(), None)]);
    assert_eq!(r.sends(2, RUN, SAID).await.0, StatusCode::ACCEPTED);
    take_turn(&mut r.gate).await;
    assert_eq!(r.reads(1).await["state"], "refused");
    r.no_turn().await;
}

/// **Where it cannot be told which turn is its own, it is not known**, and it
/// stands in no other's way: two turns with its text, one that another
/// message has, or one that a person may have asked for. **It can still come
/// to its end.**
#[tokio::test]
async fn a_message_that_cannot_be_told_apart_is_not_known() {
    let Some(mut r) = rig(9).await else { return };
    let one = whole("t-1", SAID, "yes", "completed");
    let two = one.clone() + &whole("t-2", SAID, "yes", "completed");
    r.restarts(LONG);
    r.lost(1, SAID).await;
    r.record(&two, "").await;
    let said = r.reads(1).await;
    assert_eq!(json!(of(&said)), json!(["not_known", null, null, null]));
    assert!(said["why"].is_string());
    let (_, talk) = r.talk().await;
    assert_eq!(talk["under_way"], Value::Null, "another may be sent");
    assert_eq!(talk["last_turn"]["by"], json!({"kind": "not_known"}));
    r.record(&one, "").await;
    assert_eq!(r.reads(1).await["state"], "answered");

    // Its turn is that message's, so the next one with the same text has none.
    r.lost(2, SAID).await;
    assert_eq!(r.reads(2).await["state"], "not_known");
    // A person asked for a turn too, and has had no answer yet.
    r.record(&two, "").await;
    let bea = r.record_of_a_turn(None).await;
    assert_eq!(r.reads(2).await["state"], "not_known");
    // Theirs had its answer long before.
    sqlx::query(
        "INSERT INTO audit (at, principal, method, person_id, target_kind, target_id, action, \
         answers, outcome) SELECT now() - interval '1 hour', principal, method, person_id, \
         target_kind, target_id, action, audit_id, 'ok' FROM audit WHERE audit_id = $1",
    )
    .bind(&bea)
    .execute(&r.o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(json!(of(&r.reads(2).await))[1], "t-2");
}

/// **A line that breaks leaves the message not known**, and the record gives
/// it its end: the turn that closed, or the run that ended first.
#[tokio::test]
async fn a_line_that_broke_is_mended_by_the_record() {
    let Some(mut r) = rig(5).await else { return };
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    let error = crate::link::frames::TurnFault {
        kind: "delivery_lost".to_owned(),
        message: String::new(),
    };
    let lost = FromClient::Turn {
        id,
        close: None,
        error: Some(error),
    };
    r.gate.send(lost).await;
    r.comes_to(1, "not_known").await;
    r.record(&opened("t-1", Some(SAID)), "").await;
    assert_eq!(json!(of(&r.reads(1).await))[1], "t-1");
    assert_eq!(r.rows().await[0].1, "waiting");
    r.record(&opened("t-1", Some(SAID)), "closed = true").await;
    let said = r.reads(1).await;
    assert_eq!(json!(of(&said)), json!(["stopped", "t-1", null, null]));
    assert_eq!(said["why"], "The agent's run ended before the turn did.");
}

/// **A held ask is closed for who may not ask any more**, at the next look.
#[tokio::test]
async fn a_held_ask_ends_with_the_right() {
    let Some(mut r) = rig(5).await else { return };
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    take_turn(&mut r.gate).await;
    let s = r.o.rig.store().clone();
    for (change, word) in [
        (
            "UPDATE program SET key_digest = repeat('0', 64)",
            "key_unknown",
        ),
        (
            "UPDATE person SET enabled = false WHERE name = 'bea'",
            "owner_may_not",
        ),
    ] {
        let ask = r.held(1, 30);
        let door = r.door.clone();
        let held = tokio::spawn(async move {
            let answered = tower::ServiceExt::oneshot(door, ask)
                .await
                .unwrap()
                .into_body();
            let body = axum::body::to_bytes(answered, 1 << 20).await.unwrap();
            serde_json::from_slice::<Value>(&body).unwrap()
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        let began = tokio::time::Instant::now();
        sqlx::query(change).execute(&s.pool).await.unwrap();
        assert_eq!(held.await.unwrap()["refused"], word);
        assert!(
            began.elapsed() < Duration::from_secs(15),
            "{:?}",
            began.elapsed()
        );
        sqlx::query("UPDATE program SET key_digest = $1")
            .bind(digest(&r.key))
            .execute(&s.pool)
            .await
            .unwrap();
    }
}

/// **A number and a wait are the contract's or nothing.**
#[tokio::test]
async fn a_number_and_a_wait_are_judged() {
    let Some(mut r) = rig(5).await else { return };
    assert_eq!(r.sends(7, RUN, SAID).await.0, StatusCode::ACCEPTED);
    take_turn(&mut r.gate).await;
    for (ask, word) in [
        ("0", "malformed"),
        ("07", "malformed"),
        ("+7", "malformed"),
        ("9007199254740992", "malformed"),
        ("7?wait=31", "malformed"),
        ("7?wait=", "malformed"),
        ("7?wait=-1", "malformed"),
        ("7?wait=1&more=1", "malformed"),
        ("7?key=x", "malformed"),
        ("6", "number_unknown"),
        ("8?wait=30", "number_unknown"),
    ] {
        let ask = get(&r.key, &format!("/programs/v1/messages/{ask}"));
        assert_eq!(r.asks(ask).await.1["refused"], word);
    }
    let bare = get(&r.key, "/programs/v1/messages/7");
    assert_eq!(r.asks(bare).await.1["state"], "waiting");
}

/// **The last turn says who opened it, and names no person.**
#[tokio::test]
async fn the_last_turn_says_who_opened_it() {
    let Some(r) = rig(5).await else { return };
    assert_eq!(r.talk().await.1["last_turn"], Value::Null, "no record yet");
    let s = r.o.rig.store().clone();
    let last = async || r.talk().await.1["last_turn"].clone();
    let one = whole("t-1", SAID, "yes", "completed");
    r.record(&one, "").await;
    assert_eq!(
        last().await,
        json!({"turn": "t-1", "by": {"kind": "person"}, "state": "answered", "text": "yes",
            "cut": null})
    );
    // Its own message, and another program's.
    r.lost(4, SAID).await;
    let ended = "UPDATE program_message SET turn = 't-1', state = 'answered', ended_at = now()";
    sqlx::query(ended).execute(&s.pool).await.unwrap();
    let own = json!({"kind": "program", "name": "example", "number": 4});
    assert_eq!(last().await["by"], own);
    sqlx::query(
        "INSERT INTO program (program_id, agent_id, name, name_key, owner, key_digest, day_most) \
         SELECT 'pg-00000000000000aa', agent_id, 'second', 'second', owner, repeat('a', 64), 5 \
         FROM program",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE program_message SET program_id = 'pg-00000000000000aa'")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        last().await["by"],
        json!({"kind": "program", "name": "second"})
    );
    sqlx::query("DELETE FROM program_message")
        .execute(&s.pool)
        .await
        .unwrap();

    r.record(&opened("t-1", None), "").await;
    let by_itself = json!({"turn": "t-1", "by": {"kind": "agent"}, "state": "waiting",
        "text": null, "cut": null});
    assert_eq!(last().await, by_itself);

    // A run that plays on from turn 1: the turn after it is the person's
    // changed message, and a later one is whoever's it is.
    let played = "replay = 'play_on', replayed_run = 'garden', replayed_through = 1";
    let second = one.clone() + &whole("t-2", "changed", "so", "completed");
    let third = second.clone() + &whole("t-3", "on", "so", "completed");
    for (lines, kind) in [
        (&one, "not_known"),
        (&second, "played_on"),
        (&third, "person"),
    ] {
        r.record(lines, played).await;
        assert_eq!(last().await["by"], json!({"kind": kind}));
    }
}

impl Rig {
    /// A turn that a person asked for `asked` ago, and its answer.
    async fn anothers(&self, asked: &str, answered: Option<&str>) {
        let s = self.o.rig.store();
        let mut first: Option<String> = None;
        for (ago, outcome) in [(Some(asked), None), (answered, Some("ok"))] {
            let Some(ago) = ago else { continue };
            let record = sqlx::query_scalar(
                "INSERT INTO audit (at, principal, method, person_id, target_kind, target_id, \
                 action, answers, outcome) VALUES (now() - $1::interval, 'person', 'session', $2, \
                 'agent', $3, 'turn', $4, $5) RETURNING audit_id",
            )
            .bind(ago)
            .bind(&self.o.bea)
            .bind(&self.o.karl)
            .bind(&first)
            .bind(outcome)
            .fetch_one(&s.pool)
            .await
            .unwrap();
            first = Some(record);
        }
    }
}

/// **An ask that never had its answer stands in no message's way for ever**:
/// it is over with the run it was asked in, and with a later ask's answer.
#[tokio::test]
async fn an_old_ask_with_no_answer_stands_in_no_messages_way() {
    let Some(mut r) = rig(5).await else { return };
    r.restarts(LONG);
    r.lost(1, SAID).await;
    let one = whole("t-1", SAID, "yes", "completed");
    r.anothers("2 days", None).await;
    r.record(&one, "").await;
    assert_eq!(r.reads(1).await["state"], "not_known", "it may run yet");
    let hour = "started = to_char(now() - interval '1 hour', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')";
    r.record(&one, hour).await;
    assert_eq!(r.reads(1).await["state"], "answered", "of another run");
    r.lost(2, "and then").await;
    let two = one + &whole("t-2", "and then", "so", "completed");
    r.record(&two, "").await;
    assert_eq!(r.reads(2).await["state"], "not_known");
    // One that came right after it may have gone first, whatever the order of
    // the two records.
    r.anothers("172799.9 seconds", Some("40 hours")).await;
    assert_eq!(r.reads(2).await["state"], "not_known", "it may run yet");
    r.anothers("1 day", Some("20 hours")).await;
    assert_eq!(r.reads(2).await["state"], "answered", "a later one ended");
}

/// **A turn that was not asked in this run is no lost message's**: one that
/// was recorded and is played again, and the changed one to play on from.
#[tokio::test]
async fn a_turn_that_is_played_again_is_no_messages() {
    let Some(mut r) = rig(5).await else { return };
    r.restarts(LONG);
    r.lost(1, SAID).await;
    let played = "replay = 'play_on', replayed_run = 'garden', replayed_through = 1";
    let one = whole("t-1", SAID, "old", "completed");
    r.record(&one, played).await;
    assert_eq!(r.reads(1).await["state"], "not_known");
    let two = whole("t-1", "a", "b", "completed") + &whole("t-2", SAID, "old", "completed");
    r.record(&two, played).await;
    assert_eq!(r.reads(1).await["state"], "not_known");
    r.record(&(one + &whole("t-3", SAID, "new", "completed")), played)
        .await;
    let its_own = json!(["answered", "t-3", "new", null]);
    assert_eq!(json!(of(&r.reads(1).await)), its_own);
}

/// **An agent's clock that runs fast gives no person's turn to a message**:
/// theirs began and ended before it was sent, and its own never came.
#[tokio::test]
async fn a_fast_clock_gives_no_persons_turn_away() {
    let Some(mut r) = rig(5).await else { return };
    r.restarts(LONG);
    r.anothers("350 seconds", Some("330 seconds")).await;
    r.lost(1, SAID).await;
    let theirs = whole("t-1", SAID, "for bea", "completed");
    r.record(&aged(&theirs, Duration::from_secs(290)), "").await;
    let nothing = json!(["not_known", null, null, null]);
    assert_eq!(json!(of(&r.reads(1).await)), nothing);
}

/// **A message whose turn stands in the record is not called not known**,
/// though the server started long ago and its program never asks.
#[tokio::test]
async fn a_lost_message_is_looked_for_before_it_is_not_known() {
    let Some(mut r) = rig(5).await else { return };
    let s = r.o.rig.store().clone();
    r.lost(1, SAID).await;
    let door = r.restarts(LONG);
    r.record(&opened("t-1", Some(SAID)), "").await;
    lost_told(&s, &door).await.unwrap();
    let row = |state: &str| [(1, state.to_owned(), Some("t-1".to_owned()))];
    assert_eq!(r.rows().await, row("waiting"));
    r.record(&whole("t-1", SAID, "yes", "completed"), "").await;
    lost_told(&s, &door).await.unwrap();
    assert_eq!(r.rows().await, row("answered"));
}

/// **An answer too long for one line is read from the record, cut as the gate
/// said**, and one that a person removed is held in no memory either.
#[tokio::test]
async fn a_long_answer_says_that_it_was_cut_and_a_removed_one_is_forgotten() {
    let Some(mut r) = rig(5).await else { return };
    assert_eq!(r.sends(1, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    let long = "the answer is too long to send in one message";
    let mut close = close("stopped", None, Some(long), Some("length"));
    close.run = Some(RUN.to_owned());
    let (close, error) = (Some(close), None);
    r.gate.send(FromClient::Turn { id, close, error }).await;
    r.comes_to(1, "answered").await;
    r.record(&whole("t-1", SAID, "yes", "length"), "").await;
    let cut = json!(["answered", "t-1", "yes", "length"]);
    assert_eq!(json!(of(&r.reads(1).await)), cut);

    assert_eq!(r.sends(2, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    r.answers(id, "held", None).await;
    r.comes_to(2, "answered").await;
    r.record("", "").await;
    assert_eq!(r.reads(2).await["text"], "held");
    let dropped = format!(
        "closed = true, dropped_by = '{}', dropped_at = now(), dropped_record = '{}'",
        r.o.bea,
        r.record_of_a_turn(None).await
    );
    let gone = dropped.clone();
    // An older message's run being gone takes nothing from this one.
    r.record("", "").await;
    assert_eq!(r.sends(3, RUN, SAID).await.0, StatusCode::ACCEPTED);
    let (id, _) = take_turn(&mut r.gate).await;
    r.answers(id, "the third", None).await;
    r.comes_to(3, "answered").await;
    let s = r.o.rig.store().clone();
    for statement in [
        "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, file_bytes) \
         VALUES ('tf-0000000000000001', 2, 'an-older-run', repeat('0', 64), 2, true, 0)",
        "UPDATE program_message SET run = 'an-older-run' WHERE number = 1",
    ] {
        sqlx::query(statement).execute(&s.pool).await.unwrap();
    }
    let dropped = format!("UPDATE trace.run SET {dropped} WHERE run_n = 2");
    let dropped = sqlx::query(sqlx::AssertSqlSafe(dropped));
    dropped.execute(&s.pool).await.unwrap();
    assert_eq!(r.reads(1).await["state"], "gone");
    assert_eq!(r.reads(3).await["text"], "the third");
    r.record("", &gone).await;
    assert_eq!(r.reads(3).await["state"], "gone");
    // Were the row to change back, nothing would be left to give.
    r.record("", "").await;
    assert_eq!(r.reads(3).await["text"], Value::Null);
}
