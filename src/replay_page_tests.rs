//! conforms: web-a-person-asks-for-a-replay-and-reads-how-it-ended
//!
//! **The page of an agent's replay** (Spec 6.8), over the real listener, to a
//! connector whose frames each test writes. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::{form, send_as, signed_in};
use crate::analysis_plan_tests::THIRD;
use crate::analysis_tab_tests::{holds, lacks, page, turn};
use crate::host;
use crate::link::frames::{FromClient, Position, ToClient};
use crate::passkeys_tests::authenticator;
use crate::replay_ask::Named;
use crate::replay_ask_tests::{ask_of, id, marked_over, next, replaying, says, shows};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, answer, dial_gate, records, take_turn};

const LINES: [&str; 4] = ["show", "replay", "unload", "load"];

pub(crate) async fn get(o: &Operated, uri: &str, session: &str) -> (StatusCode, String) {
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

/// bea's press, which asks the agent first how it stands.
async fn begins(o: &mut Operated, session: &str, replay: Value) -> (StatusCode, String) {
    let fields = [
        ("run", THIRD),
        ("turn", "t-2"),
        ("act", "replay"),
        ("unloads", "yes"),
    ];
    let (app, to, body) = (o.rig.app.clone(), uri(o, ""), form(&fields));
    let session = session.to_owned();
    let press = tokio::spawn(async move { send_as(&app, "POST", &to, Some(body), &session).await });
    shows(o, replay).await;
    let (status, _, page) = press.await.unwrap();
    (status, page)
}

/// bea's replay stands: asked, the agent unloaded for it, and its stream taken.
/// It is named by its session.
async fn stands(o: &mut Operated) -> String {
    let bea = o.bea_session.clone();
    let (status, said) = begins(o, &bea, Value::Null).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    taken(o).await
}

/// The agent is unloaded for the replay that was asked for, and takes it.
async fn taken(o: &mut Operated) -> String {
    answers(o, "unload", json!({"kind": "left"}), 0).await;
    let (ask, session, _) = ask_of(o).await;
    let taken = answer("replay", replaying(&session, THIRD, 2), 0);
    says(o, ask, Ok(taken)).await;
    until(o, "0 of 2 turns").await;
    session
}

/// The agent says how it stands, once it is asked after a load.
async fn says_state(o: &mut Operated, state: &str) {
    let state = json!({"kind": "state", "state": state, "replay": null});
    answers(o, "show", state, 0).await;
}

/// The agent says how it stands, asked by the server.
async fn is_now(o: &mut Operated, state: &str) {
    let (listener, agent) = (o.rig.listener.clone(), id(o));
    let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
    says_state(o, state).await;
    assert!(heard.await.unwrap().is_ok());
}

/// bea's press that loads the agent again, over the replay `session`, which
/// asks the agent first how it stands.
async fn presses_load(o: &mut Operated, session: &str, replay: Value) -> (StatusCode, String) {
    let fields = [
        ("run", THIRD),
        ("turn", "t-2"),
        ("act", "again"),
        ("shown", session),
    ];
    let (app, to, body) = (o.rig.app.clone(), uri(o, ""), form(&fields));
    let bea = o.bea_session.clone();
    let press = tokio::spawn(async move { send_as(&app, "POST", &to, Some(body), &bea).await });
    shows(o, replay).await;
    let (status, _, said) = press.await.unwrap();
    (status, said)
}

/// The same, taken.
async fn loads(o: &mut Operated, session: &str, outcome: Value) {
    let stands = json!({"session": session, "turns": 2, "done": 0, "outcome": outcome,
        "source": {"session": "garden", "run": THIRD, "through": 2}});
    let (status, said) = presses_load(o, session, stands).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
}

/// Nothing is asked of the agent.
async fn asks_nothing(o: &mut Operated) {
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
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
    let (kind, turn) = kind.split_once(' ').unwrap_or((kind, ""));
    let event = TraceEvent {
        seq,
        mark: None,
        run: Some(run.clone()),
        turn: None,
        kind: Some(kind.into()),
        raw: json!({"kind": kind, "session": session, "run": run, "turn": turn, "wall_ms": 1, "payload": payload}),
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

/// **The unload before a replay writes no summary where that cuts nothing**:
/// the agent says that it is at rest, no message of this server's is with it,
/// and none leaves until the unload is answered. Else it is the unload that
/// waits.
///
/// **A save point is taken first**, and where none is known to be, nothing is
/// unloaded and the page says why.
///
/// Perturbations: force it whatever the agent says; over a turn that is with
/// the agent; without the person's right; let a message go meanwhile, or until
/// the agent has said that it is at rest; force it
/// with no save point asked, or whatever became of that; or take one with no
/// digest for one.
#[tokio::test]
async fn an_unload_before_a_replay_writes_no_summary_and_cuts_nothing() {
    const FORCED: &str = "force-unload";
    const SAVES: &str = "save-point";
    let lines = [&LINES[..], &[FORCED, SAVES]].concat();
    let taken = json!({"kind": "save_point_taken", "report": {"save_point": "ab".repeat(32)}});
    let idle = || json!({"kind": "state", "state": "idle", "replay": null});
    for case in [
        "rests",
        "writes",
        "with a message",
        "not theirs",
        "no saving",
        "not saved",
        "no digest",
    ] {
        let Some(mut o) = marked_over("an_unload_before_a_replay", &lines).await else {
            return;
        };
        let mut gate = dial_gate(&o).await;
        let to = format!("/agents/{}/turn", o.karl);
        let turn = |text: &str| Some(form(&[("text", text)]));
        let (app, bea) = (o.rig.app.clone(), o.bea_session.clone());
        if case == "with a message" {
            let (app, to, bea, sent) = (app.clone(), to.clone(), bea.clone(), turn("One."));
            tokio::spawn(async move { send_as(&app, "POST", &to, sent, &bea).await });
            take_turn(&mut gate).await;
        }
        if matches!(case, "not theirs" | "no saving") {
            let one = if case == "not theirs" { SAVES } else { FORCED };
            let verbs = [&LINES[..], &["turn", one]].concat();
            let verbs: Vec<String> = verbs.into_iter().map(str::to_owned).collect();
            let set = host::role_set(o.rig.store(), "operator", &verbs, None).await;
            assert!(set.ok, "{}", set.value);
        }
        let (status, said) = begins(&mut o, &bea, Value::Null).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{case}: {said}");
        let mut first = next(&mut o).await;
        if matches!(case, "rests" | "writes" | "not saved" | "no digest") {
            let state = match case {
                "writes" => json!({"kind": "state", "state": "active", "replay": null}),
                _ => idle(),
            };
            match first {
                ToClient::Verb { id, verb, .. } if verb == "show" => {
                    // The server's own way in is shut before it asks.
                    let early = send_as(&app, "POST", &to, turn("Zero."), &bea).await;
                    assert_eq!(early.0, StatusCode::CONFLICT, "{case}: {}", early.2);
                    says(&mut o, id, Ok(answer("show", state, 0))).await;
                }
                other => panic!("{case}: the agent is asked how it stands: {other:?}"),
            }
            let saved = match case {
                "rests" => Some((taken.clone(), 0)),
                "not saved" => Some((
                    json!({"kind": "save_point_not_taken", "leg": "published"}),
                    1,
                )),
                "no digest" => Some((json!({"kind": "save_point_taken"}), 0)),
                _ => None,
            };
            if let Some((said, exit)) = saved {
                answers(&mut o, SAVES, said, exit).await;
            }
            if matches!(case, "not saved" | "no digest") {
                let page = until(&o, "could not be saved first").await;
                let stands = "So it was not unloaded, and the talk stands as it was.";
                holds(&page, &[stands]);
                crate::verbs_tests::no_frame(&mut o.admin_con).await;
                assert!(!o.rig.listener.waits_first(&id(&o)), "{case}");
                continue;
            }
            first = next(&mut o).await;
        }
        let ToClient::Verb { id: ask, verb, .. } = first else {
            panic!("{case}: an unload is due: {first:?}");
        };
        assert_eq!(verb == FORCED, case == "rests", "{case}: {verb}");
        let (status, _, not) = send_as(&app, "POST", &to, turn("Two."), &bea).await;
        assert_eq!(status, StatusCode::CONFLICT, "{case}: {not}");
        assert!(not.contains("so it takes no other message now"), "{not}");
        says(&mut o, ask, Ok(answer(&verb, json!({"kind": "left"}), 0))).await;
        ask_of(&mut o).await;
        assert!(!o.rig.listener.waits_first(&id(&o)), "{case}");
        let alerts = o.rig.store().alerts_on(&id(&o), 9).await.unwrap();
        assert!(alerts.is_empty(), "{case}: {alerts:?}");
    }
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

    let bea = o.bea_session.clone();
    let (status, said) = begins(&mut o, &bea, Value::Null).await;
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
    // One that was open before keeps its box and what is written in it.
    let (_, foot) = get(&o, &format!("{talk}/now?go=Send"), &o.bea_session).await;
    let held = r#"<div id="talk-held" hx-swap-oob="innerHTML"><p"#;
    assert!(foot.contains(held), "{foot}");
    assert!(
        foot.contains("What you wrote stays here until you can send it."),
        "{foot}"
    );

    // A read again answers nothing where nothing changed.
    let again = runs.split_once("hx-get=\"/workbench/analysis");
    let again = again.and_then(|(_, rest)| rest.split('"').next());
    let again = again.expect("it reads again");
    let again = format!("/workbench/analysis{again}").replace("&#38;", "&");
    let (status, same) = get(&o, &again, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{runs}\n{same}");
    line(&mut o, 1, "another", "turn.closed t-1", json!({})).await;
    line(&mut o, 2, &session, "turn.closed t-1", json!({})).await;
    until(&o, "1 of 2 turns").await;
    let (status, moved) = get(&o, &again, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    holds(&moved, &["1 of 2 turns"]);
    let parted = json!({"kind": "token_path", "position": 9, "recorded": 4, "recomputed": 5,
        "recorded_text": " basil", "recomputed_text": " thyme"});
    let outcome = json!({"outcome": {"kind": "diverged", "divergence": parted}});
    line(&mut o, 3, &session, "replay.closed", outcome.clone()).await;
    let words = "the model wrote \" thyme\", and the first time \" basil\".";
    let ended = until(&o, words).await;
    holds(
        &ended,
        &["The turns play again done", "Load the agent again"],
    );
    assert!(
        !ended.contains("hx-get=\"/workbench/analysis"),
        "it reads again"
    );

    loads(&mut o, &session, outcome["outcome"].clone()).await;
    holds(&shown(&o).await, &["The replay is unloaded now"]);
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    answers(&mut o, "load", json!({"kind": "ready"}), 0).await;
    says_state(&mut o, "active").await;
    until(
        &o,
        &format!("The last replay: Other words came out. At the first such place {words}"),
    )
    .await;
    let (_, talks) = get(&o, &talk, &o.bea_session).await;
    assert!(talks.contains("<textarea"), "{talks}");
    assert!(talks.contains(r#"<div id="talk-held""#), "{talks}");
    let (_, foot) = get(&o, &format!("{talk}/now?go=held"), &o.bea_session).await;
    let clears = r#"<div id="talk-held" hx-swap-oob="innerHTML"></div>"#;
    assert!(foot.contains(clears), "{foot}");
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
    let bea = o.bea_session.clone();
    let (status, _) = begins(&mut o, &bea, Value::Null).await;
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
    let bea = o.bea_session.clone();
    let (status, said) = begins(&mut o, &bea, Value::Null).await;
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
    is_now(&mut o, "active").await;
    let yes = [("act", "replay"), ("unloads", "yes")];
    let (status, said) = press(&o, &o.bea_session, &yes).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(&said, &["the trace that it needs has no end."]);
    asks_nothing(&mut o).await;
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

/// **No press of an old page stops a replay that stands**, the page having
/// shown none, and none is begun beside it. The same press made twice leads to
/// the one that it began. Who may not load the agent leaves no word on its
/// page.
///
/// Perturbations: unload whatever stands for a new replay, or for a load whose
/// page showed another; answer a double press with a refusal; or load on a
/// press without the grant.
#[tokio::test]
async fn an_old_page_stops_no_replay() {
    let Some(mut o) = marked_over("an_old_page_stops_no", &LINES).await else {
        return;
    };
    let store = o.rig.store().clone();
    let granted = host::grant_add(&store, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (ada, bea) = (o.ada_session.clone(), o.bea_session.clone());
    let named = |session: &str, turns: u64| {
        json!({"session": session, "turns": turns, "done": 1, "outcome": null,
               "source": {"session": "garden", "run": THIRD, "through": 2}})
    };
    // One that was begun on the appliance is known by the agent's word alone.
    let (status, said) = begins(&mut o, &bea, named("by-hand", 9)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(
        &said,
        &["a replay stands on this agent already", "1 of 9 turns"],
    );
    asks_nothing(&mut o).await;
    is_now(&mut o, "active").await;
    let (status, said) = begins(&mut o, &bea, Value::Null).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (status, said) = press(&o, &ada, &[("act", "replay")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(&said, &["bea has a replay made ready on this server now"]);
    // Her own press again leads to it, and asks the agent nothing.
    let twice = [("act", "replay"), ("unloads", "yes")];
    let (status, said) = press(&o, &bea, &twice).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let session = taken(&mut o).await;
    until(&o, "0 of 2 turns").await;
    let (status, said) = press(&o, &ada, &twice).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(
        &said,
        &["a replay stands on this agent already", "0 of 2 turns"],
    );
    let (status, said) = press(&o, &bea, &twice).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (status, said) = press(&o, &ada, &[("act", "again")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(
        &said,
        &["this page showed something else than what stands now"],
    );
    let (status, said) = press(&o, &cal_session, &[("act", "again"), ("shown", &session)]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(&said, &["Your roles on this agent do not carry its load."]);
    asks_nothing(&mut o).await;
    assert!(o.rig.analysis.replays.again(&id(&o)).is_none());

    // Another stands by now, which the page did not show.
    let (status, said) = presses_load(&mut o, &session, named("by-hand", 9)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(
        &said,
        &["this page showed something else than what stands now"],
    );
    asks_nothing(&mut o).await;

    // The page asks the agent where its last word is old.
    let old = Duration::from_secs(3600);
    o.rig.listener.age_replay_word(&id(&o), old);
    let (app, to) = (o.rig.app.clone(), uri(&o, ""));
    let read = tokio::spawn(async move { send_as(&app, "GET", &to, None, &ada).await });
    shows(&mut o, named("by-hand", 8)).await;
    let (_, _, page) = read.await.unwrap();
    holds(&page, &["1 of 8 turns"]);
    lacks(&page, &["The model loads"]);
}

/// **A load after a replay that failed is told until the agent runs**, and the
/// question of a replay stands again then. A replay that was unloaded before
/// its end was heard is not told as the one before it, and its own last line
/// tells it still.
///
/// Perturbations: keep the failed load on the page, or tell it again after the
/// next unload; tell a load that went through after a later one; begin a replay
/// while the agent is being loaded; tell the outcome before it
/// as the last one's; or take no line after the unload.
#[tokio::test]
async fn what_the_last_acts_came_to_is_told_as_it_was() {
    let Some(mut o) = marked_over("what_the_last_acts_came", &LINES).await else {
        return;
    };
    let bea = o.bea_session.clone();
    let session = stands(&mut o).await;
    // A line that lands late is of a turn that is counted already.
    line(&mut o, 1, &session, "turn.closed t-2", json!({})).await;
    until(&o, "2 of 2 turns").await;
    line(&mut o, 2, &session, "turn.closed t-1", json!({})).await;
    loads(&mut o, &session, Value::Null).await;
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    until(&o, "The agent is loaded now").await;
    let (status, said) = press(&o, &bea, &[("act", "replay")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(
        &said,
        &["The agent is being loaded now, so no replay was begun."],
    );
    answers(&mut o, "load", json!({"kind": "gpu_busy", "card": 1}), 1).await;
    says_state(&mut o, "unloaded").await;
    let failed = until(&o, "The agent is loaded stopped").await;
    holds(
        &failed,
        &[
            "The replay is unloaded done",
            "gpu_busy",
            "was unloaded before this server heard how it came out",
        ],
    );
    assert!(
        failed.contains(">Load the agent again</button>"),
        "{failed}"
    );
    line(
        &mut o,
        3,
        &session,
        "replay.closed",
        json!({"outcome": {"kind": "certified"}}),
    )
    .await;
    until(&o, "The last replay: Every word came out again.").await;

    // It was loaded from its own page since, and later unloaded there.
    for state in ["idle", "unloaded", "idle"] {
        is_now(&mut o, state).await;
        lacks(&shown(&o).await, &["gpu_busy", "The agent is loaded"]);
    }
    let asks = shown(&o).await;
    holds(&asks, &["Unload the agent and replay"]);

    // The next replay is no better known than it is, whatever the last was.
    let next = stands(&mut o).await;
    lacks(&shown(&o).await, &["The last replay"]);
    loads(&mut o, &next, Value::Null).await;
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    answers(&mut o, "load", json!({"kind": "ready"}), 0).await;
    says_state(&mut o, "active").await;
    let after = until(&o, "The agent is loaded done").await;
    holds(
        &after,
        &[
            "was unloaded before this server heard",
            "The replay is unloaded done",
        ],
    );
    lacks(&after, &["Every word came out again."]);
    for state in ["unloaded", "idle"] {
        is_now(&mut o, state).await;
        lacks(&shown(&o).await, &["The agent is loaded"]);
    }
}

/// **A page that was drawn while the agent was down unloads nothing**: its
/// press says no word of an unload, and is refused where the agent runs by
/// then. Where the appliance goes away, the page says that it hears nothing.
///
/// Perturbations: unload whatever the press says; or leave out the word that
/// the appliance is away.
#[tokio::test]
async fn a_page_of_an_agent_that_was_down_unloads_nothing() {
    let Some(mut o) = marked_over("a_page_of_an_agent_that_was_down", &LINES).await else {
        return;
    };
    let (status, said) = press(&o, &o.bea_session, &[("act", "replay")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (ask, session, _) = ask_of(&mut o).await;
    says(
        &mut o,
        ask,
        Ok(answer("replay", json!({"kind": "agent_running"}), 1)),
    )
    .await;
    until(&o, "a replay needs it unloaded").await;
    asks_nothing(&mut o).await;
    drop(session);

    stands(&mut o).await;
    o.admin_con.shut().await;
    until(&o, "is not connected, so this page hears nothing").await;
}
