//! **A person's answer to a held turn at the server** (the operator
//! contract's section 8.17, version 9): a release or a refusal is asked only
//! where the person's grants on the agent carry its line, the connection's
//! ceiling grants it and the connection stated `hold`. It has its first
//! record before its frame, the line, the run and the turn beside it, and its
//! outcome when its answer lands; and the answer is checked at the door
//! against the held turn asked. Fake admin-cons drive a real listener, as
//! `link::tests` does.
//!
//! Every perturbation below names its guard, and was measured with the guard
//! removed.

use super::admin_service::{self, HeldAnswer};
use super::frames::{FromClient, Plane, Principal, Refusal, ToClient, VerbOutcome, capability};
use super::held_turn::HeldTurnAnswer;
use super::listener::{Asker, VerbError};
use super::tests::{Fake, Lab, Registered, SOON, person_as, position, show_answer};
use crate::store::AgentId;
use serde_json::json;
use std::time::Duration;

const RUN: &str = "0123456789abcdef";
const TURN: &str = "t-7";

/// admin-con with `ceiling`, stating `hold` where `holds` says so, admitted:
/// its admission's `show` answered and landed, the replay caught up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], holds: bool) -> Fake {
    let (mut fake, id) = admitting(lab, agent, ceiling, holds).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(show_answer(&agent.name, "idle", None)),
        error: None,
    })
    .await;
    assert!(matches!(fake.recv().await, Some(ToClient::Landed { id: landed }) if landed == id));
    fake.send(FromClient::CaughtUp).await;
    lab.wait_for(&agent.id, "connected", |a| a.admin.connected)
        .await;
    fake
}

/// admin-con's hello, as [`admitted`] sends it, answered: the admission's
/// `show` asked, its id, and the replay not yet caught up.
async fn admitting(lab: &Lab, agent: &Registered, ceiling: &[&str], holds: bool) -> (Fake, u64) {
    let mut fake = lab.connect(&agent.admin).await;
    let mut capabilities = vec![
        capability::CLOSE_SHOW.to_owned(),
        capability::LOOP.to_owned(),
        capability::GATE.to_owned(),
        capability::PROMPT.to_owned(),
        capability::CHECK.to_owned(),
        capability::SEED.to_owned(),
        capability::MOVE.to_owned(),
    ];
    if holds {
        capabilities.push(capability::HOLD.to_owned());
    }
    fake.send(FromClient::Hello {
        agent: agent.name.clone(),
        plane: Plane::Admin,
        tail: Some(position(100)),
        ceiling: Some(ceiling.iter().map(|v| (*v).to_owned()).collect()),
        door: Some(true),
        capabilities: Some(capabilities),
        no_transfer: None,
        uid: None,
    })
    .await;
    match fake.recv().await {
        Some(ToClient::HelloAnswer { .. }) => {}
        other => panic!("expected the hello answer, got {other:?}"),
    }
    let id = match fake.recv().await {
        Some(ToClient::Verb { id, verb, .. }) if verb == "show" => id,
        other => panic!("expected the server's show, got {other:?}"),
    };
    (fake, id)
}

/// One audit record of a held turn's lines: identity, action, what it
/// answers, its outcome, its refusal.
type Row = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// The first records alone: neither a refusal nor an outcome.
fn firsts(rows: Vec<Row>) -> Vec<Row> {
    rows.into_iter()
        .filter(|r| r.2.is_none() && r.4.is_none())
        .collect()
}

/// Every refusal of a held turn's two lines on the agent, oldest first: its
/// action, its outcome and its reason.
async fn refusals(lab: &Lab, agent: &AgentId) -> Vec<(String, Option<String>, Option<String>)> {
    records(lab, agent)
        .await
        .into_iter()
        .filter(|r| r.4.is_some())
        .map(|r| (r.1, r.3, r.4))
        .collect()
}

/// Every audit record of a held turn's two lines on the agent by a person,
/// oldest first.
async fn records(lab: &Lab, agent: &AgentId) -> Vec<Row> {
    sqlx::query_as(
        "SELECT audit_id, action, answers, outcome, refusal FROM audit \
         WHERE target_id = $1 AND principal = 'person' \
         AND action IN ('release-turn', 'refuse-turn') \
         ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
}

/// The outcome answering `first`, once written, or `None` where none is
/// written within the wait.
async fn outcome_of(lab: &Lab, first: &str) -> Option<String> {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let outcome: Option<String> =
            sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
                .bind(first)
                .fetch_optional(&lab.store.pool)
                .await
                .unwrap();
        if outcome.is_some() || tokio::time::Instant::now() >= until {
            return outcome;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Nothing arrives on the fake within a short wait.
async fn nothing_sent(fake: &mut Fake) {
    if let Ok(frame) = tokio::time::timeout(Duration::from_millis(300), fake.recv()).await {
        panic!("nothing was to reach admin-con, got {frame:?}");
    }
}

/// admin's answer to `verb` at exit `code`, its object `answer`.
fn ran(agent: &str, verb: &str, code: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: agent.into(),
        exit_code: Some(code),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

fn release() -> HeldTurnAnswer {
    HeldTurnAnswer::new(HeldAnswer::Release, RUN, TURN).unwrap()
}

/// The next `held_turn` frame's id, its members checked.
async fn next_held(fake: &mut Fake, line: &str, person_id: &str) -> u64 {
    match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the held turn's answer")
    {
        Some(ToClient::HeldTurn {
            id,
            principal,
            answer,
            run,
            turn,
        }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: person_id.to_owned()
                }
            );
            assert_eq!(answer.line(), line);
            assert_eq!((run.as_str(), turn.as_str()), (RUN, TURN));
            id
        }
        other => panic!("expected a held_turn, got {other:?}"),
    }
}

/// **A held turn's answer is judged when it is made** (the contract's
/// section 8.17): a run and a turn of 1 to 256 bytes with no control
/// character are taken; an empty one, one past 256 bytes, and one holding
/// a control character are refused, naming which.
#[test]
fn a_held_turns_answer_is_judged_when_it_is_made() {
    let held = HeldTurnAnswer::new(HeldAnswer::Refuse, RUN, &"t".repeat(256)).unwrap();
    assert_eq!(held.line(), "refuse-turn");
    assert_eq!(held.run(), RUN);
    for (run, turn, names) in [
        ("", TURN, "run"),
        (RUN, "", "turn"),
        (RUN, &"t".repeat(257) as &str, "turn"),
        ("r\u{0}", TURN, "run"),
        (RUN, "t\u{9f}", "turn"),
    ] {
        let why = HeldTurnAnswer::new(HeldAnswer::Release, run, turn).unwrap_err();
        assert!(why.contains(names), "{why}");
    }
}

/// **A held turn's answer is sent only where the ceiling, the capability
/// and the grant carry it** (the contract's section 8.17, Spec 2.13): to an
/// admin-con that stated no `hold`, and to one whose ceiling lacks the line,
/// it is refused outside the ceiling; to a person holding no grant on the
/// agent it is refused as an unknown agent, and to one whose roles lack the
/// line, the seeded `observer`, as not granted; nothing reaches admin-con,
/// no first record is written, and each refusal is its one record: the
/// line, its reason and no outcome. The seeded `operator` carries both
/// lines.
///
/// Perturbations (each measured 2026-12-16): drop the `hold` check in the
/// listener, and the answer reaches the admin-con that stated none; seed
/// the two lines into `observer`, and the observer's answer is sent; write
/// no refusal's record, and the refusals' rows are missing.
#[tokio::test]
async fn a_held_turns_answer_is_sent_only_where_the_ceiling_the_capability_and_the_grant_carry_it()
{
    let Some(lab) = Lab::open().await else { return };
    let nine = admin_service::lines(9);

    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &nine, false).await;
    assert_eq!(lab.listener.takes_holds(&karl.id), Some(false));
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let refused = lab
        .listener
        .held_turn_for_person(&operator, &karl.id, release())
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "release-turn"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;

    let otto = lab.register("otto").await;
    let mut fake = admitted(&lab, &otto, &admin_service::lines(8), true).await;
    assert_eq!(lab.listener.takes_holds(&otto.id), Some(true));
    let operator = person_as(&lab.store, &otto.id, Some("operator")).await;
    let refused = lab
        .listener
        .held_turn_for_person(&operator, &otto.id, release())
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "release-turn"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;

    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &nine, true).await;
    let nobody = person_as(&lab.store, &ada.id, None).await;
    let refused = lab
        .listener
        .held_turn_for_person(&nobody, &ada.id, release())
        .await;
    assert!(matches!(refused, Err(VerbError::NoGrant)), "{refused:?}");
    let observer = person_as(&lab.store, &ada.id, Some("observer")).await;
    for (answer, line) in [
        (HeldAnswer::Release, "release-turn"),
        (HeldAnswer::Refuse, "refuse-turn"),
    ] {
        let refused = lab
            .listener
            .held_turn_for_person(
                &observer,
                &ada.id,
                HeldTurnAnswer::new(answer, RUN, TURN).unwrap(),
            )
            .await;
        assert!(
            matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == line),
            "{refused:?}"
        );
    }
    nothing_sent(&mut fake).await;
    for agent in [&karl.id, &otto.id, &ada.id] {
        let firsts = firsts(records(&lab, agent).await);
        assert!(firsts.is_empty(), "no first record: {firsts:?}");
    }
    let hold = "admin-con did not state the hold capability";
    let ceiling = "outside the connection's ceiling";
    let grant = "no grant on the agent";
    let roles = "the roles held on the agent do not carry the verb";
    for (agent, expected) in [
        (&karl.id, vec![("release-turn", hold)]),
        (&otto.id, vec![("release-turn", ceiling)]),
        (
            &ada.id,
            vec![
                ("release-turn", grant),
                ("release-turn", roles),
                ("refuse-turn", roles),
            ],
        ),
    ] {
        assert_eq!(
            refusals(&lab, agent).await,
            expected
                .into_iter()
                .map(|(line, why)| (line.to_owned(), None, Some(why.to_owned())))
                .collect::<Vec<_>>(),
            "{agent}"
        );
    }
    let operator = lab.store.role("operator").await.unwrap().unwrap();
    assert!(
        crate::store::identity::HOLD_LINES
            .iter()
            .all(|line| operator.verbs.iter().any(|v| v == line)),
        "{:?}",
        operator.verbs
    );
}

/// **A role may carry `refuse-turn` without `release-turn`** (the
/// contract's section 8.17, Spec 2.13): each answer is judged on its own
/// line, so a person whose role carries `refuse-turn` alone is refused a
/// release as not granted, nothing sent and the refusal its one record, and
/// is let refuse: the frame goes, and its first record is answered `ok`.
/// The role is the test's own, carrying `show` and `refuse-turn`, and is
/// removed at the end, since the link's tests share one store.
///
/// Perturbation (measured 2026-12-16): judge both answers on
/// `refuse-turn`'s line, and the release is sent.
#[tokio::test]
async fn a_role_carrying_refuse_turn_alone_is_refused_a_release_and_may_refuse() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    let role = format!("refuser-{}", uuid::Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO role (name, scope, verbs) VALUES ($1, 'agent', ARRAY['show', 'refuse-turn'])",
    )
    .bind(&role)
    .execute(&lab.store.pool)
    .await
    .unwrap();
    let person = person_as(&lab.store, &ada.id, Some(&role)).await;

    let refused = lab
        .listener
        .held_turn_for_person(&person, &ada.id, release())
        .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "release-turn"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    assert_eq!(
        refusals(&lab, &ada.id).await,
        [(
            "release-turn".to_owned(),
            None,
            Some("the roles held on the agent do not carry the verb".to_owned())
        )]
    );

    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .held_turn_for_person(
                    &person,
                    &agent,
                    HeldTurnAnswer::new(HeldAnswer::Refuse, RUN, TURN).unwrap(),
                )
                .await
        })
    };
    let id = next_held(&mut fake, "refuse-turn", &person.person_id).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "refuse-turn",
            0,
            json!({"kind": "turn_refused", "run": RUN, "turn": TURN}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.answer.unwrap()["kind"], "turn_refused");
    let firsts = firsts(records(&lab, &ada.id).await);
    assert_eq!(
        firsts.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(),
        ["refuse-turn"]
    );
    assert_eq!(outcome_of(&lab, &firsts[0].0).await.as_deref(), Some("ok"));

    sqlx::query("DELETE FROM role_grant WHERE role = $1")
        .bind(&role)
        .execute(&lab.store.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM role WHERE name = $1")
        .bind(&role)
        .execute(&lab.store.pool)
        .await
        .unwrap();
}

/// **A held turn's answer reaches admin-con, and its record names the
/// turn** (the contract's section 8.17, Spec 2.13): the frame carries the
/// person, the answer, the run and the turn; the first record's action is
/// the answer's line, and beside it the answer's record names the line,
/// the run and the turn. `turn_released` naming them is the answer, `ok`;
/// a refusal's `not_held` at exit 1 is carried as it came, `failed`.
///
/// Perturbation (measured 2026-12-16): write no record beside the answer's
/// first, and the record is missing.
#[tokio::test]
async fn a_held_turns_answer_reaches_admin_con_and_its_record_names_the_turn() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;

    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .held_turn_for_person(&person, &agent, release())
                .await
        })
    };
    let id = next_held(&mut fake, "release-turn", &person.person_id).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "release-turn",
            0,
            json!({"kind": "turn_released", "run": RUN, "turn": TURN}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.answer.unwrap()["kind"], "turn_released");

    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .held_turn_for_person(
                    &person,
                    &agent,
                    HeldTurnAnswer::new(HeldAnswer::Refuse, RUN, TURN).unwrap(),
                )
                .await
        })
    };
    let id = next_held(&mut fake, "refuse-turn", &person.person_id).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "refuse-turn",
            1,
            json!({"kind": "not_held", "run": RUN, "turn": TURN}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.exit_code, Some(1));
    assert_eq!(done.answer.unwrap()["kind"], "not_held");

    let firsts = firsts(records(&lab, &ada.id).await);
    assert_eq!(
        firsts.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(),
        ["release-turn", "refuse-turn"]
    );
    assert_eq!(outcome_of(&lab, &firsts[0].0).await.as_deref(), Some("ok"));
    assert_eq!(
        outcome_of(&lab, &firsts[1].0).await.as_deref(),
        Some("failed")
    );
    let rows = lab.store.held_answers(&ada.id).await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (
                r.first_record.as_str(),
                r.line.as_str(),
                r.run.as_str(),
                r.turn.as_str(),
                r.person_id.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                firsts[0].0.as_str(),
                "release-turn",
                RUN,
                TURN,
                person.person_id.as_str()
            ),
            (
                firsts[1].0.as_str(),
                "refuse-turn",
                RUN,
                TURN,
                person.person_id.as_str()
            ),
        ]
    );
}

/// **An answer naming another turn, or the other answer, is refused at the
/// door** (the contract's section 8.17): a `turn_released` naming another
/// turn, one naming another run, and a `turn_refused` for a release are
/// each the peer's protocol violation, refused as malformed, the connection
/// closed and the ask's first record left without an outcome.
///
/// Perturbation (measured 2026-12-16): take a held turn's answer without
/// checking it names what was sent, and the first is answered.
#[tokio::test]
async fn an_answer_naming_another_turn_is_refused_at_the_door() {
    let Some(lab) = Lab::open().await else { return };
    for (name, answer) in [
        (
            "karl",
            json!({"kind": "turn_released", "run": RUN, "turn": "t-8"}),
        ),
        (
            "otto",
            json!({"kind": "turn_released", "run": "fedcba9876543210", "turn": TURN}),
        ),
        (
            "ada",
            json!({"kind": "turn_refused", "run": RUN, "turn": TURN}),
        ),
    ] {
        let agent = lab.register(name).await;
        let mut fake = admitted(&lab, &agent, &admin_service::lines(9), true).await;
        let person = person_as(&lab.store, &agent.id, Some("operator")).await;
        let asked = {
            let (listener, id_, person_) = (lab.listener.clone(), agent.id.clone(), person.clone());
            tokio::spawn(async move {
                listener
                    .held_turn_for_person(&person_, &id_, release())
                    .await
            })
        };
        let id = next_held(&mut fake, "release-turn", &person.person_id).await;
        fake.send(FromClient::Verb {
            id,
            outcome: Some(ran(&agent.name, "release-turn", 0, answer.clone())),
            error: None,
        })
        .await;
        fake.expect_refusal_frame(Refusal::Malformed).await;
        let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
        assert!(answered.is_err(), "{name}: {answered:?}");
        let recorded = records(&lab, &agent.id).await;
        assert_eq!(recorded.len(), 1, "{name}: the first alone: {recorded:?}");
        assert_eq!(firsts(recorded).len(), 1, "{name}: with no outcome");
    }
}

/// **A held turn's lines are never asked as plain verbs** (the contract's
/// sections 8.17 and 8.18): `release-turn`, `refuse-turn` and
/// `install-tables` named as a verb are the server's own refusal, before
/// any record, and nothing reaches admin-con.
///
/// Perturbation (measured 2026-12-16): drop the three from
/// `Act::is_typed_line_as_verb`, and `release-turn` is not refused.
#[tokio::test]
async fn a_held_turns_lines_are_never_asked_as_plain_verbs() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    for line in ["release-turn", "refuse-turn", "install-tables"] {
        let refused =
            tokio::time::timeout(SOON, lab.listener.verb_for_person(&person, &karl.id, line))
                .await
                .expect("answered at once");
        assert!(
            matches!(&refused, Err(VerbError::Server(why)) if why.contains("its own act")),
            "{line}: {refused:?}"
        );
    }
    nothing_sent(&mut fake).await;
    assert!(records(&lab, &karl.id).await.is_empty(), "no record");
}

/// **The answer's record holds its shape and is append-only** (migration
/// `0076`): a line of the two, a run and a turn of 1 to 256 bytes with no
/// control character are written; another line, an empty run, a turn past
/// 256 bytes, and one holding a C0 or C1 control are refused; the row is
/// never updated, deleted or truncated.
///
/// Perturbation (measured 2026-12-16): drop the turn's control-character
/// check from the table, and the C1 control is written.
#[tokio::test]
async fn the_answers_record_holds_its_shape_and_is_append_only() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let s = &lab.store;
    let first = |n: u32| format!("au-{n:016x}");
    let long = "t".repeat(256);
    assert!(
        s.record_held_answer(
            &first(1),
            &ada.id,
            &person.person_id,
            "release-turn",
            RUN,
            &long
        )
        .await
        .is_ok()
    );
    let past = "t".repeat(257);
    for (n, line, run, turn) in [
        (2, "install-tables", RUN, TURN),
        (3, "refuse-turn", "", TURN),
        (4, "refuse-turn", RUN, past.as_str()),
        (5, "refuse-turn", RUN, "t\u{1b}7"),
        (6, "refuse-turn", RUN, "t\u{85}7"),
    ] {
        assert!(
            s.record_held_answer(&first(n), &ada.id, &person.person_id, line, run, turn)
                .await
                .is_err(),
            "{line} {run:?} {turn:?}"
        );
    }
    for statement in [
        "UPDATE held_answer SET turn = 'x'",
        "DELETE FROM held_answer",
        "TRUNCATE held_answer",
    ] {
        let refused = sqlx::query(statement).execute(&s.pool).await;
        assert!(refused.is_err(), "{statement}");
    }
    assert_eq!(s.held_answers(&ada.id).await.unwrap().len(), 1);
}

/// A `turn.path` record of the held turn in `run`, live, at `offset`.
fn turn_path(offset: u64, run: &str, payload: serde_json::Value) -> FromClient {
    FromClient::Event {
        position: position(offset),
        replayed: false,
        event: crate::traceview::TraceEvent {
            seq: offset,
            mark: None,
            run: Some(run.into()),
            turn: Some(TURN.into()),
            kind: Some("turn.path".into()),
            raw: json!({"kind": "turn.path", "run": run, "turn": TURN, "wall_ms": 1, "payload": payload}),
            replayed: false,
        },
    }
}

/// A `held` payload whose deadline is `deadline_ms`.
fn held_payload(deadline_ms: u64) -> serde_json::Value {
    json!({
        "state": "held",
        "risky": [{"word": "wipe", "risky_verb": "remove"}],
        "english": "wipe the logs",
        "ste": "clean the logs",
        "hold_ms": 300000,
        "deadline_ns": 1,
        "deadline_wall_ms": deadline_ms
    })
}

/// Now, plus `ms`, in Unix milliseconds.
fn from_now(ms: i64) -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis() + ms).unwrap()
}

/// Waits until the agent's hold stands or not, as `stands` says.
async fn wait_hold(lab: &Lab, agent: &AgentId, stands: bool) {
    let until = tokio::time::Instant::now() + SOON;
    while lab.listener.hold(agent).is_some() != stands {
        assert!(
            tokio::time::Instant::now() < until,
            "the hold never came to {stands}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The next `held_turn` frame's id, any acknowledgement before it passed.
async fn next_held_past_acks(fake: &mut Fake) -> u64 {
    loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("the held turn's answer")
        {
            Some(ToClient::HeldTurn { id, .. }) => return id,
            Some(ToClient::Ack { .. }) => continue,
            other => panic!("expected a held_turn, got {other:?}"),
        }
    }
}

/// The service's `busy`, as admin-con carries it.
fn busy(id: u64) -> FromClient {
    FromClient::Verb {
        id,
        outcome: None,
        error: Some(super::frames::VerbFault {
            kind: super::frames::VerbFault::BUSY.into(),
            message: "the service holds run r-1 of this agent; release-turn did not run".into(),
        }),
    }
}

/// **The hold is read from the trace and cleared by its end** (Spec 6.3,
/// 7.10): a live `held` record sets the agent's hold, another turn's end
/// leaves it, its own `refused` clears it, and a record of a later run
/// clears a hold set again.
///
/// Perturbation (measured 2026-12-16): read no hold in the listener's
/// event landing, and the hold never stands.
#[tokio::test]
async fn the_hold_is_read_from_the_trace_and_cleared_by_its_end() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    assert!(lab.listener.hold(&ada.id).is_none());
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let hold = lab.listener.hold(&ada.id).unwrap();
    assert_eq!((hold.run.as_str(), hold.turn.as_str()), (RUN, TURN));
    assert_eq!(hold.english.as_deref(), Some("wipe the logs"));

    let mut other = turn_path(
        210,
        RUN,
        json!({"state": "released", "line": "release-turn", "uid": 0}),
    );
    if let FromClient::Event { event, .. } = &mut other {
        event.turn = Some("t-8".into());
    }
    fake.send(other).await;
    fake.send(turn_path(
        220,
        RUN,
        json!({"state": "refused", "cause": "stop"}),
    ))
    .await;
    wait_hold(&lab, &ada.id, false).await;

    fake.send(turn_path(230, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    fake.send(turn_path(
        240,
        "fedcba9876543210",
        json!({"state": "rephrase", "english": "x", "in_a_row": 1}),
    ))
    .await;
    wait_hold(&lab, &ada.id, false).await;
}

/// **A `not_held` naming the hold clears it, and a `show` asked after the
/// hold was read that answers unloaded clears it** (the contract's section
/// 8.17: a worker that died writes no end of its hold).
///
/// Perturbation (measured 2026-12-16): clear nothing at a `not_held`, and
/// the hold stands after it.
#[tokio::test]
async fn a_not_held_or_an_unloaded_show_clears_the_hold() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move { listener.answer_hold(&person, &agent, release(), SOON).await })
    };
    let id = next_held_past_acks(&mut fake).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "release-turn",
            1,
            json!({"kind": "not_held", "run": RUN, "turn": TURN}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(
        matches!(&done, super::listener::HoldAsked::Answered(Ok(o)) if o.answer.as_ref().unwrap()["kind"] == "not_held"),
        "{done:?}"
    );
    wait_hold(&lab, &ada.id, false).await;

    fake.send(turn_path(210, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let shown = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            let admission = listener.admit_ask(&person.person_id).unwrap();
            listener
                .ask_as_person(
                    admission,
                    &person,
                    &agent,
                    super::listener::Act::Verb("show".into()),
                )
                .await
                .unwrap()
                .answer()
                .await
        })
    };
    let id = loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("the show")
        {
            Some(ToClient::Verb { id, verb, .. }) if verb == "show" => break id,
            Some(ToClient::Ack { .. }) => continue,
            other => panic!("expected the show, got {other:?}"),
        }
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(show_answer(&ada.name, "unloaded", None)),
        error: None,
    })
    .await;
    tokio::time::timeout(SOON, shown)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    wait_hold(&lab, &ada.id, false).await;
}

/// The next `held_turn` frame's id and answer, any acknowledgement before
/// it passed.
async fn next_answer_past_acks(fake: &mut Fake) -> (u64, HeldAnswer) {
    loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("the held turn's answer")
        {
            Some(ToClient::HeldTurn { id, answer, .. }) => return (id, answer),
            Some(ToClient::Ack { .. }) => continue,
            other => panic!("expected a held_turn, got {other:?}"),
        }
    }
}

/// The next frame of `want`, each frame of the other answer told `busy`.
async fn next_of(fake: &mut Fake, want: HeldAnswer) -> u64 {
    loop {
        let (id, answer) = next_answer_past_acks(fake).await;
        if answer == want {
            return id;
        }
        fake.send(busy(id)).await;
    }
}

/// admin's word that the turn is refused.
fn turn_refused(id: u64, agent: &str) -> FromClient {
    FromClient::Verb {
        id,
        outcome: Some(ran(
            agent,
            "refuse-turn",
            0,
            json!({"kind": "turn_refused", "run": RUN, "turn": TURN}),
        )),
        error: None,
    }
}

/// A turn held on `ada`, its admin-con, and a person who may answer it.
async fn held_for_presses(lab: &Lab) -> (Registered, Fake, Asker) {
    lab.listener.set_hold_reask(Duration::from_millis(400));
    let ada = lab.register("ada").await;
    let mut fake = admitted(lab, &ada, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(lab, &ada.id, true).await;
    (ada, fake, person)
}

type Pressed = tokio::task::JoinHandle<super::listener::HoldAsked>;

fn press(lab: &Lab, agent: &AgentId, person: &Asker, answer: HeldAnswer) -> Pressed {
    let (listener, agent, person) = (lab.listener.clone(), agent.clone(), person.clone());
    let held = HeldTurnAnswer::new(answer, RUN, TURN).unwrap();
    tokio::spawn(async move { listener.answer_hold(&person, &agent, held, SOON).await })
}

/// What the press was told.
async fn told(pressed: Pressed) -> super::listener::HoldAsked {
    tokio::time::timeout(SOON, pressed).await.unwrap().unwrap()
}

/// **A refusal takes a release's place in the asking again when it is sent,
/// and a release never takes a refusal's** (the Planner's review of #459,
/// m1, and its ruling of 2026-12-30): a release that woke, read that the
/// asking was still its own, and stands before its frame is not sent once
/// the refusal was; its first is answered `failed` and its press is told. A
/// release pressed while a refusal is asked again is told which answer is
/// asked.
///
/// Perturbations (measured 2026-12-30): send the release without the look
/// at its frame, and it goes out behind the refusal; let a refusal take the
/// place at its `busy` alone, and the same.
#[tokio::test]
async fn a_refusal_takes_a_releases_place_in_the_asking_again() {
    use super::listener::{AskPoint, HoldAsked};
    let Some(lab) = Lab::open().await else { return };
    let (ada, mut fake, person) = held_for_presses(&lab).await;

    let released = press(&lab, &ada.id, &person, HeldAnswer::Release);
    let id = next_of(&mut fake, HeldAnswer::Release).await;
    let (before_its_frame, go) = lab.listener.pause_ask_at(AskPoint::UnderHold);
    fake.send(busy(id)).await;
    tokio::time::timeout(SOON, before_its_frame.notified())
        .await
        .expect("the release is asked again");

    // The refusal is sent and not yet answered.
    let refused = press(&lab, &ada.id, &person, HeldAnswer::Refuse);
    let (id, answer) = next_answer_past_acks(&mut fake).await;
    assert_eq!(answer, HeldAnswer::Refuse);
    go.notify_one();
    let done = told(released).await;
    assert!(
        matches!(done, HoldAsked::Superseded(HeldAnswer::Refuse)),
        "{done:?}"
    );
    let asked: Vec<Row> = records(&lab, &ada.id)
        .await
        .into_iter()
        .filter(|r| r.1 == "release-turn" && r.2.is_none())
        .collect();
    assert_eq!(asked.len(), 2, "the release was asked twice: {asked:?}");
    assert_eq!(
        outcome_of(&lab, &asked[1].0).await.as_deref(),
        Some("failed"),
        "the ask that was not sent"
    );
    fake.send(busy(id)).await;
    let (id, answer) = next_answer_past_acks(&mut fake).await;
    assert_eq!(answer, HeldAnswer::Refuse, "the refusal is asked again");
    fake.send(busy(id)).await;

    // A release pressed now is told the refusal is asked.
    let again = press(&lab, &ada.id, &person, HeldAnswer::Release);
    let id = next_of(&mut fake, HeldAnswer::Release).await;
    fake.send(busy(id)).await;
    let done = told(again).await;
    assert!(
        matches!(done, HoldAsked::AlreadyAsking(HeldAnswer::Refuse)),
        "{done:?}"
    );

    let id = next_of(&mut fake, HeldAnswer::Refuse).await;
    fake.send(turn_refused(id, &ada.name)).await;
    let done = told(refused).await;
    assert!(
        matches!(&done, HoldAsked::Answered(Ok(o)) if o.answer.as_ref().unwrap()["kind"] == "turn_refused"),
        "{done:?}"
    );
    assert_eq!(lab.listener.hold(&ada.id).unwrap().asking, None);
}

/// **A release is not sent, or sent again, behind a refusal pressed after
/// it** (Spec 7.10), though the refusal is answered at once and never asked
/// again: one still before its first frame, and one whose `busy` comes after
/// the refusal was sent. A release pressed after the refusal is a new word
/// and is sent.
///
/// Perturbations (measured 2026-12-30): send the release without the look at
/// its frame, and the first goes out; ask again on `busy` with no look at the
/// refusal, and the second is not told at its `busy`.
#[tokio::test]
async fn a_release_is_not_sent_behind_a_refusal_answered_at_once() {
    use super::listener::{AskPoint, HoldAsked};
    let Some(lab) = Lab::open().await else { return };
    let (ada, mut fake, person) = held_for_presses(&lab).await;
    // A gap past every wait of this test: what is told, is told at once.
    lab.listener.set_hold_reask(Duration::from_secs(60));

    let sent = press(&lab, &ada.id, &person, HeldAnswer::Release);
    let first = next_of(&mut fake, HeldAnswer::Release).await;
    let (before_its_frame, go) = lab.listener.pause_ask_at(AskPoint::UnderHold);
    // Another person's, since one person's second ask is held while the
    // first is in flight.
    let other = person_as(&lab.store, &ada.id, Some("operator")).await;
    let unsent = press(&lab, &ada.id, &other, HeldAnswer::Release);
    tokio::time::timeout(SOON, before_its_frame.notified())
        .await
        .expect("the second release is asked");
    let refused = press(&lab, &ada.id, &person, HeldAnswer::Refuse);
    let (id, answer) = next_answer_past_acks(&mut fake).await;
    assert_eq!(answer, HeldAnswer::Refuse);
    fake.send(turn_refused(id, &ada.name)).await;
    let done = told(refused).await;
    assert!(matches!(done, HoldAsked::Answered(Ok(_))), "{done:?}");

    go.notify_one();
    fake.send(busy(first)).await;
    for (which, release) in [("before its frame", unsent), ("at its busy", sent)] {
        let done = told(release).await;
        assert!(
            matches!(done, HoldAsked::Superseded(HeldAnswer::Refuse)),
            "{which}: {done:?}"
        );
    }

    let later = press(&lab, &ada.id, &person, HeldAnswer::Release);
    let (_, answer) = next_answer_past_acks(&mut fake).await;
    assert_eq!(answer, HeldAnswer::Release, "a new word is sent");
    later.abort();
}

/// **A hold rebuilt from the backfill clears on the admission's unloaded
/// `show`** (the Planner's review of #459, M1): after a restart the
/// server asks the admission's `show` before it reads the replay, so a
/// replayed hold is read after the ask, yet admin-con runs that `show`
/// after the opening's boundary, past the hold's record. A worker that died
/// while held wrote no end, and its hold goes with the `show`'s unloaded
/// answer. A live hold read after a `show` was asked still stands at its
/// unloaded answer.
///
/// Perturbation (measured 2026-12-16): clear on an unloaded `show` only a
/// hold read before it was asked, and the rebuilt hold stands.
#[tokio::test]
async fn a_hold_rebuilt_from_the_backfill_clears_on_the_admissions_unloaded_show() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let (mut fake, id) = admitting(&lab, &ada, &admin_service::lines(9), true).await;
    fake.send(turn_path(90, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    assert!(lab.listener.hold(&ada.id).unwrap().replayed);
    fake.send(FromClient::Verb {
        id,
        outcome: Some(show_answer(&ada.name, "unloaded", None)),
        error: None,
    })
    .await;
    loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("the show's landing")
        {
            Some(ToClient::Landed { id: landed }) if landed == id => break,
            Some(ToClient::Ack { .. }) => continue,
            other => panic!("expected the show's landing, got {other:?}"),
        }
    }
    fake.send(FromClient::CaughtUp).await;
    lab.wait_for(&ada.id, "connected", |a| a.admin.connected)
        .await;
    wait_hold(&lab, &ada.id, false).await;

    // A live hold read after a show was asked stands at its unloaded answer.
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let shown = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            let admission = listener.admit_ask(&person.person_id).unwrap();
            listener
                .ask_as_person(
                    admission,
                    &person,
                    &agent,
                    super::listener::Act::Verb("show".into()),
                )
                .await
                .unwrap()
                .answer()
                .await
        })
    };
    let id = loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("the show")
        {
            Some(ToClient::Verb { id, verb, .. }) if verb == "show" => break id,
            Some(ToClient::Ack { .. }) => continue,
            other => panic!("expected the show, got {other:?}"),
        }
    };
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    assert!(!lab.listener.hold(&ada.id).unwrap().replayed);
    fake.send(FromClient::Verb {
        id,
        outcome: Some(show_answer(&ada.name, "unloaded", None)),
        error: None,
    })
    .await;
    tokio::time::timeout(SOON, shown)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(lab.listener.hold(&ada.id).is_some(), "the live hold stands");
}

/// **A `busy` is asked again until a final answer** (Spec 6.3, 7.10; the
/// Planner's pick of 2026-12-16): each send is its own first record and
/// outcome, the hold says it is asked again meanwhile, and the press is
/// answered by the first answer that is not `busy`, which the hold keeps.
///
/// Perturbation (measured 2026-12-16): answer the press at the first
/// `busy`, and nothing is asked again.
#[tokio::test]
async fn a_busy_answer_is_asked_again_until_a_final_answer() {
    let Some(lab) = Lab::open().await else { return };
    lab.listener.set_hold_reask(Duration::from_millis(50));
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move { listener.answer_hold(&person, &agent, release(), SOON).await })
    };
    let id = next_held_past_acks(&mut fake).await;
    fake.send(busy(id)).await;
    let id = next_held_past_acks(&mut fake).await;
    assert_eq!(
        lab.listener.hold(&ada.id).unwrap().asking,
        Some(HeldAnswer::Release),
        "the hold says it is asked again"
    );
    fake.send(busy(id)).await;
    let id = next_held_past_acks(&mut fake).await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "release-turn",
            0,
            json!({"kind": "turn_released", "run": RUN, "turn": TURN}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(
        matches!(&done, super::listener::HoldAsked::Answered(Ok(o)) if o.answer.as_ref().unwrap()["kind"] == "turn_released"),
        "{done:?}"
    );
    let hold = lab.listener.hold(&ada.id).unwrap();
    assert_eq!(hold.asking, None);
    assert_eq!(hold.said.as_deref(), Some("turn_released"));
    let firsts = firsts(records(&lab, &ada.id).await);
    assert_eq!(firsts.len(), 3, "each send its own first record");
}

/// **The asking again stops when the hold clears**: a `busy`, then the
/// trace's end of the hold, and nothing more is sent; the press is told
/// the hold cleared. **A `busy` past the deadline and 30 s is answered as
/// it came**, never asked again.
///
/// Perturbations (each measured 2026-12-16): drop the hold's check after
/// the gap, and the press is told it is asked again where the hold
/// cleared; ask again with no time bound, and the `busy` past the deadline
/// and 30 s is asked again too.
#[tokio::test]
async fn the_asking_again_stops_when_the_hold_clears_or_its_time_passes() {
    let Some(lab) = Lab::open().await else { return };
    // Room for the hold's end to be read before the next ask.
    lab.listener.set_hold_reask(Duration::from_millis(1500));
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &admin_service::lines(9), true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    fake.send(turn_path(200, RUN, held_payload(from_now(300_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move { listener.answer_hold(&person, &agent, release(), SOON).await })
    };
    let id = next_held_past_acks(&mut fake).await;
    fake.send(busy(id)).await;
    // The hold ends once the asking again has begun: a `busy` read with no
    // hold in view is the answer as it came.
    let until = tokio::time::Instant::now() + SOON;
    while lab.listener.hold(&ada.id).unwrap().asking.is_none() {
        assert!(tokio::time::Instant::now() < until, "never asked again");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    fake.send(turn_path(
        210,
        RUN,
        json!({"state": "released", "line": "release-turn", "uid": 0}),
    ))
    .await;
    let done = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(
        matches!(done, super::listener::HoldAsked::Cleared),
        "{done:?}"
    );
    loop {
        match tokio::time::timeout(Duration::from_millis(600), fake.recv()).await {
            Ok(Some(ToClient::Ack { .. })) => continue,
            Ok(other) => panic!("nothing more was to be asked, got {other:?}"),
            Err(_) => break,
        }
    }

    // Past the deadline and 30 s: the busy is the answer.
    fake.send(turn_path(220, RUN, held_payload(from_now(-31_000))))
        .await;
    wait_hold(&lab, &ada.id, true).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move { listener.answer_hold(&person, &agent, release(), SOON).await })
    };
    let id = next_held_past_acks(&mut fake).await;
    fake.send(busy(id)).await;
    let done = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(
        matches!(&done, super::listener::HoldAsked::Answered(Err(VerbError::Fault(f))) if f.kind == "busy"),
        "{done:?}"
    );
}
