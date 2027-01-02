//! **What the server and admin-con hold of an agent whose trace comes by its
//! feed** (Spec 2.12, 7.2, 7.11): its ceiling, the order of its verbs and its
//! events, its stops, the box's log and a run's end, each against the real
//! listener, the real admin-con and a fake service (`feed_agent_tests`). No agent is
//! reached.

use super::admin_service::LogEvent;
use super::feed_agent_tests::Agent;
use super::frames::{Plane, VerbFault};
use super::listener::VerbError;
use super::tests::{SILENCE, SOON, operator, sent};
use crate::link::admin_con_tests::{
    ns, server_shows, verb, verb_by, wait_shows, window, window_holds,
};
use serde_json::json;
use std::time::Duration;
use weaver_connectors::link::admin_con_rig::{GRACE, Running};

/// Long enough for anything that would wrongly be sent to have arrived.
const SETTLE: Duration = Duration::from_millis(600);
/// The gap between a close's `show` and the next, in these tests.
const GAP: Duration = Duration::from_millis(300);

fn state_is(state: &'static str, source: &'static str) -> impl Fn(&super::register::Agent) -> bool {
    move |a| a.load_state.as_deref() == Some(state) && a.state_source.as_deref() == Some(source)
}

/// **A line of the feed enters the window, and a live load or unload lands on the
/// row** with the trace as its source.
///
/// Perturbation: land no event of a caught line, and the row keeps the state of
/// the opening's `show`.
#[tokio::test]
async fn a_live_load_and_unload_land_on_the_row() {
    let Some(a) = Agent::standing(&["show"], "unloaded").await else {
        return;
    };
    a.feed.event(1, "load");
    let row = a
        .lab
        .wait_for(&a.id, "idle by the trace", state_is("idle", "event"))
        .await;
    assert_eq!(row.tuple.unwrap()["n"], 1);
    a.feed.event(2, "unload");
    a.lab
        .wait_for(&a.id, "unloaded by it", state_is("unloaded", "event"))
        .await;
    window_holds(&a.lab, &a.id, &[1, 2]).await;
    a.con.stop().await;
}

/// **Nothing is asked where the ceiling grants nothing**: no `show` at the
/// admission or at the door's opening, one admission past the silence bound, and
/// every verb refused on the server before a frame leaves it.
#[tokio::test]
async fn an_empty_ceiling_is_asked_nothing_and_refuses_every_verb() {
    let silence = Duration::from_secs(4);
    let Some(a) = Agent::shaped(silence, &[], "idle", |_| {}).await else {
        return;
    };
    tokio::time::sleep(silence + Duration::from_secs(2)).await;
    let status = a.con.status();
    assert!(status.admitted && status.admissions == 1, "{status:?}");
    assert_eq!(a.lab.agent(&a.id).await.state_source, None);
    for v in ["show", "stop", "load"] {
        match verb(&a.lab.listener, &a.id, v).await {
            Err(VerbError::OutsideCeiling { ceiling, .. }) => assert!(ceiling.is_empty()),
            other => panic!("{v}: {other:?}"),
        }
    }
    assert!(a.feed.service.ran().is_empty());
    a.con.stop().await;
}

/// **The server never asks a verb outside the ceiling**, and its refusal names
/// the whole of it; one inside runs.
#[tokio::test]
async fn a_verb_outside_the_ceiling_never_leaves_the_server() {
    let Some(a) = Agent::standing(&["show", "force-unload"], "idle").await else {
        return;
    };
    let sorted = |mut verbs: Vec<String>| {
        verbs.sort();
        verbs
    };
    let granted = ["force-unload", "show"];
    let row = a.lab.agent(&a.id).await;
    assert_eq!(sorted(row.ceiling.unwrap()), granted);
    for v in ["stop", "restore"] {
        match verb(&a.lab.listener, &a.id, v).await {
            Err(VerbError::OutsideCeiling { ceiling, .. }) => assert_eq!(sorted(ceiling), granted),
            other => panic!("{v}: {other:?}"),
        }
    }
    assert!(a.ran().is_empty(), "{:?}", a.ran());
    verb(&a.lab.listener, &a.id, "show").await.unwrap();
    assert_eq!(a.ran(), ["show"]);
    a.con.stop().await;
}

/// **An answer takes its place in the stream at the invocation** (Spec 7.2): an
/// unload written while `show` runs is read after the answer, so the older
/// snapshot does not overwrite it.
#[tokio::test]
async fn an_answer_takes_its_place_at_the_invocation() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let writes = |feed: &super::feed_agent_tests::Feed| feed.event(1, "unload");
    a.feed
        .script(Duration::from_millis(500), Some("unloaded"), writes);
    verb(&a.lab.listener, &a.id, "show").await.unwrap();
    a.lab
        .wait_for(
            &a.id,
            "unloaded by the trace",
            state_is("unloaded", "event"),
        )
        .await;
    tokio::time::sleep(SETTLE).await;
    assert!(state_is("unloaded", "event")(&a.lab.agent(&a.id).await));
    a.con.stop().await;
}

/// **The drain runs before the invocation** (Spec 7.2): a load written before the
/// ask is read ahead of the answer, so the newer `show` is the row's last word.
#[tokio::test]
async fn the_drain_runs_before_the_invocation() {
    let Some(a) = Agent::standing(&["show"], "unloaded").await else {
        return;
    };
    a.feed.event(1, "load");
    a.feed.sent().await;
    verb(&a.lab.listener, &a.id, "show").await.unwrap();
    window_holds(&a.lab, &a.id, &[1]).await;
    tokio::time::sleep(SETTLE).await;
    let row = a.lab.agent(&a.id).await;
    assert!(state_is("unloaded", "show")(&row), "{row:?}");
    a.con.stop().await;
}

/// **One verb at a time per connection** (Spec 7.2): the answer of a slow `show`
/// does not land behind that of a later and faster one.
#[tokio::test]
async fn one_verb_runs_at_a_time() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    a.feed.script(Duration::from_millis(700), None, |_| {});
    let (listener, id) = (a.lab.listener.clone(), a.id.clone());
    let slow = tokio::spawn(async move { verb(&listener, &id, "show").await });
    a.wait_ran(1).await;
    a.feed.service.set_state("unloaded");
    verb(&a.lab.listener, &a.id, "show").await.unwrap();
    slow.await.unwrap().unwrap();
    tokio::time::sleep(SETTLE).await;
    let row = a.lab.agent(&a.id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    a.con.stop().await;
}

/// **A verb that passes its bound answers `unknown`**: whether admin acted is not
/// known.
#[tokio::test]
async fn a_verb_past_its_bound_answers_unknown() {
    let short = |cfg: &mut super::admin_con::AdminConConfig| {
        cfg.verb_bound = Duration::from_millis(300);
    };
    let Some(a) = Agent::shaped(SILENCE, &["show"], "idle", short).await else {
        return;
    };
    a.feed.script(Duration::from_secs(2), None, |_| {});
    match verb(&a.lab.listener, &a.id, "show").await {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::UNKNOWN),
        other => panic!("{other:?}"),
    }
    a.con.stop().await;
}

/// **A verb whose link ends with it in flight has an unknown outcome**, and is
/// never answered as not connected: it may have run.
#[tokio::test]
async fn a_verb_whose_link_ends_in_flight_is_answered_as_unknown() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    a.feed.script(GRACE + Duration::from_secs(5), None, |_| {});
    let (listener, id) = (a.lab.listener.clone(), a.id.clone());
    let pending = tokio::spawn(async move { verb(&listener, &id, "show").await });
    a.wait_ran(1).await;
    a.con.stop().await;
    let answer = pending.await.unwrap();
    assert!(matches!(answer, Err(VerbError::Unanswered)), "{answer:?}");
}

/// **A verb still waiting at a stop is answered `not_started`**, and the one that
/// runs finishes within the grace with its answer.
#[tokio::test]
async fn a_verb_still_waiting_at_a_stop_is_answered_not_started() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let person = operator(a.lab.listener.store(), &a.id).await;
    let waits = person.person_id.clone();
    a.feed.script(Duration::from_secs(3), None, |_| {});
    let (listener, id) = (a.lab.listener.clone(), a.id.clone());
    let running = tokio::spawn(async move { verb(&listener, &id, "show").await });
    a.wait_ran(1).await;
    let (listener, id) = (a.lab.listener.clone(), a.id.clone());
    let queued = tokio::spawn(async move { verb_by(&listener, &person, &id, "show").await });
    sent(&a.lab.listener, &waits, &a.id, Plane::Admin).await;
    a.lab.listener.all_taken_by_admin_con(&a.id).await;
    let service = a.feed.service.clone();
    let before = service.ran().len();
    a.con.stop().await;
    match queued.await.unwrap() {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::NOT_STARTED),
        other => panic!("{other:?}"),
    }
    running.await.unwrap().unwrap();
    assert_eq!(service.ran().len(), before, "the waiting verb never ran");
}

/// **A verb taken from the queue and still draining is answered `not_started` at a
/// stop**: a verb counts as started only once its invocation begins. The feed says
/// of no quiet, so the drain waits.
#[tokio::test]
async fn a_verb_still_draining_at_a_stop_is_answered_not_started() {
    let (log, _guard) = crate::test_log::scoped_capture();
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let person = operator(a.lab.listener.store(), &a.id).await;
    let waits = person.person_id.clone();
    // A connection reads how often it says so as it opens.
    a.close_the_door().await;
    // The close's own `show` is asked after the row says the door closed.
    wait_shows(&a.lab, &a.id, 3).await;
    let service = a.feed.service.clone();
    service
        .fake
        .with(|s| s.feed_idle = Duration::from_secs(600));
    a.open_the_door().await;
    wait_shows(&a.lab, &a.id, 4).await;
    a.feed.event(1, "turn.started");
    a.feed.sent().await;
    let before = service.ran().len();
    let from = log.mark();
    let (listener, id) = (a.lab.listener.clone(), a.id.clone());
    let pending = tokio::spawn(async move { verb_by(&listener, &person, &id, "show").await });
    sent(&a.lab.listener, &waits, &a.id, Plane::Admin).await;
    let drains = &["the drain before a verb begins"];
    assert!(log.logged(from, drains, SOON).await, "no drain began");
    let Running { stop, task, .. } = a.con;
    let _ = stop.send(true);
    let answer = tokio::time::timeout(SOON, pending).await;
    match answer.expect("answered within the grace").unwrap() {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::NOT_STARTED),
        other => panic!("{other:?}"),
    }
    assert_eq!(service.ran().len(), before, "the verb never ran");
    let stopped = tokio::time::timeout(SOON * 2, task).await;
    stopped.expect("admin-con stops").unwrap().unwrap();
}

/// **admin-con is a conduit: its stop asks nothing of the agent** (Spec 8; the
/// operator's ruling of 2026-10-14), though the ceiling grants `unload`.
#[tokio::test]
async fn a_stop_invokes_nothing_though_the_ceiling_grants_unload() {
    let Some(a) = Agent::standing(&["show", "unload"], "idle").await else {
        return;
    };
    let service = a.feed.service.clone();
    let before = service.ran();
    a.con.stop().await;
    assert_eq!(service.ran(), before);
}

/// **An opening's `show` that the store does not land ends the connection** (Spec
/// 7.2), and the next admission reads the agent again.
#[tokio::test]
async fn an_openings_show_that_does_not_land_ends_the_connection() {
    let silence = Duration::from_secs(4);
    let Some(mut a) = Agent::shaped(silence, &["show"], "idle", |_| {}).await else {
        return;
    };
    a.close_the_door().await;
    wait_shows(&a.lab, &a.id, 3).await;
    a.lab.listener.stall_next_land();
    a.feed.service.set_state("unloaded");
    a.open_the_door().await;
    a.con
        .wait_for(SOON * 3, "admitted again", |s| {
            s.admitted && s.admissions >= 2
        })
        .await;
    a.lab
        .wait_for(&a.id, "read again", state_is("unloaded", "show"))
        .await;
    a.con.stop().await;
}

/// **A later opening's `show` that the store does not take holds a person's ask
/// back** (Spec 7.2; `toddwbucy/WeaverAgent#1168`): a `load` asked once that
/// `show` has answered is never run, and its caller is not told that it did.
///
/// Perturbation, in admin-con: end the hold as the answer is sent, and the
/// `load` runs before the connection closes.
#[tokio::test]
async fn an_openings_show_that_does_not_land_holds_a_load_back() {
    let silence = Duration::from_secs(4);
    let Some(mut a) = Agent::shaped(silence, &["show", "load"], "unloaded", |_| {}).await else {
        return;
    };
    let person = operator(a.lab.listener.store(), &a.id).await;
    a.close_the_door().await;
    wait_shows(&a.lab, &a.id, 3).await;
    let service = a.feed.service.clone();
    let before = service.ran().len();
    a.lab.listener.stall_next_land();
    a.open_the_door().await;
    let until = tokio::time::Instant::now() + SOON;
    while service.ran().len() == before {
        assert!(
            tokio::time::Instant::now() < until,
            "no show at the opening"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let answer =
        tokio::time::timeout(SOON * 3, verb_by(&a.lab.listener, &person, &a.id, "load")).await;
    let answer = answer.expect("the load is answered");
    assert!(answer.is_err(), "answered as run: {answer:?}");
    a.con
        .wait_for(SOON * 3, "admitted again", |s| {
            s.admitted && s.admissions >= 2
        })
        .await;
    assert!(!service.ran().iter().any(|v| v == "load"));
    a.con.stop().await;
}

/// **The box's `admin.log` reaches the server** (Spec 2.14): a line of another
/// party's act raises its alert, and one that came through the service's own
/// account raises none.
#[tokio::test]
async fn another_partys_line_raises_its_alert() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let line = |verb: &str, own: bool, outcome: serde_json::Value| LogEvent::Line {
        line: json!({"wall_ms": 1, "command": format!("weaver-admin {verb} karl"), "uid": 1001,
            "verb": verb, "agent": "karl", "outcome": outcome.to_string()}),
        through_service: own,
    };
    let fake = &a.feed.service.fake;
    super::admin_con_tests::log_open(fake).await;
    fake.log(&line("load", true, json!({"kind": "config_invalid"})));
    let missed = json!({"kind": "save_point_not_taken", "missed": "finished"});
    fake.log(&line("unload", false, missed));
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    while a.lab.store.alerts_on(&a.id, 10).await.unwrap().is_empty() {
        assert!(tokio::time::Instant::now() < until, "no alert of the box");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(SETTLE).await;
    let found = a.lab.store.alerts_on(&a.id, 10).await.unwrap();
    let said: Vec<_> = found
        .iter()
        .map(|a| (a.kind.as_str(), a.subject.as_str(), a.source.as_str()))
        .collect();
    assert_eq!(said, [("save_point_missed", "unload", "admin")]);
    a.con.stop().await;
}

/// **A door that closes asks `show` once** (Spec 2.12), audited as the server's
/// with its outcome, and its answer holds the row; the opening after it asks its
/// own, and nothing asks after them.
///
/// Perturbation: ask nothing at a close, and the row keeps the event's word.
#[tokio::test]
async fn a_close_of_the_door_is_read_by_show_and_so_is_its_opening() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    a.lab.listener.set_close_reask(GAP);
    a.feed.event(1, "load");
    a.feed.event(2, "turn.started");
    a.lab
        .wait_for(&a.id, "active by the trace", state_is("active", "event"))
        .await;
    // The run is gone with its appliance's service, and wrote no end.
    a.feed.service.set_state("unloaded");
    a.close_the_door().await;
    a.lab
        .wait_for(
            &a.id,
            "read by the close's show",
            state_is("unloaded", "show"),
        )
        .await;
    let shows = wait_shows(&a.lab, &a.id, 3).await;
    assert_eq!(shows[2].outcome.as_deref(), Some("ok"), "{shows:?}");
    a.open_the_door().await;
    wait_shows(&a.lab, &a.id, 4).await;
    tokio::time::sleep(GAP * 4).await;
    assert_eq!(server_shows(&a.lab, &a.id).await.len(), 4);
    // What the service says again at the opening is the same line.
    assert_eq!(ns(&window(&a.lab, &a.id)), [1, 2]);
    a.con.stop().await;
}

/// **A run that ends with no `unload` is read by `show`** (Spec 7.11), the door
/// open all the while, and one that ends with it is not.
#[tokio::test]
async fn a_runs_end_is_read_by_show_where_no_unload_landed() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    a.feed.event(1, "load");
    a.feed.event(2, "turn.closed");
    a.lab
        .wait_for(&a.id, "idle by the trace", state_is("idle", "event"))
        .await;
    a.feed.service.set_state("unloaded");
    a.feed.end();
    a.lab
        .wait_for(&a.id, "read at the run's end", state_is("unloaded", "show"))
        .await;
    wait_shows(&a.lab, &a.id, 3).await;
    a.feed.run();
    a.feed.event_of("run-2", 3, "load");
    a.feed.event_of("run-2", 4, "unload");
    a.feed.end();
    a.lab
        .wait_for(
            &a.id,
            "unloaded by the trace",
            state_is("unloaded", "event"),
        )
        .await;
    tokio::time::sleep(SETTLE).await;
    assert_eq!(server_shows(&a.lab, &a.id).await.len(), 3);
    assert_eq!(a.lab.agent(&a.id).await.trace_door, Some(true));
    a.con.stop().await;
}

/// The door of an agent that is `idle` by its trace closes, and `show` answers
/// `in_transition` `n` times before `unloaded`, each answer after `delay`.
async fn closed_in_transition(n: usize, delay: Duration) -> Option<Agent> {
    let a = Agent::standing(&["show"], "idle").await?;
    a.lab.listener.set_close_reask(GAP);
    a.feed.event(1, "load");
    a.lab
        .wait_for(&a.id, "idle by the trace", state_is("idle", "event"))
        .await;
    if !delay.is_zero() {
        a.feed.service.slow("show", delay);
    }
    a.feed.service.set_state("unloaded");
    a.feed.service.in_transition_for(n);
    a.close_the_door().await;
    Some(a)
}

/// **A close's `show` that answers `in_transition` is asked again** after the gap,
/// until a state ends the transition, and not after it.
#[tokio::test]
async fn a_close_show_in_transition_is_asked_again_until_a_state() {
    for n in [1, 2] {
        let Some(a) = closed_in_transition(n, Duration::ZERO).await else {
            return;
        };
        let row = a
            .lab
            .wait_for(&a.id, "read by a re-ask", state_is("unloaded", "show"))
            .await;
        assert_eq!(row.in_transition_at, None);
        wait_shows(&a.lab, &a.id, 3 + n).await;
        tokio::time::sleep(GAP * 4).await;
        assert_eq!(server_shows(&a.lab, &a.id).await.len(), 3 + n);
        a.con.stop().await;
    }
}

/// **Past its bound nothing is asked**: the close's `show` and three re-asks, each
/// no sooner than the gap after the answer before it, and the row keeps its last
/// state with the transition beside it.
#[tokio::test]
async fn a_close_show_in_transition_past_the_bound_leaves_the_transition() {
    let Some(a) = closed_in_transition(10, GAP).await else {
        return;
    };
    let shows = wait_shows(&a.lab, &a.id, 6).await;
    for pair in shows[2..].windows(2) {
        let apart = pair[1].at - pair[0].answered.expect("answered");
        let apart = apart.to_std().unwrap_or_default();
        assert!(apart >= GAP, "{apart:?}: {shows:?}");
    }
    tokio::time::sleep(GAP * 5).await;
    assert_eq!(server_shows(&a.lab, &a.id).await.len(), 6);
    let row = a.lab.agent(&a.id).await;
    assert!(state_is("idle", "event")(&row), "{row:?}");
    assert!(row.in_transition_at.is_some());
    a.con.stop().await;
}

/// **An opening ends the re-asks** of the close before it.
#[tokio::test]
async fn an_opening_ends_the_close_shows_re_asks() {
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let gap = Duration::from_secs(3);
    a.lab.listener.set_close_reask(gap);
    a.feed.service.in_transition_for(1);
    a.close_the_door().await;
    wait_shows(&a.lab, &a.id, 3).await;
    a.open_the_door().await;
    wait_shows(&a.lab, &a.id, 4).await;
    tokio::time::sleep(gap + Duration::from_secs(1)).await;
    assert_eq!(server_shows(&a.lab, &a.id).await.len(), 4);
    a.con.stop().await;
}

/// **A ceiling without `show` asks nothing at a close or a run's end**, and the
/// connection stands.
#[tokio::test]
async fn a_ceiling_without_show_is_asked_nothing_at_an_end() {
    let Some(a) = Agent::standing(&["unload"], "idle").await else {
        return;
    };
    a.feed.event(1, "load");
    a.feed.end();
    window_holds(&a.lab, &a.id, &[1]).await;
    a.close_the_door().await;
    tokio::time::sleep(SETTLE).await;
    assert!(server_shows(&a.lab, &a.id).await.is_empty());
    assert!(a.feed.service.ran().is_empty());
    assert!(a.con.status().admitted);
    a.con.stop().await;
}
