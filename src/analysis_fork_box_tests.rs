//! conforms: web-a-turn-is-taken-anew-where-it-is-read
//!
//! **The box of the fork beside the open turn** (Spec 6.7), over the real
//! listener and the analysis program itself, to connectors whose frames each
//! test writes. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::adapters::gate::GateClose;
use crate::admin_tests::{form, send_as, signed_in};
use crate::agents_tests::Connector;
use crate::analysis_fork_tests::{forked_from, picks};
use crate::analysis_plan_tests::THIRD;
use crate::analysis_press_tests::kept;
use crate::analysis_tab_tests::{holds, lacks, page, turn, words};
use crate::host;
use crate::link::frames::{FromClient, ToClient, capability};
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::play_on_tests::{
    BOTH, NEW, asks_nothing, over_a_save_point, shows, shows_as, stands, talked, talked_over,
    turns_within, unloaded_and_asked,
};
use crate::replay_ask_tests::{ask_of, id, next, replaying, says};
use crate::replay_page_tests::{answers, says_state};
use crate::verbs_tests::{Operated, answer, close, dial_gate, send_hx, take_turn};
use crate::workbench_talk_tests::{gate_closes, landed_in};

const WAS: &str = "Every Tuesday and Friday, before breakfast.";

/// The page at the turn `t-2`, as the person of `session` reads it.
async fn at(o: &Operated, turn_of: &str, session: &str) -> String {
    let (status, page) = crate::analysis_tab_tests::asked(o, &turn(THIRD, turn_of), session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

/// The page's box alone.
fn boxed(page: &str) -> &str {
    let from = page.find(r#"<section class="fork""#).expect("the box");
    &page[from..from + page[from..].find("</section>").unwrap()]
}

/// What stands in the box of the message.
fn typed(page: &str) -> String {
    let text = boxed(page).split_once("<textarea").expect("a message").1;
    let text = text.split_once(">\n").unwrap().1;
    decoded(text.split("</textarea>").next().unwrap())
}

/// The page's foot alone.
fn foot(page: &str) -> String {
    let from = page.find(r#"<div id="look-foot""#).expect("the foot");
    words(&page[from..])
}

/// A press at the box or in the foot, by the person of `session`.
async fn sent(o: &Operated, session: &str, fields: &[(&str, &str)]) -> (StatusCode, String) {
    let to = format!("/workbench/analysis/{}/fork", o.karl);
    let all = [&[("run", THIRD)], fields].concat();
    let (status, _, page) = send_as(&o.rig.app, "POST", &to, Some(form(&all)), session).await;
    (status, page)
}

/// bea presses with `left` in the box, and the agent is asked first whether
/// something stands on it.
async fn presses(o: &mut Operated, left: &str) -> (StatusCode, String) {
    let to = format!("/workbench/analysis/{}/fork", o.karl);
    let fields = [
        ("run", THIRD),
        ("turn", "t-2"),
        ("act", "try"),
        ("unloads", "yes"),
        ("words", left),
    ];
    let (app, bea, body) = (o.rig.app.clone(), o.bea_session.clone(), form(&fields));
    let press = tokio::spawn(async move { send_as(&app, "POST", &to, Some(body), &bea).await });
    shows(o, Value::Null).await;
    let (status, _, said) = press.await.unwrap();
    (status, said)
}

/// The page at `t-2` once it holds `said`, within ten seconds.
async fn until(o: &Operated, said: &str) -> String {
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let page = at(o, "t-2", &o.bea_session).await;
        if words(&page).contains(said) {
            return page;
        }
        assert!(
            tokio::time::Instant::now() < within,
            "{said:?} is not in: {}",
            words(&page)
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// Where the box of `page` is read again.
fn again(page: &str) -> Option<String> {
    let mut asked = page.split("hx-get=\"").skip(1);
    let of = asked.find_map(|of| of.split('"').next().filter(|of| of.contains("/fork/now?")));
    of.map(decoded)
}

async fn get(o: &Operated, uri: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(&o.rig.app, "GET", uri, None, &o.bea_session).await;
    (status, page)
}

/// The agent says how it stands, asked by the server.
async fn tells(o: &mut Operated, run: &str, replay: Value) {
    let (listener, agent) = (o.rig.listener.clone(), id(o));
    let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
    shows_as(o, run, replay).await;
    assert!(heard.await.unwrap().is_ok());
}

/// **The box holds the turn's own message and says what its button does**, with
/// nothing asked of the agent. Where the turn cannot be replayed or taken anew,
/// the reason stands there.
///
/// Perturbations: ask the agent as the page is drawn; offer other words where
/// no turn before asked the model, where the appliance plays nothing on, or
/// where nobody wrote the message; or say no reason.
#[tokio::test]
async fn the_box_says_what_its_button_does() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("the_box_says_what", &trace, &BOTH).await else {
        return;
    };
    let _gate = dial_gate(&o).await;
    let open = at(&o, "t-2", &o.bea_session).await;
    assert_eq!(typed(&open), WAS);
    let of = boxed(&open);
    for holds in [
        r#"data-same="Replay it as it was" data-other="Try it">Replay it, or try other words"#,
        r#"name="unloads" value="yes""#,
        r#"name="words" data-was="Every Tuesday"#,
    ] {
        assert!(of.contains(holds), "{holds}: {of}");
    }
    assert!(!of.contains("disabled") && !of.contains("data-why"), "{of}");
    holds(
        of,
        &["The agent is unloaded first, so a talk in progress ends."],
    );
    assert!(foot(&open).starts_with("Keys:"), "{open}");
    assert_eq!(again(&open), None, "nothing moves");

    // No turn before it asked the model, so it can be replayed alone.
    let first = at(&o, "t-1", &o.bea_session).await;
    let of = boxed(&first);
    holds(
        of,
        &[
            "Replay it as it was",
            "It can only be replayed as it was. No turn before this one asked the model",
        ],
    );
    assert!(of.contains("readonly") && !of.contains("disabled"), "{of}");

    // A person whose roles carry neither reads why, once.
    let store = o.rig.store().clone();
    let (cal, session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let not = at(&o, "t-2", &session).await;
    let of = boxed(&not);
    let why = "Your roles on this agent do not carry a replay.";
    assert_eq!(words(of).matches(why).count(), 1, "{of}");
    assert!(of.contains("disabled") && of.contains("readonly"), "{of}");
    asks_nothing(&mut o).await;

    let Some(old) = talked("the_box_says_what", &trace, &[capability::REPLAY]).await else {
        return;
    };
    let _gate = dial_gate(&old).await;
    let open = at(&old, "t-2", &old.bea_session).await;
    holds(
        boxed(&open),
        &["Replay it as it was", "does not play on yet"],
    );

    // Nobody typed it, by the trace.
    let asked = r#""request":"Every Tuesday and Friday, before breakfast.","#;
    let untyped = trace.replacen(asked, "", 1);
    assert_ne!(untyped, trace);
    let events: Vec<&str> = untyped
        .lines()
        .filter_map(|line| line.split_once(r#""event":"#)?.1.strip_suffix('}'))
        .collect();
    let untyped = crate::analysis_tab_tests::chained(THIRD, &events, true);
    let Some(o) = talked("the_box_says_what", &untyped, &BOTH).await else {
        return;
    };
    let open = at(&o, "t-2", &o.bea_session).await;
    assert!(!boxed(&open).contains("<textarea"), "{open}");
    holds(boxed(&open), &["there is none to change"]);
}

/// **Unchanged words replay the turn**, and the press makes the Replay mark
/// that this needs. One line says how far it came and how it ended. No fork is
/// made, and one that was refused leaves no mark.
///
/// Perturbations: take words whose lines a browser ended for changed ones; make
/// no mark; or leave it where nothing was begun.
#[tokio::test]
async fn unchanged_words_replay_the_turn() {
    let Some(mut o) = talked("unchanged_words_replay", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let refused = json!({"kind": "replay_refused", "cause": "model", "recorded": "a",
        "declared": "b"});
    for takes in [false, true] {
        let (status, said) = presses(&mut o, WAS).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
        let begins = at(&o, "t-2", &o.bea_session).await;
        holds(boxed(&begins), &["The agent is unloaded now."]);
        lacks(
            &begins,
            &["Being made", "The new answer comes here.", "Fork, "],
        );
        assert!(boxed(&begins).contains("readonly"), "{begins}");
        assert!(again(&begins).is_some());
        assert!(foot(&begins).starts_with("The turn is replayed. You can leave this page."));
        assert_eq!(kept(&o).last().unwrap()["mark"], "replay");
        let ToClient::Verb { id, verb, .. } = next(&mut o).await else {
            panic!("the unload is due");
        };
        assert_eq!(verb, "unload");
        says(&mut o, id, Ok(answer("unload", json!({"kind": "left"}), 0))).await;
        let (ask, session, _) = ask_of(&mut o).await;
        let lines = kept(&o).len();
        if !takes {
            says(&mut o, ask, Ok(answer("replay", refused.clone(), 1))).await;
            shows(&mut o, Value::Null).await;
            let not = until(&o, "Its model was a then and is b now.").await;
            assert_eq!(typed(&not), WAS);
            // The mark of a replay that did not begin goes again.
            let within = tokio::time::Instant::now() + Duration::from_secs(10);
            while kept(&o).len() == lines {
                assert!(tokio::time::Instant::now() < within, "{:?}", kept(&o));
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            assert!(!page(&o, &turn(THIRD, "t-2")).await.contains("mark-replay"));
            continue;
        }
        let taken = replaying(&session, THIRD, 2);
        says(&mut o, ask, Ok(answer("replay", taken, 0))).await;
        until(
            &o,
            "The agent goes through the earlier turns again: 0 of 2 are done.",
        )
        .await;
        let source = json!({"session": "garden", "run": THIRD, "through": 2});
        let ended = json!({"session": session, "source": source, "turns": 2, "done": 2,
            "outcome": {"kind": "certified"}});
        tells(&mut o, &format!("{THIRD}-replay"), ended).await;
        let ends = until(&o, "Every word came out again.").await;
        assert_eq!(again(&ends), None, "nothing moves any more");
        assert!(foot(&ends).contains("Load the agent again"), "{ends}");
        assert_eq!(kept(&o).len(), lines, "it stays");
        // It stands on every turn's page, and the box of another is closed.
        let other = at(&o, "t-1", &o.bea_session).await;
        holds(boxed(&other), &["Another turn is replayed", "Go to it"]);
        assert!(!boxed(&other).contains("<button"), "{other}");
        assert!(foot(&other).contains("Load the agent again"), "{other}");
    }
}

/// **Changed words make a fork, and its answer comes beside the old one.** The
/// words are shown to the one who wrote them alone until the agent has them.
/// What moves is read again, and one that did not change is answered with
/// nothing.
///
/// Perturbations: mark it for a replay; show the words to whoever reads the
/// page; answer each read whole; read the program again though the trace did
/// not grow; leave the new side out; say nothing of a press that came too late,
/// or read its page again; or take the open turn off the fork's own page.
#[tokio::test]
async fn changed_words_make_a_fork_beside_the_old_answer() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("changed_words_make_a_fork", &trace, &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);

    let (status, said) = presses(&mut o, NEW).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let begins = at(&o, "t-2", &o.bea_session).await;
    holds(
        &begins,
        &[
            "As it was, ",
            "The fork",
            "The new answer comes here.",
            "Being made",
            NEW,
        ],
    );
    assert!(begins.contains("<ins>"), "{begins}");
    assert_eq!(typed(&begins), NEW);
    let rows = picks(&begins);
    assert!(rows[2].0 && rows[2].2.contains(NEW), "{rows:?}");
    assert!(foot(&begins).starts_with("A fork is being made. You can leave this page."));
    let theirs = at(&o, "t-2", &cal_session).await;
    holds(&theirs, &["The new answer comes here.", "Being made"]);
    lacks(&theirs, &["basil, please"]);
    assert!(kept(&o).is_empty(), "a fork needs no mark");

    // **A press that comes too late keeps its words too**, on the turn whose
    // fork is made and on another, and such a page stands.
    let bea = o.bea_session.clone();
    for (turn, why) in [("t-1", "No turn before this one"), ("t-2", "")] {
        let late = [("turn", turn), ("act", "try"), ("words", "And the mint?")];
        let (status, not) = sent(&o, &bea, &late).await;
        assert_eq!(status, StatusCode::CONFLICT, "{not}");
        holds(boxed(&not), &[why]);
        assert_eq!(typed(&not), "And the mint?");
        assert_eq!(again(&not), None, "{not}");
        assert!(!boxed(&not).contains("<button"), "{not}");
    }
    let other = at(&o, "t-1", &o.bea_session).await;
    holds(
        boxed(&other),
        &["A fork of another turn stands", "Go to it"],
    );
    assert!(boxed(&other).contains("turn=t-2"), "{other}");

    let (ask, go_on, _) = unloaded_and_asked(&mut o).await;
    assert_eq!(go_on["change"]["at"], 2);
    let fork = format!("{THIRD}-play-on");
    let source = json!({"session": "garden", "run": THIRD, "through": 1});
    let taken = json!({"kind": "replaying", "session": "garden", "source": source,
        "run": fork, "turns": 1});
    says(&mut o, ask, Ok(answer("replay", taken, 0))).await;
    shows(&mut o, stands(0, Value::Null)).await;
    let runs = until(&o, "The agent goes through the earlier turns again: 0 of 1").await;
    assert!(foot(&runs).contains("Stop the replay and load the agent again"));
    let look = again(&runs).expect("it moves");
    assert_eq!(get(&o, &look).await.0, StatusCode::NO_CONTENT);
    assert_eq!(turns_within(&mut gate, 200).await, [""; 0]);

    for _ in 0..2 {
        shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    }
    let (sent_turn, text) = take_turn(&mut gate).await;
    assert_eq!(text, NEW);
    until(
        &o,
        "The earlier turns came out word for word. The agent answers now.",
    )
    .await;
    let close = GateClose {
        kind: "answered".into(),
        run: Some(fork.clone()),
        turn: Some("t-2".into()),
        text: Some("It is well.".into()),
        finish: None,
        reason: None,
        raw: json!({"kind": "answered"}),
    };
    let (close, error) = (Some(close), None);
    let of = FromClient::Turn {
        id: sent_turn,
        close,
        error,
    };
    gate.send(of).await;
    let talks = until(
        &o,
        "The earlier turns came out word for word. Tools are off",
    )
    .await;
    holds(boxed(&talks), &["Go on in the fork"]);
    assert!(
        boxed(&talks).contains(r#"<textarea name="text""#),
        "{talks}"
    );
    assert!(foot(&talks).contains("End this talk and load the agent again"));
    // Its trace has not landed, so it is still waited for, and not for ever.
    let look = again(&talks).expect("the answer is waited for");
    assert_eq!(get(&o, &look).await.0, StatusCode::NO_CONTENT);
    let (before, _) = look.split_once("until=").expect("an end");
    let (status, late) = get(&o, &format!("{before}until=1")).await;
    assert_eq!(status, StatusCode::OK, "{late}");
    holds(&late, &["Nothing came of the fork's trace for 5 minutes."]);
    assert!(!late.contains("/fork/now"), "{late}");
    assert!(!late.contains("<textarea"), "{late}");

    let events = trace.lines().filter_map(|line| {
        let event = line.split_once(r#""event":"#)?.1.strip_suffix('}')?;
        Some(event.to_owned())
    });
    let own = [("t-2", "t-2", NEW)];
    forked_from(&o, (9, &fork), (THIRD, events.collect()), 1, &own).await;
    let (status, came) = get(&o, &look).await;
    assert_eq!(status, StatusCode::OK);
    for part in [
        r#"<div id="look-foot" class="look-foot" hx-swap-oob="true""#,
        r#"<div id="look-new" hx-swap-oob="true""#,
        r#"id="look-fork" hx-swap-oob="true""#,
        "<ins>",
    ] {
        assert!(came.contains(part), "{part}: {came}");
    }
    holds(&came, &["The fork, ", NEW]);
    lacks(&came, &["The new answer comes here.", "Being made"]);
    // **The composer stays as it is**, with what was typed in it meanwhile.
    assert!(!came.contains("<textarea"), "{came}");
    assert!(!came.contains(r#"id="chat-log""#), "{came}");
    assert!(came.contains(r#"<div id="look-late"></div>"#), "{came}");
    let whole = at(&o, "t-2", &cal_session).await;
    holds(&whole, &["As it was, ", "The fork, ", NEW]);
    assert_eq!(whole.matches(r#"id="look-fork""#).count(), 1);
    assert_eq!(picks(&whole).iter().filter(|row| row.0).count(), 1);
    // Read again from its own address, the open turn stays on the page.
    let own = format!(
        "/workbench/analysis/{}/fork/now?run={fork}&turn=t-2",
        o.karl
    );
    let (status, own) = get(&o, &own).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert!(
        own.contains("look-foot") && !own.contains("look-new"),
        "{own}"
    );
    // At its own address the talk goes on too.
    let own = page(&o, &turn(&fork, "t-2")).await;
    holds(boxed(&own), &["Go on in the fork", "Send"]);
    assert!(own.contains(r#"id="chat-log""#), "{own}");

    // **While the gate is away there is no box, and it comes by itself.**
    gate.shut().await;
    let away = until(&o, "gate-con is not connected, so the agent takes no turn").await;
    assert!(!boxed(&away).contains("<textarea"), "{away}");
    let look = again(&away).expect("the gate is waited for");
    let _gate = dial_gate(&o).await;
    let (status, came) = get(&o, &look).await;
    assert_eq!(status, StatusCode::OK, "{came}");
    assert!(boxed(&came).contains(r#"<textarea name="text""#), "{came}");
}

/// karl plays on from `t-2` in bea's words, and its first message is with the
/// gate. The fork's run and that turn's frame.
async fn forks(o: &mut Operated, gate: &mut Connector) -> (String, u64) {
    let (status, said) = presses(o, NEW).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (ask, _, _) = unloaded_and_asked(o).await;
    let fork = format!("{THIRD}-play-on");
    let source = json!({"session": "garden", "run": THIRD, "through": 1});
    let taken = json!({"kind": "replaying", "session": "garden", "source": source,
        "run": fork, "turns": 1});
    says(o, ask, Ok(answer("replay", taken, 0))).await;
    for _ in 0..2 {
        shows(o, stands(1, json!({"kind": "certified"}))).await;
    }
    let (first, text) = take_turn(gate).await;
    assert_eq!(text, NEW);
    (fork, first)
}

/// A message from the box, as htmx sends it: what the box holds, with `text`.
fn goes_on(o: &Operated, page: &str, text: &str) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let of = boxed(page);
    let to = of.split_once("hx-post=\"").expect("a composer").1;
    let to = to.split('"').next().unwrap().to_owned();
    let held = |name: &str| {
        let value = of.split_once(&format!(r#"name="{name}" value=""#));
        decoded(value.expect("a field").1.split('"').next().unwrap())
    };
    let fields = [
        ("text", text),
        ("run", &held("run")),
        ("alone", &held("alone")),
    ];
    let (app, bea, body) = (o.rig.app.clone(), o.bea_session.clone(), form(&fields));
    tokio::spawn(async move {
        let (status, _, said) = send_hx(&app, "POST", &to, Some(body), &bea).await;
        (status, said)
    })
}

/// **A person goes on in the fork where it is read** (Spec 6.7): the message
/// goes as Talk's does, the foot has the Stop while it runs, and once the agent
/// is in another talk nothing goes there, however often it is sent.
///
/// Perturbations: leave the Stop out of the foot; judge the message as Talk's
/// page does; let a person write whose roles carry no `turn`; or offer the box
/// before the first message is answered.
#[tokio::test]
async fn a_person_goes_on_in_the_fork_where_it_is_read() {
    let lines = ["show", "replay", "unload", "load", "stop"];
    let trace = over_a_save_point();
    let Some(mut o) = talked_over("a_person_goes_on_in", &trace, &lines, &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (fork, first) = forks(&mut o, &mut gate).await;

    // The places of the talk are there before the composer is, and are drawn
    // no second time.
    let runs = until(&o, "The agent answers now.").await;
    assert!(!boxed(&runs).contains("<textarea name=\"text\""), "{runs}");
    assert!(runs.contains(r#"id="talk-said""#), "{runs}");
    let look = again(&runs).expect("the answer is waited for");
    assert!(look.contains("on=true&goes=false"), "{look}");
    let answers = close("answered", Some("It is well."), None, None);
    gate_closes(&mut gate, first, (&fork, "t-2"), answers).await;
    let talks = until(
        &o,
        "The earlier turns came out word for word. Tools are off",
    )
    .await;
    let (status, came) = get(&o, &look).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        came.contains("bench-form") && !came.contains(r#"id="chat-log""#),
        "{came}"
    );

    let sends = goes_on(&o, &talks, "And the mint?");
    let (id, text) = take_turn(&mut gate).await;
    assert_eq!(text, "And the mint?");
    let begun = json!({"request": "And the mint?"});
    landed_in(&o, &fork, 1, Some("t-3"), "turn.started", begun);
    let of_foot = |page: &str| {
        let now = page
            .split_once(r#"<div id="talk-now""#)
            .expect("the foot")
            .1;
        decoded(
            now.split_once("hx-get=\"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap(),
        )
    };
    let idle = of_foot(&talks);
    let (status, stop) = get(&o, &idle).await;
    assert_eq!(status, StatusCode::OK, "{stop}");
    holds(&stop, &["Stop the answer now running"]);
    // Nothing of Talk's page beside it, which this one has no place for.
    assert!(!stop.contains("hx-swap-oob"), "{stop}");
    assert_eq!(get(&o, &of_foot(&stop)).await.0, StatusCode::NO_CONTENT);
    let at_foot = at(&o, "t-2", &o.bea_session).await;
    assert!(foot(&at_foot).contains("Stop the answer now running"));
    let answers = close("answered", Some("It is dry."), None, None);
    gate_closes(&mut gate, id, (&fork, "t-3"), answers).await;
    let (status, said) = sends.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    holds(&said, &["It is dry."]);

    // One whose roles carry no message reads why, and has no box.
    let theirs = at(&o, "t-2", &cal_session).await;
    holds(
        boxed(&theirs),
        &["Go on in the fork", "whose roles carry turn"],
    );
    assert!(!boxed(&theirs).contains("<textarea"), "{theirs}");

    // **The agent was loaded again elsewhere.**
    tells(&mut o, "run-9", Value::Null).await;
    for _ in 0..2 {
        let (status, not) = goes_on(&o, &talks, "And now?").await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{not}");
        holds(
            &not,
            &["This fork is over, and the agent is in another talk now."],
        );
        assert!(!not.contains("talk-run"), "{not}");
    }
    // Without a script too.
    let fields = [("text", "And now?"), ("run", &fork), ("alone", "true")];
    let to = format!("/agents/{}/turn", o.karl);
    let (app, bea) = (&o.rig.app, &o.bea_session);
    let (status, _, not) = send_as(app, "POST", &to, Some(form(&fields)), bea).await;
    assert_eq!(status, StatusCode::CONFLICT, "{not}");
    assert!(
        not.starts_with("Your message was not sent. This fork is over"),
        "{not}"
    );
    assert_eq!(turns_within(&mut gate, 200).await, [""; 0]);
}

/// **A first message that the agent did not get stands in the composer**, for
/// the one who wrote it.
///
/// Perturbations: leave them out; show them to whoever reads the page; or go on
/// showing them once the fork's trace holds a turn of its own.
#[tokio::test]
async fn an_unsent_first_message_stands_in_the_composer() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("an_unsent_first_message", &trace, &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let (fork, first) = forks(&mut o, &mut gate).await;
    let refused = GateClose {
        run: None,
        turn: None,
        ..close("refused", None, Some("not_ready"), None)
    };
    let (close, error) = (Some(refused), None);
    let id = first;
    gate.send(FromClient::Turn { id, close, error }).await;
    let page = until(&o, "The agent refused your message.").await;
    assert_eq!(typed(&page), NEW);
    holds(boxed(&page), &["Go on in the fork", "Send"]);
    holds(&page, &["The agent did not get the message."]);
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let theirs = at(&o, "t-2", &cal_session).await;
    assert_eq!(typed(&theirs), "");

    // **Sent from the box since**, it is no message that waits.
    let sends = goes_on(&o, &page, NEW);
    let (id, _) = take_turn(&mut gate).await;
    let answers = crate::verbs_tests::close("answered", Some("It is well."), None, None);
    gate_closes(&mut gate, id, (&fork, "t-2"), answers).await;
    assert_eq!(sends.await.unwrap().0, StatusCode::OK);
    let events = trace.lines().filter_map(|line| {
        let event = line.split_once(r#""event":"#)?.1.strip_suffix('}')?;
        Some(event.to_owned())
    });
    let own = [("t-2", "t-2", NEW)];
    forked_from(&o, (9, &fork), (THIRD, events.collect()), 1, &own).await;
    let page = at(&o, "t-2", &o.bea_session).await;
    assert_eq!(typed(&page), "");
    lacks(&page, &["The agent refused your message."]);
    holds(
        boxed(&page),
        &["The earlier turns came out word for word. Tools are off"],
    );
}

/// **A press that is not taken keeps its words in the box**, with the reason,
/// and nothing is asked of the agent or marked.
///
/// Perturbations: answer the page as its address does; send an empty message;
/// take words where the turn cannot be taken anew; fork a fork; leave the words
/// out where no box is drawn; or leave the button beside words that it would
/// not send.
#[tokio::test]
async fn a_press_that_is_not_taken_keeps_its_words() {
    let Some(mut o) = talked("a_press_that_is_not", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let _gate = dial_gate(&o).await;
    let bea = o.bea_session.clone();
    let tried = |turn, left| [("turn", turn), ("act", "try"), ("words", left)];
    let long = "x".repeat(60_000);
    for (turn, left, why) in [
        ("t-2", "  \r\n", "The message is empty."),
        ("t-1", NEW, "No turn before this one asked the model"),
        ("t-2", &long, "longer than the agent's gate takes"),
        ("t-7", NEW, "This conversation holds no such turn."),
    ] {
        let (status, said) = sent(&o, &bea, &tried(turn, left)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{said}");
        holds(&said, &[why]);
        match turn {
            "t-7" => holds(&said, &["You typed: And the basil, please?"]),
            _ => assert_eq!(typed(&said), left.replace("\r\n", "\n")),
        }
        // Its button would replay the words that stood there before.
        let button = turn == "t-2";
        assert!(
            turn == "t-7" || boxed(&said).contains("<button") == button,
            "{said}"
        );
    }
    let fork = [(
        "run",
        "2026-12-31T02:14:00.000Z-a1-0000000000000009-play-on",
    )];
    let to = format!("/workbench/analysis/{}/fork", o.karl);
    let body = form(&[&fork[..], &tried("t-2", NEW)].concat());
    let (status, _, said) = send_as(&o.rig.app, "POST", &to, Some(body), &bea).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &["It is not yet possible to fork a fork."]);

    let listener = o.rig.listener.clone();
    let places: Vec<_> = std::iter::from_fn(|| listener.admit_ask(&o.bea)).collect();
    assert!(!places.is_empty());
    let (status, said) = sent(&o, &bea, &tried("t-2", NEW)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    assert_eq!(typed(&said), NEW);
    drop(places);
    assert!(kept(&o).is_empty());
    asks_nothing(&mut o).await;
}

/// bea presses the way back in the foot of `page`.
fn goes_back(o: &Operated, page: &str) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let foot = page
        .split_once(r#"<div id="look-foot""#)
        .expect("the foot")
        .1;
    let shown = foot
        .split_once(r#"name="shown" value=""#)
        .expect("a way back")
        .1;
    let shown = decoded(shown.split('"').next().unwrap());
    let fields = [
        ("run", THIRD),
        ("turn", "t-2"),
        ("act", "again"),
        ("shown", &shown),
    ];
    let to = format!("/workbench/analysis/{}/fork", o.karl);
    let (app, bea, body) = (o.rig.app.clone(), o.bea_session.clone(), form(&fields));
    tokio::spawn(async move {
        let (status, _, said) = send_as(&app, "POST", &to, Some(body), &bea).await;
        (status, said)
    })
}

/// **The way back stands in the foot until the agent runs again**, also where
/// its load failed and nothing stands on it any more.
///
/// Perturbations: offer none once nothing stands; offer it to one who cannot
/// load the agent; ask for the right to unload it too; or forget what the page
/// has once the fork is over.
#[tokio::test]
async fn the_way_back_stands_until_the_agent_runs() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("the_way_back_stands", &trace, &BOTH).await else {
        return;
    };
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let mut gate = dial_gate(&o).await;
    let (fork, first) = forks(&mut o, &mut gate).await;
    let close = close("answered", Some("It is well."), None, None);
    gate_closes(&mut gate, first, (&fork, "t-2"), close).await;
    let talks = until(
        &o,
        "The earlier turns came out word for word. Tools are off",
    )
    .await;
    let back = goes_back(&o, &talks);
    shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    let (status, said) = back.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    answers(&mut o, "unload", json!({"kind": "left"}), 0).await;
    until(&o, "The agent is loaded now.").await;
    // **A page with the composer keeps it, and what was said there**, to the
    // end of the load too.
    let over = "This fork is over, so a message from here is not sent.";
    let keeps = |came: &str| {
        holds(came, &[over]);
        assert!(!came.contains("<section"), "{came}");
        assert!(!came.contains(r#"id="look-on""#), "{came}");
    };
    let look = again(&talks).expect("its trace is waited for");
    let (status, came) = get(&o, &look).await;
    assert_eq!(status, StatusCode::OK, "{came}");
    keeps(&came);
    let look = again(&came).expect("the load is waited for");
    answers(&mut o, "load", json!({"kind": "gpu_busy", "card": 1}), 1).await;
    says_state(&mut o, "unloaded").await;
    until(&o, "The agent is unloaded.").await;
    let (status, came) = get(&o, &look).await;
    assert_eq!(status, StatusCode::OK, "{came}");
    keeps(&came);
    let failed = until(&o, "The agent is unloaded.").await;
    assert!(foot(&failed).contains("Load the agent again"));
    let theirs = at(&o, "t-2", &cal_session).await;
    assert!(!foot(&theirs).contains("Load the agent again"));
    // One who can load it needs no right to unload it here.
    let loads = ["show".to_owned(), "load".to_owned()];
    let set = host::role_set(&store, "observer", &loads, None).await;
    assert!(set.ok, "{}", set.value);
    let theirs = at(&o, "t-2", &cal_session).await;
    assert!(foot(&theirs).contains("Load the agent again"), "{theirs}");
    assert!(!theirs.contains("look-back-why"), "{theirs}");

    let (status, said) = goes_back(&o, &failed).await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    answers(&mut o, "load", json!({"kind": "ready"}), 0).await;
    says_state(&mut o, "active").await;
    let runs = until(&o, "Keys: Up and Down").await;
    assert!(!foot(&runs).contains("Load the agent again"));
}
