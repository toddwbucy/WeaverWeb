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
use crate::analysis_fork_tests::{forked_from, picks};
use crate::analysis_plan_tests::THIRD;
use crate::analysis_press_tests::kept;
use crate::analysis_tab_tests::{holds, lacks, page, turn, words};
use crate::host;
use crate::link::frames::{FromClient, ToClient, capability};
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::play_on_tests::{
    BOTH, NEW, asks_nothing, over_a_save_point, shows, shows_as, stands, talked, turns_within,
    unloaded_and_asked,
};
use crate::replay_ask_tests::{ask_of, id, next, replaying, says};
use crate::verbs_tests::{Operated, answer, dial_gate, take_turn};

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
    let of = boxed(page).split_once("hx-get=\"")?.1;
    Some(decoded(of.split('"').next()?))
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
    holds(boxed(&talks), &["Go on in Talk"]);
    assert!(foot(&talks).contains("End this talk and load the agent again"));
    // Its trace has not landed, so it is still waited for.
    let look = again(&talks).expect("the answer is waited for");
    assert_eq!(get(&o, &look).await.0, StatusCode::NO_CONTENT);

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
    assert_eq!(again(&came), None, "its turn is over");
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
    // At its own address the box is closed, and leads to Talk.
    let theirs = page(&o, &turn(&fork, "t-2")).await;
    holds(boxed(&theirs), &["Go on in the fork", "Go on in Talk"]);
    assert!(!boxed(&theirs).contains("<textarea"), "{theirs}");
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
