//! conforms: web-a-person-asks-for-a-replay-and-reads-how-it-ended
//!
//! **The page of an agent's replay** (Spec 6.8), over the real listener, to a
//! connector whose frames each test writes. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::{form, send_as, signed_in};
use crate::analysis_plan_tests::THIRD;
use crate::analysis_tab_tests::{holds, page, turn};
use crate::host;
use crate::link::frames::{FromClient, Position, ToClient};
use crate::passkeys_tests::authenticator;
use crate::replay_ask::Named;
use crate::replay_ask_tests::{ask_of, marked_over, next, replaying, says};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, answer, records};

const LINES: [&str; 4] = ["show", "replay", "unload", "load"];

async fn get(o: &Operated, uri: &str, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(&o.rig.app, "GET", uri, None, session).await;
    (status, page)
}

/// The replay's page for the marked turn, as bea reads it.
async fn shown(o: &Operated) -> String {
    let (status, page) = get(o, &uri(o, &turn(THIRD, "t-2")), &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

fn uri(o: &Operated, query: &str) -> String {
    format!("/workbench/analysis/{}/replay{query}", o.karl)
}

/// A press on the page, and where it leads or what it says.
async fn press(o: &Operated, session: &str, more: &[(&str, &str)]) -> (StatusCode, String) {
    let mut fields = vec![("run", THIRD), ("turn", "t-2")];
    fields.extend(more);
    let (status, _, page) = send_as(
        &o.rig.app,
        "POST",
        &uri(o, ""),
        Some(form(&fields)),
        session,
    )
    .await;
    (status, page)
}

/// The page once it holds `words`, within ten seconds.
async fn until(o: &Operated, words: &str) -> String {
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let page = shown(o).await;
        if crate::analysis_tab_tests::words(&page).contains(words) {
            return page;
        }
        assert!(
            tokio::time::Instant::now() < within,
            "{words:?} is not in: {}",
            crate::analysis_tab_tests::words(&page)
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// The next frame asks `verb`, and the agent answers it.
async fn answers(o: &mut Operated, verb: &str, said: Value, exit: i32) {
    match next(o).await {
        ToClient::Verb { id, verb: of, .. } if of == verb => {
            says(o, id, Ok(answer(verb, said, exit))).await;
        }
        other => panic!("{verb} is due: {other:?}"),
    }
}

/// A line of the trace of the replay that stands under `session`.
async fn line(o: &mut Operated, seq: u64, session: &str, kind: &str, payload: Value) {
    let run = format!("{THIRD}-replay");
    let event = TraceEvent {
        seq,
        mark: None,
        run: Some(run.clone()),
        turn: None,
        kind: Some(kind.into()),
        raw: json!({"kind": kind, "session": session, "run": run, "wall_ms": 1, "payload": payload}),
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
}

/// **The page asks before it unloads, tells each step once it happened, and
/// offers the load again.** The count comes from the replay's own trace, and
/// another session's line moves nothing. Talk holds no composer meanwhile.
///
/// Perturbations: unload with no word of it; count any session's turn; take
/// the outcome from no line; leave Talk its composer; load with no unload; or
/// forget the outcome at the unload.
#[tokio::test]
async fn a_replay_is_asked_followed_and_the_agent_loaded_again() {
    let Some(mut o) = marked_over("a_replay_is_asked_followed", &LINES).await else {
        return;
    };
    let tab = page(&o, &turn(THIRD, "t-2")).await;
    assert!(tab.contains(">Replay to here</a>"), "{tab}");
    let asks = shown(&o).await;
    holds(
        &asks,
        &[
            "so the agent is unloaded first. A conversation in progress ends.",
            "Unload the agent and replay",
            "up to its turn 2",
        ],
    );

    let (status, said) = press(&o, &o.bea_session, &[("act", "replay"), ("unloads", "yes")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    holds(
        &shown(&o).await,
        &["The agent is unloaded now", "bea asked for it at"],
    );
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    let (ask, session, _) = ask_of(&mut o).await;
    holds(
        &shown(&o).await,
        &["The model loads now", "The turns play again waits"],
    );
    says(
        &mut o,
        ask,
        Ok(answer("replay", replaying(&session, THIRD, 2), 0)),
    )
    .await;
    let runs = until(&o, "0 of 2 turns").await;
    holds(
        &runs,
        &[
            "Stop the replay and load the agent again",
            "The model loads done",
        ],
    );

    let talk = format!("/workbench/talk/{}", o.karl);
    let (_, talks) = get(&o, &talk, &o.bea_session).await;
    assert!(!talks.contains("<textarea"), "{talks}");
    holds(
        &talks,
        &["A replay stands on this agent, so it takes no message."],
    );

    // A read again answers nothing where nothing changed.
    let again = runs.split_once("hx-get=\"/workbench/analysis");
    let again = again.and_then(|(_, rest)| rest.split('"').next());
    let again = again.expect("it reads again");
    let again = format!("/workbench/analysis{again}").replace("&#38;", "&");
    let (status, same) = get(&o, &again, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{runs}\n{same}");
    line(&mut o, 1, "another", "turn.closed", json!({})).await;
    line(&mut o, 2, &session, "turn.closed", json!({})).await;
    until(&o, "1 of 2 turns").await;
    let (status, moved) = get(&o, &again, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    holds(&moved, &["1 of 2 turns"]);
    let parted = json!({"kind": "token_path", "position": 9, "recorded": 4, "recomputed": 5,
        "recorded_text": " basil", "recomputed_text": " thyme"});
    let outcome = json!({"outcome": {"kind": "diverged", "divergence": parted}});
    line(&mut o, 3, &session, "replay.closed", outcome).await;
    let words = "it wrote \" thyme\", and the first time \" basil\".";
    let ended = until(&o, words).await;
    holds(
        &ended,
        &["The turns play again done", "Load the agent again"],
    );
    assert!(
        !ended.contains("hx-get=\"/workbench/analysis"),
        "it reads again"
    );

    let (status, said) = press(&o, &o.bea_session, &[("act", "again")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    holds(&shown(&o).await, &["The replay's run is unloaded now"]);
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    answers(&mut o, "load", json!({"kind": "ready"}), 0).await;
    until(
        &o,
        &format!("The last replay: The model chose otherwise. At the first such place {words}"),
    )
    .await;
    let (_, talks) = get(&o, &talk, &o.bea_session).await;
    assert!(talks.contains("<textarea"), "{talks}");
    // The page of Talk that held no composer is opened again.
    let foot = format!("{talk}/now?replays=true");
    let (status, headers, _) = send_as(&o.rig.app, "GET", &foot, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.contains_key("hx-refresh"), "{headers:?}");
}

/// **An unload that stopped begins no replay**, and the page says so on its own
/// step. A person whose roles do not carry a replay reads the page and may
/// not begin one, and a press of theirs asks nothing. A page drawn while the
/// agent was down unloads nothing that runs since.
///
/// Perturbations: go on after a failed unload; or offer the button to anybody.
#[tokio::test]
async fn nothing_is_replayed_where_the_agent_stays_up() {
    let Some(mut o) = marked_over("nothing_is_replayed_where", &LINES).await else {
        return;
    };
    let yes = [("act", "replay"), ("unloads", "yes")];
    let (status, _) = press(&o, &o.bea_session, &yes).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let not = json!({"kind": "activity_not_at_rest"});
    answers(&mut o, "unload", not, 1).await;
    let stopped = until(&o, "An answer is being written").await;
    holds(
        &stopped,
        &[
            "The agent is unloaded stopped",
            "The conversation is made ready waits",
            "Unload the agent and replay",
        ],
    );

    let store = o.rig.store().clone();
    let (cal, session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let (status, _) = get(&o, &uri(&o, ""), &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, reads) = get(&o, &uri(&o, &turn(THIRD, "t-2")), &session).await;
    holds(&reads, &["Your roles on this agent do not carry a replay."]);
    assert!(reads.contains("class=\"primary\" disabled"), "{reads}");
    let (status, said) = press(&o, &session, &yes).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
    // One who may replay and not unload is refused where the agent runs, and
    // may go on where it is down.
    let carries = ["show".to_owned(), "replay".to_owned()];
    let set = host::role_set(&store, "observer", &carries, None).await;
    assert!(set.ok, "{}", set.value);
    let (_, reads) = get(&o, &uri(&o, &turn(THIRD, "t-2")), &session).await;
    holds(&reads, &["your roles on it do not carry the unload"]);
    let (status, said) = press(&o, &session, &yes).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
    let of = records(&o).await;
    let of_cal = of.iter().filter(|r| r.person_id.as_deref() == Some(&cal));
    let refused: Vec<_> = of_cal
        .map(|r| (r.action.as_str(), r.refusal.is_some()))
        .collect();
    assert_eq!(refused, [("replay", true), ("unload", true)]);
    assert!(
        o.rig
            .listener
            .replays_seen()
            .borrow()
            .values()
            .all(|seen| seen.replay == Named::None)
    );
}

/// **A turn of the conversation in progress** is asked for before its trace
/// has an end: the page says that it is not certain, the unload ends the trace,
/// and the replay waits for that end. A turn whose trace has no end for another
/// reason unloads nothing.
///
/// Perturbations: refuse every trace with no end; wait for none after the
/// unload; or let any open trace through.
#[tokio::test]
async fn the_conversation_in_progress_can_be_replayed() {
    let Some(mut o) = marked_over("the_conversation_in_progress", &LINES).await else {
        return;
    };
    let whole = crate::analysis_plan_tests::replayable(THIRD);
    let open = whole.trim_end().rsplit_once('\n').unwrap().0;
    stands_as(&o, &format!("{open}\n")).await;
    holds(
        &shown(&o).await,
        &[
            "is known for certain only once it has ended.",
            "Unload the agent and replay",
        ],
    );
    let yes = [("act", "replay"), ("unloads", "yes")];
    let (status, said) = press(&o, &o.bea_session, &yes).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    until(&o, "The conversation is made ready now").await;
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(200)).await;
    assert!(frames.is_empty(), "{frames:?}");
    stands_as(&o, &whole).await;
    let (ask, session, _) = ask_of(&mut o).await;
    says(
        &mut o,
        ask,
        Ok(answer("replay", replaying(&session, THIRD, 2), 0)),
    )
    .await;
    until(&o, "0 of 2 turns").await;
    line(
        &mut o,
        1,
        &session,
        "replay.closed",
        json!({"outcome": {"kind": "certified"}}),
    )
    .await;
    until(&o, "Every word came out again.").await;

    // A later conversation runs now, and this one's trace never got its end.
    stands_as(&o, &format!("{open}\n")).await;
    let later = "2026-12-30T08:00:00.000Z-a1-0000000000000004";
    crate::analysis_tab_tests::laid(&o, 4, later, &whole.replace(THIRD, later), "").await;
    let (status, said) = press(&o, &o.bea_session, &yes).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(&said, &["the trace that it needs has no end."]);
}

/// The marked conversation's trace is `text`, committed.
async fn stands_as(o: &Operated, text: &str) {
    let folder = o
        .rig
        .trace_store()
        .join(&o.karl)
        .join("tf-00000000000000f1");
    std::fs::write(folder.join("run-3.ndjson"), text).unwrap();
    sqlx::query("UPDATE trace.run SET file_bytes = $1 WHERE run_id = $2")
        .bind(text.len() as i64)
        .bind(THIRD)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
}
