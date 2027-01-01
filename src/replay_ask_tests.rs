//! conforms: web-a-replay-crosses-the-link-part-by-part
//! conforms: web-a-replay-is-asked-as-the-link-says
//!
//! **A replay asked of an agent** (Spec 7.16): over the real listener to a
//! real admin-con and the fake weaver-admin service, and to a connector whose
//! frames each test writes. No test reaches an agent.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{Value, json};

use crate::analysis_plan_tests::{THIRD, replayable};
use crate::analysis_press_tests::{answered, form_of};
use crate::analysis_tab_tests::{laid, talk_laid};
use crate::conversations;
use crate::grants_again_tests::lay_over;
use crate::link::admin_service::{self, sha256_hex};
use crate::link::fake_service::FakeService;
use crate::link::frames::{
    FromClient, Position, Refusal, ToClient, VerbFault, VerbOutcome, capability,
};
use crate::link::listener::{Act, Enqueued, VerbError};
use crate::link::replay_crossing::ReplayAsk;
use crate::replay_ask::{Came, Named, Report, Seen, Step};
use crate::replay_stream::{PART, Stream};
use crate::store::AgentId;
use crate::surfaces::analysis_replay::{Begin, begin, not_offered};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, answer, bea_asker, operated_saying, records};
use crate::{analysis_tests::installed, host};

const LINES: [&str; 2] = ["show", "replay"];

pub(crate) fn id(o: &Operated) -> AgentId {
    o.karl.parse().unwrap()
}

/// The rig with a conversation whose turn `t-2` is marked for a replay and can
/// be replayed, its admin-con stating `replay`.
async fn marked(test: &str) -> Option<Operated> {
    marked_over(test, &LINES).await
}

/// As [`marked`], the connection's ceiling holding `lines`.
pub(crate) async fn marked_over(test: &str, lines: &[&str]) -> Option<Operated> {
    installed(test)?;
    let o = operated_saying(lines, &[capability::REPLAY]).await?;
    talk_laid(&o).await;
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    let press = form_of(THIRD, "t-2", &[("press", "replay")]);
    let (status, _, page) = answered(&o, &o.bea_session, press).await;
    assert!(status.is_success(), "{page}");
    Some(o)
}

/// bea begins the replay of the marked turn.
async fn begun(o: &Operated) -> Result<Report, String> {
    begun_of(o, "t-2").await
}

async fn begun_of(o: &Operated, turn: &str) -> Result<Report, String> {
    let agent = id(o);
    let found = conversations::called(o.rig.store(), &agent, &[THIRD.to_owned()]).await;
    let asker = o.rig.listener.clone();
    let admission = asker.admit_ask(&o.bea).expect("a place among the asks");
    begin(
        admission,
        Begin {
            store: o.rig.store().clone(),
            seams: o.rig.analysis.clone(),
            asker,
            by: bea_asker(o).await,
            agent,
            conversation: found.unwrap().remove(0),
            turn: turn.to_owned(),
            unloads: false,
            loaded: None,
            on: None,
        },
    )
    .await
}

/// What became of it, within ten seconds.
async fn came(report: &mut Report) -> Came {
    let end = |step: &Step| matches!(step, Step::Came(..));
    let step = tokio::time::timeout(Duration::from_secs(10), report.step.wait_for(end)).await;
    match step.expect("it comes to an end").unwrap().clone() {
        Step::Came(_, came) => came,
        other => panic!("{other:?}"),
    }
}

/// bea asks for a replay of `stream`, past the page's own steps.
async fn asked(o: &Operated, stream: Stream) -> Result<Enqueued, VerbError> {
    let listener = &o.rig.listener;
    let admission = listener.admit_ask(&o.bea).unwrap();
    let act = Act::Replay(ReplayAsk::of(Arc::new(stream)));
    listener
        .ask_as_person(admission, &bea_asker(o).await, &id(o), act)
        .await
}

/// The next frame that asks or carries something.
pub(crate) async fn next(o: &mut Operated) -> ToClient {
    loop {
        match o.admin_con.recv().await.expect("a frame") {
            ToClient::Landed { .. } | ToClient::Ack { .. } => {}
            frame => return frame,
        }
    }
}

/// **The next frame that is no `show` of the server's own**, each of those
/// answered in transition, which says nothing: a page that is opened whole asks
/// one where the agent's last word is more than ten seconds old, so a slow run
/// of a test meets it.
pub(crate) async fn due(o: &mut Operated) -> ToClient {
    loop {
        match next(o).await {
            ToClient::Verb { id, verb, .. } if verb == "show" => in_transition(o, id).await,
            frame => return frame,
        }
    }
}

pub(crate) async fn in_transition(o: &mut Operated, id: u64) {
    let state = json!({"kind": "in_transition", "constituents": [4100]});
    says(o, id, Ok(answer("show", state, 0))).await;
}

/// The next frame is a replay's ask: its id, its session and its digest.
pub(crate) async fn ask_of(o: &mut Operated) -> (u64, String, String) {
    match due(o).await {
        ToClient::Replay {
            id,
            session,
            sha256,
            go_on: Value::Null,
            ..
        } => (id, session, sha256),
        other => panic!("a replay's ask is due: {other:?}"),
    }
}

async fn part_of(o: &mut Operated, ask: u64, n: u64) -> Vec<u8> {
    match due(o).await {
        ToClient::ReplayPart { id, n: of, bytes } if (id, of) == (ask, n) => {
            let engine = base64::engine::general_purpose::STANDARD;
            engine.decode(&bytes.0).unwrap()
        }
        other => panic!("part {n} is due: {other:?}"),
    }
}

pub(crate) async fn says(o: &mut Operated, id: u64, said: Result<VerbOutcome, &str>) {
    let (outcome, error) = match said {
        Ok(outcome) => (Some(outcome), None),
        Err(kind) => {
            let kind = kind.to_owned();
            let message = "its own words".to_owned();
            (None, Some(VerbFault { kind, message }))
        }
    };
    let frame = FromClient::Verb { id, outcome, error };
    o.admin_con.send(frame).await;
}

/// The agent answers the next `show` in transition, which says nothing.
async fn turns_over(o: &mut Operated) {
    let ToClient::Verb { id, .. } = next(o).await else {
        panic!("a show is due");
    };
    in_transition(o, id).await;
}

/// The agent's answer to the next `show`.
pub(crate) async fn shows(o: &mut Operated, replay: Value) {
    let ToClient::Verb { id, verb, .. } = next(o).await else {
        panic!("a show is due");
    };
    assert_eq!(verb, "show");
    let state = json!({"kind": "state", "state": "active", "replay": replay});
    says(o, id, Ok(answer("show", state, 0))).await;
}

/// The agent is asked, and no replay stands on it, so one may be begun.
async fn none_stands(o: &mut Operated) {
    let (listener, agent) = (o.rig.listener.clone(), id(o));
    let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
    shows(o, Value::Null).await;
    assert!(heard.await.unwrap().is_ok());
}

pub(crate) fn replaying(session: &str, run: &str, through: u64) -> Value {
    let source = json!({"session": "garden", "run": run, "through": through});
    json!({"kind": "replaying", "session": session, "source": source,
           "run": format!("{run}-replay"), "turns": through})
}

/// **A replay goes from its plan to the agent and comes back as one that
/// stands**: what the root program is handed is the stream named in the ask,
/// under the run, the turn and the name of its record, with nobody's words in
/// any record. A second replay is told that one is under way, and the place is
/// free after it.
///
/// Perturbations: name another digest in the record; or keep the place.
#[tokio::test]
async fn a_replay_reaches_the_agent_whole() {
    let Some(mut o) = marked("a_replay_reaches_the_agent").await else {
        return;
    };
    o.admin_con.shut().await;
    let service = FakeService::start(&admin_service::lines(13), "unloaded");
    service.with(|s| s.speaks = 13);
    let laid = lay_over(&o.admin_config, service, true).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while not_offered(&o.rig.listener, &id(&o)).is_some() {
        assert!(tokio::time::Instant::now() < until, "admin-con is not back");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let mut report = begun(&o).await.unwrap();
    // No task has run since, so the answer stands before the ask.
    let stands = replaying(&report.session, THIRD, 2);
    laid.service.with(|s| s.replay_answer = (0, stands));
    // The same press made twice leads to the one that it began.
    assert_eq!(begun(&o).await.unwrap().session, report.session);

    let stands = Came::Stands {
        session: report.session.clone(),
        run: Some(format!("{THIRD}-replay")),
        turns: 2,
    };
    assert_eq!(came(&mut report).await, stands);
    let (ask, frames) = laid
        .service
        .with(|s| (s.replays[0].clone(), s.replay_frames.clone()));
    let whole: Vec<u8> = frames.into_iter().flat_map(|(_, bytes)| bytes).collect();
    assert_eq!(ask["sha256"], sha256_hex(&whole));
    assert_eq!(ask["source"]["run"], THIRD);
    assert!(String::from_utf8(whole.clone()).unwrap().contains(THIRD));

    let kept = o.rig.store().replay_asks(&id(&o)).await.unwrap();
    assert_eq!(kept.len(), 1);
    let kept = &kept[0];
    assert_eq!(
        (kept.session.as_str(), kept.source_run.as_str()),
        (report.session.as_str(), THIRD)
    );
    assert_eq!(
        (kept.source_through, kept.bytes),
        (2, whole.len() as i64),
        "{kept:?}"
    );
    assert_eq!(kept.sha256, sha256_hex(&whole));
    let of: Vec<_> = records(&o).await;
    let first = of.iter().find(|r| r.audit_id == kept.first_record);
    let first = first.expect("the ask's first record");
    assert_eq!(first.action, "replay");
    let done = of
        .iter()
        .find(|r| r.answers.as_ref() == Some(&first.audit_id));
    assert_eq!(done.unwrap().outcome.as_deref(), Some("ok"));
    assert!(!format!("{of:?}{kept:?}").contains("tomatoes"));

    assert!(!o.rig.listener.crosses(&id(&o)));
    drop(begun(&o).await.unwrap());
}

/// **Each part goes only once the one before it is held**, and a `show` goes
/// between two of them. A count that no part made ends the connection.
///
/// Perturbations: send two parts at once; or take any count as held.
#[tokio::test]
async fn the_parts_go_one_at_a_time() {
    let Some(mut o) = operated_saying(&LINES, &[capability::REPLAY]).await else {
        return;
    };
    let text = "0123456789abcdef".repeat(PART / 16) + "x";
    let text = [&text[1..], "y", &text[..]].concat();
    assert_eq!(text.len(), 2 * PART + 2);
    let running = asked(&o, Stream::of_text(text.clone())).await.unwrap();
    let (ask, session, sha256) = ask_of(&mut o).await;
    assert_eq!(sha256, sha256_hex(text.as_bytes()));
    let mut whole = Vec::new();
    for n in 1..=3 {
        let (frames, closed) = o.admin_con.frames_within(Duration::from_millis(100)).await;
        assert!(frames.is_empty() && !closed, "part {n} waits: {frames:?}");
        let held = FromClient::ReplayHeld { id: ask, n: n - 1 };
        o.admin_con.send(held).await;
        let part = part_of(&mut o, ask, n).await;
        assert_eq!(part.len(), if n < 3 { PART } else { 2 });
        whole.extend(part);
        if n == 1 {
            let (listener, agent) = (o.rig.listener.clone(), id(&o));
            let show = tokio::spawn(async move { listener.verb(&agent, "show").await });
            shows(&mut o, Value::Null).await;
            assert!(show.await.unwrap().is_ok());
        }
    }
    assert!(whole == text.as_bytes());
    assert!(o.rig.listener.crosses(&id(&o)));
    o.admin_con
        .send(FromClient::ReplayHeld { id: ask, n: 3 })
        .await;
    let stands = replaying(&session, "r", 1);
    says(&mut o, ask, Ok(answer("replay", stands.clone(), 0))).await;
    assert_eq!(running.answer().await.unwrap().answer, Some(stands));
    assert!(!o.rig.listener.crosses(&id(&o)));

    let running = asked(&o, Stream::of_text("x".to_owned())).await.unwrap();
    let (ask, ..) = ask_of(&mut o).await;
    let ahead = FromClient::ReplayHeld { id: ask, n: 1 };
    o.admin_con.send(ahead).await;
    match next(&mut o).await {
        ToClient::Refusal {
            reason: Refusal::Malformed,
        } => {}
        other => panic!("{other:?}"),
    }
    let ended = running.answer().await;
    assert!(matches!(ended, Err(VerbError::Unanswered)), "{ended:?}");
}

/// **A `replaying` that names another replay is not taken as ours**, nor one
/// whose run's name says no replay.
///
/// Perturbation: take any answer at exit 0.
#[tokio::test]
async fn an_answer_that_names_another_replay_is_not_taken() {
    for (member, other) in [
        ("session", json!("replay-ffffffffffffffff")),
        ("run", json!("r")),
        ("turns", json!(0)),
        (
            "source",
            json!({"session": "garden", "run": "r", "through": 2}),
        ),
    ] {
        let Some(mut o) = operated_saying(&LINES, &[capability::REPLAY]).await else {
            return;
        };
        let stream = Stream::of_text("x".to_owned());
        let running = asked(&o, stream).await.unwrap();
        let (ask, session, _) = ask_of(&mut o).await;
        let mut stands = replaying(&session, "r", 1);
        stands[member] = other;
        says(&mut o, ask, Ok(answer("replay", stands, 0))).await;
        match next(&mut o).await {
            ToClient::Refusal {
                reason: Refusal::Malformed,
            } => {}
            other => panic!("{member}: {other:?}"),
        }
        let answer = running.answer().await;
        assert!(answer.is_err(), "{member}: {answer:?}");
        let seen = o.rig.listener.replays_seen().borrow().clone();
        let stands = seen.values().any(|s| matches!(s.replay, Named::Stands(_)));
        assert!(!stands, "{member}: {seen:?}");
    }
}

/// **It is asked only where the appliance takes one and allows it**, and only
/// of a person whose grant carries it. Each refusal is one record, and no
/// frame goes.
///
/// Perturbation: ask an admin-con that did not state the word.
#[tokio::test]
async fn a_replay_is_not_asked_where_none_can_be() {
    for (lines, stated, words) in [
        (&LINES[..], &[][..], "does not take a replay yet"),
        (&LINES[..1], &[capability::REPLAY][..], "must first renew"),
    ] {
        let Some(mut o) = operated_saying(lines, stated).await else {
            return;
        };
        let why = not_offered(&o.rig.listener, &id(&o)).unwrap();
        assert!(why.contains(words), "{why}");
        let refused = asked(&o, Stream::of_text("x".to_owned())).await;
        assert!(matches!(refused, Err(VerbError::OutsideCeiling { .. })));
        let of = records(&o).await;
        assert!(of.len() == 1 && of[0].refusal.is_some(), "{of:?}");
        let (frames, closed) = o.admin_con.frames_within(Duration::from_millis(100)).await;
        assert!(frames.is_empty() && !closed, "{frames:?}");
        o.admin_con.shut().await;
        let gone = || not_offered(&o.rig.listener, &id(&o)).unwrap();
        for _ in 0..250 {
            if gone().contains("not connected") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(gone().contains("not connected"), "{}", gone());
    }
    let Some(o) = operated_saying(&LINES, &[capability::REPLAY]).await else {
        return;
    };
    assert_eq!(not_offered(&o.rig.listener, &id(&o)), None);
    let store = o.rig.store();
    let less = host::grant_remove(store, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(less.ok, "{}", less.value);
    let less = host::grant_add(store, &o.bea, "observer", Some(&o.karl), None).await;
    assert!(less.ok, "{}", less.value);
    let refused = asked(&o, Stream::of_text("x".to_owned())).await;
    assert!(matches!(refused, Err(VerbError::NotGranted { .. })));
}

/// **The grant is read before anything is made**: a person whose roles carry
/// no replay is refused with one record, takes no place and has no stream made.
///
/// Perturbation: leave the grant to the ask.
#[tokio::test]
async fn a_replay_is_not_begun_without_its_grant() {
    let Some(mut o) = marked("a_replay_is_not_begun").await else {
        return;
    };
    let store = o.rig.store().clone();
    let less = host::grant_remove(&store, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(less.ok, "{}", less.value);
    let less = host::grant_add(&store, &o.bea, "observer", Some(&o.karl), None).await;
    assert!(less.ok, "{}", less.value);
    let refused = begun(&o).await.unwrap_err();
    assert!(refused.contains("Your roles"), "{refused}");
    let of = records(&o).await;
    let of: Vec<_> = of.iter().filter(|r| r.action == "replay").collect();
    assert!(of.len() == 1 && of[0].refusal.is_some(), "{of:?}");
    assert!(o.rig.analysis.replays.last(&id(&o)).is_none());
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
}

/// **What did not start goes once more, the same stream under a new id**, and
/// a second time ends it. What was lost is told by the agent's next `show`,
/// which names the replay by its session, or another, or none, and is asked for
/// again while the agent is in transition. The replay's own unload ends one
/// that stood, and the late line of an earlier run does not. A turn that holds
/// no mark is asked of nobody.
///
/// Perturbations: ask no second time; read a lost answer as a refusal; take any
/// replay that stands for ours; take any run's unload for the replay's; or make
/// a stream with no plan.
#[tokio::test]
async fn an_answer_that_is_none_is_followed() {
    let Some(mut o) = marked("an_answer_that_is_none").await else {
        return;
    };
    let mut report = begun(&o).await.unwrap();
    let (first, session, sha256) = ask_of(&mut o).await;
    says(&mut o, first, Err(VerbFault::NOT_STARTED)).await;
    let again = ask_of(&mut o).await;
    assert_ne!(again.0, first);
    assert_eq!((again.1, again.2), (session, sha256));
    says(&mut o, again.0, Err(VerbFault::NOT_STARTED)).await;
    match came(&mut report).await {
        Came::Refused(why) => assert!(why.contains("asked for twice"), "{why}"),
        other => panic!("{other:?}"),
    }

    assert!(!o.rig.listener.crosses(&id(&o)));

    let mut report = begun(&o).await.unwrap();
    let (ask, ..) = ask_of(&mut o).await;
    says(&mut o, ask, Err(VerbFault::FAULT)).await;
    shows(&mut o, json!({"another": "shape"})).await;
    assert_eq!(came(&mut report).await, Came::NotKnown);

    let another = Some("replay-ffffffffffffffff");
    for (stands, named) in [(true, None), (false, another), (false, Some(""))] {
        none_stands(&mut o).await;
        let mut report = begun(&o).await.unwrap();
        let (ask, session, _) = ask_of(&mut o).await;
        says(&mut o, ask, Err(VerbFault::UNKNOWN)).await;
        let source = json!({"session": "garden", "run": THIRD, "through": 2});
        let of = named.unwrap_or(&session);
        let replay = json!({"session": of, "source": source, "turns": 2, "done": 0,
                            "outcome": null});
        turns_over(&mut o).await;
        let none = named == Some("");
        shows(&mut o, if none { Value::Null } else { replay }).await;
        match came(&mut report).await {
            Came::Stands {
                session: of,
                run: None,
                turns,
            } if stands => assert_eq!((of, turns), (session, 2)),
            Came::Refused(why) if !stands => assert!(why.contains("no such replay"), "{why}"),
            other => panic!("{named:?}: {other:?}"),
        }
        if stands {
            unloads(&mut o).await;
        }
    }

    let refused = begun_of(&o, "t-1").await.unwrap_err();
    assert!(refused.contains("not marked"), "{refused}");
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
}

/// The trace tells an unload of an earlier run and of an earlier replay, which
/// change nothing, and the replay's own, after which none stands.
async fn unloads(o: &mut Operated) {
    let mut seen = o.rig.listener.replays_seen();
    let agent = id(o);
    let Named::Stands(stands) = seen.borrow()[&agent].replay.clone() else {
        panic!("none stands");
    };
    // The agent names the run that stands.
    let (listener, of) = (o.rig.listener.clone(), agent.clone());
    let heard = tokio::spawn(async move { listener.verb(&of, "show").await });
    let ToClient::Verb { id, .. } = next(o).await else {
        panic!("a show is due");
    };
    let source = json!({"session": "garden", "run": THIRD, "through": 2});
    let replay = json!({"session": stands.session, "source": source, "turns": 2, "done": 0,
                        "outcome": null});
    let state = json!({"kind": "state", "state": "active", "load": {"run": "r-replay"},
                       "replay": replay});
    says(o, id, Ok(answer("show", state, 0))).await;
    assert!(heard.await.unwrap().is_ok());
    for (seq, run) in [(1, "r"), (2, "r-before-replay"), (3, "r-replay")] {
        let raw = json!({"kind": "unload", "run": run, "wall_ms": 1, "payload": {}});
        let event = TraceEvent {
            seq,
            mark: None,
            run: Some(run.into()),
            turn: None,
            kind: Some("unload".into()),
            raw,
            replayed: false,
        };
        let position = Position {
            generation: "g-1".into(),
            offset: 100 * seq,
            digest: "d".into(),
        };
        let frame = FromClient::Event {
            position,
            replayed: false,
            event,
        };
        o.admin_con.send(frame).await;
        // The acknowledgement comes once the line is taken.
        while !matches!(o.admin_con.recv().await, Some(ToClient::Ack { .. })) {}
        if run != "r-replay" {
            assert!(matches!(seen.borrow()[&agent].replay, Named::Stands(_)));
        }
    }
    let none = |all: &HashMap<AgentId, Seen>| all[&agent].replay == Named::None;
    let ended = tokio::time::timeout(Duration::from_secs(5), seen.wait_for(none)).await;
    assert!(ended.is_ok(), "a replay still stands");
}

/// **A stream that the agent read and refused is made anew**, once, under a
/// name that it has not read, and the place is held through both. What the root
/// program says beside its word is in no alert, since it may quote a line. An
/// ask whose connection ends is lost and not refused.
///
/// Perturbations: send the same stream again; keep the refusal's `stderr`; or
/// say the first name of the replay that stands.
#[tokio::test]
async fn a_stream_that_was_refused_is_made_anew() {
    let Some(mut o) = marked("a_stream_that_was_refused").await else {
        return;
    };
    let mut report = begun(&o).await.unwrap();
    let (first, name, _) = ask_of(&mut o).await;
    let mut refused = answer(
        "replay",
        json!({"kind": "replay_refused", "cause": "stream"}),
        1,
    );
    refused.stderr = Some("line 9 is no event: \"tomatoes\"".to_owned());
    says(&mut o, first, Ok(refused)).await;
    let (again, other, _) = ask_of(&mut o).await;
    assert_ne!(name, other);
    assert_eq!(begun(&o).await.unwrap().at, report.at);
    let stands = replaying(&other, THIRD, 2);
    says(&mut o, again, Ok(answer("replay", stands, 0))).await;
    match came(&mut report).await {
        Came::Stands { session, .. } => assert_eq!(session, other),
        other => panic!("{other:?}"),
    }
    let store = o.rig.store().clone();
    let raised = |a: &crate::store::alerts::Alert| a.summary.contains("replay_refused");
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let alerts = loop {
        let alerts = store.alerts_on(&id(&o), 50).await.unwrap();
        if alerts.iter().any(raised) {
            break alerts;
        }
        assert!(tokio::time::Instant::now() < until, "{alerts:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(!format!("{alerts:?}").contains("tomatoes"), "{alerts:?}");

    none_stands(&mut o).await;
    let mut report = begun(&o).await.unwrap();
    ask_of(&mut o).await;
    o.admin_con.shut().await;
    let lost = |step: &Step| matches!(step, Step::Lost);
    let lost = tokio::time::timeout(Duration::from_secs(10), report.step.wait_for(lost)).await;
    assert!(lost.is_ok(), "the answer is lost with its connection");
}

/// **A line of a talk that plays on is told of the run that stands alone**: two
/// that go on from one conversation have its session both, and a late end of the
/// first says nothing of the second. Where the agent named no run, only the
/// agent says how it comes out.
///
/// Perturbations: know the line by its session; or take any where the agent
/// named no run.
#[test]
fn a_late_line_of_an_earlier_talk_certifies_no_later_one() {
    let source = json!({"session": "garden", "run": "r", "through": 1});
    let stands = json!({"session": "garden", "source": source, "turns": 1, "done": 0,
                        "outcome": null});
    let of = |run: Option<&str>| {
        let stands = serde_json::from_value(stands.clone()).unwrap();
        Seen::after(None, Named::Stands(stands), run.map(str::to_owned))
    };
    let closed = |run: &str| {
        json!({"session": "garden", "run": run,
               "payload": {"outcome": {"kind": "certified"}}})
    };
    let told = |seen: Seen, run: &str| seen.told(Some("replay.closed"), &closed(run));
    assert_eq!(told(of(Some("b-play-on")), "a-play-on"), None);
    assert_eq!(told(of(None), "a-play-on"), None);
    let own = told(of(Some("b-play-on")), "b-play-on").expect("its own line");
    assert!(matches!(&own.replay, Named::Stands(stands) if stands.talks()));

    // After its unload as well.
    let ended = Seen::after(Some(&of(Some("b-play-on"))), Named::None, None);
    assert_eq!(told(ended.clone(), "a-play-on"), None);
    let ended = told(ended, "b-play-on").and_then(|seen| seen.ended);
    assert!(ended.is_some_and(|stands| stands.talks()));
}
