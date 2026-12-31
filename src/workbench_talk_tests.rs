//! conforms: web-talk-stops-the-turn-in-flight-and-keeps-what-arrived
//! conforms: web-talk-opens-on-the-past-for-every-grant-holder
//! conforms: web-a-message-goes-into-the-talk-that-its-page-showed
//!
//! The Workbench's Talk (Spec 6.6), against the real listener, a fake
//! gate-con and a fake admin-con. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::{form, send_as, signed_in};
use crate::agents_tests::Connector;
use crate::link::frames::{FromClient, ToClient};
use crate::link::listener::AskPoint;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::play_on_tests::shows_as;
use crate::traceview::parse_line;
use crate::verbs_tests::{
    Operated, SAID, answer, assert_fragment, close, dial_gate, dial_gate_naming, no_frame,
    operated, operated_with, records, send_hx, take_names, take_turn, take_verb,
};
use crate::workbench_tests::drawn;

type Answered = (StatusCode, axum::http::HeaderMap, String);

/// An event of karl's trace, in its window as the listener lands it.
fn landed(o: &Operated, seq: u64, turn: &str, kind: &str, payload: Value) {
    landed_in(o, "run-1", seq, Some(turn), kind, payload);
}

/// One of the run `run`, naming a turn or none.
pub(crate) fn landed_in(
    o: &Operated,
    run: &str,
    seq: u64,
    turn: Option<&str>,
    kind: &str,
    payload: Value,
) {
    let line = json!({"session": "s", "run": run, "turn": turn, "sequence": seq.to_string(),
                      "kind": kind, "wall_ms": 1_798_480_800_000_i64, "payload": payload});
    let event = parse_line(seq, &line.to_string());
    o.rig.listener.windows().ingest(&o.karl, event);
}

fn text(words: &str) -> Value {
    json!({"content": [{"type": "text", "text": words}]})
}

/// karl's load state, as an opening's `show` would have left it.
async fn state_is(o: &Operated, state: &str) {
    sqlx::query("UPDATE agent SET load_state = $2 WHERE agent_id = $1")
        .bind(&o.karl)
        .bind(state)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
}

async fn talk(o: &Operated, session: &str) -> String {
    decoded(&drawn(&o.rig.app, &format!("/workbench/talk/{}", o.karl), session).await)
}

fn posted(o: &Operated, to: &str, fields: String) -> tokio::task::JoinHandle<Answered> {
    let (app, session) = (o.rig.app.clone(), o.bea_session.clone());
    let uri = format!("/workbench/talk/{}/{to}", o.karl);
    tokio::spawn(async move { send_hx(&app, "POST", &uri, Some(fields), &session).await })
}

/// **Where a turn is placed, the page says the conversation is shared**: where
/// more than one enabled person holds `turn` on the agent, not with one, and
/// not once the second is disabled. A second press while one is on its way is
/// dropped.
///
/// Perturbation: say it whoever holds `turn`, or never, and it fails; drop the
/// form's `hx-sync` or its disabled button, and it fails.
#[tokio::test]
async fn talk_says_when_the_conversation_is_shared() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let _gate = dial_gate(&o).await;
    state_is(&o, "loaded").await;
    let page = async || {
        let page = talk(&o, &o.bea_session).await;
        let form = page.find("id=\"bench-form\"").expect("the composer");
        let form = &page[form..form + page[form..].find("</form>").unwrap()];
        for part in [
            "hx-sync=\"this:drop\"",
            "hx-disabled-elt=\"#bench-go button\"",
        ] {
            assert!(form.contains(part), "{part}: {form}");
        }
        form.contains("Others talk with this agent too, in the same conversation.")
    };
    assert!(!page().await, "one holder: no note");
    let s = o.rig.store();
    let (cara, _) = signed_in(&o.rig.app, s, &mut authenticator(), "cara").await;
    let granted = crate::host::grant_add(s, &cara, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    assert!(page().await, "two holders: the note");
    sqlx::query("UPDATE person SET enabled = false, version = version + 1 WHERE person_id = $1")
        .bind(&cara)
        .execute(&s.pool)
        .await
        .unwrap();
    assert!(!page().await, "the second disabled: no note");
}

/// An ask's answer past the page's wait, `cons` kept alive meanwhile: a
/// connector as quiet as the wait is long is dropped as a silent peer.
async fn outlasts(
    mut asked: tokio::task::JoinHandle<Answered>,
    cons: &mut [&mut Connector],
) -> Answered {
    loop {
        tokio::select! {
            done = &mut asked => return done.unwrap(),
            _ = tokio::time::sleep(Duration::from_millis(500)) => {
                for con in cons.iter_mut() {
                    con.send(FromClient::Heartbeat).await;
                }
            }
        }
    }
}

/// The foot read again, by the address the foot itself holds.
async fn again(o: &Operated, page: &str, session: &str) -> (StatusCode, String) {
    let at = page.find(r#"id="talk-now""#).expect("the foot's part");
    let rest = &page[at..];
    let uri = &rest[rest.find("hx-get=\"").unwrap() + 8..];
    let uri = &uri[..uri.find('"').unwrap()];
    let (status, _, body) = send_hx(&o.rig.app, "GET", uri, None, session).await;
    (status, decoded(&body))
}

/// The addresses at which the places on `page` ask for themselves, those of
/// the turns or those of a stop that did not end one.
fn asks(page: &str, of: &str) -> Vec<String> {
    let page = decoded(page);
    let addresses = page.split("hx-get=\"").skip(1);
    addresses
        .filter_map(|rest| rest.split('"').next())
        .filter(|uri| uri.contains(&format!("/{of}?")))
        .map(str::to_owned)
        .collect()
}

/// One of them read, as the page does every 2 seconds.
async fn read_at(o: &Operated, uri: &str) -> Answered {
    let (status, headers, body) = send_hx(&o.rig.app, "GET", uri, None, &o.bea_session).await;
    if status == StatusCode::OK && !body.is_empty() {
        assert_fragment(&body);
    }
    (status, headers, decoded(&body))
}

/// The gate's close of `turn` in `run`.
pub(crate) async fn gate_closes(
    gate: &mut Connector,
    id: u64,
    (run, turn): (&str, &str),
    close: crate::adapters::gate::GateClose,
) {
    let close = Some(crate::adapters::gate::GateClose {
        run: Some(run.to_owned()),
        turn: Some(turn.to_owned()),
        ..close
    });
    let error = None;
    gate.send(FromClient::Turn { id, close, error }).await;
}

fn has_stop(page: &str) -> bool {
    page.contains(">Stop the answer now running</button>")
}

/// **Talk stops the turn in flight and keeps what arrived of it** (Spec
/// 6.6), with the connection busy. No Stop stands while nothing runs. A turn
/// that never ends has one, on the page that placed it and on a page loaded
/// in its middle, which draws the turn and what had arrived; a read that
/// finds nothing new is 204, so a press is never swapped away. The press is
/// one `stop` of the person's own, behind another verb still waiting, and
/// "stopped" is said only once the appliance says it; the turn's own answer
/// then keeps what arrived, marked, and the page loaded in the middle draws
/// it in its place with no Stop. A stop that finds nothing running says so.
///
/// Perturbations (each measured 2026-12-28): read the turn in flight from
/// the page's own post alone, and the page loaded in the middle holds no
/// Stop; answer the read again whole when nothing changed, and it is 200;
/// draw the main button at every read, and Send is offered on its way;
/// say "stopped" on any answer, and the refused stop says so; leave the
/// window unread after a stop that failed, and its warning stands over a turn
/// that ended (measured 2026-12-29); draw the
/// gate's close alone, and what arrived is gone; offer the forced unload
/// whatever the grants, and a person who may only stop is offered it. Say
/// "this answer" on the button or after the press, and the words are not
/// found, which name the answer now running in every window.
#[tokio::test]
async fn talk_stops_the_turn_in_flight_and_keeps_what_arrived() {
    let Some(mut o) = operated(&["show", "stop", "load", "force-unload"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let page = talk(&o, &o.bea_session).await;
    assert!(!has_stop(&page), "{page}");
    assert!(
        page.contains(r#"form="bench-form" class="primary">Send</button>"#),
        "{page}"
    );
    // The chat's own module draws the person's words as they leave.
    assert!(page.contains("/assets/surfaces/chat.js"), "{page}");
    let (status, body) = again(&o, &page, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    // **A turn that never ends**, with part of its answer on the trace.
    let placed = posted(&o, "turn", form(&[("text", SAID)]));
    let (turn, _) = take_turn(&mut gate).await;
    landed(&o, 1, "t-1", "turn.started", json!({"request": SAID}));
    landed(&o, 2, "t-1", "message.user", text("[found] and more"));
    landed(&o, 3, "t-1", "message.assistant", text("the first half"));
    let (status, body) = again(&o, &page, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_fragment(&body);
    assert!(has_stop(&body), "{body}");
    // The Stop names the turn it was drawn for.
    let of = r#"name="run" value="run-1"><input type="hidden" name="turn" value="t-1">"#;
    assert!(body.contains(of), "{body}");
    // Send, disabled while its message is on its way, is not drawn anew.
    assert!(!body.contains("bench-go"), "{body}");
    let (status, _) = again(&o, &body, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // **A page loaded in its middle.**
    let middle = talk(&o, &o.bea_session).await;
    assert!(has_stop(&middle), "{middle}");
    let turns = asks(&middle, "turn");
    assert_eq!(turns.len(), 1, "{middle}");
    let (status, _, body) = read_at(&o, &turns[0]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "it runs still: {body}");
    assert!(middle.contains(SAID), "{middle}");
    assert!(!middle.contains("[found]"), "{middle}");
    assert!(middle.contains("the first half"), "{middle}");
    assert!(middle.contains("has not answered yet"), "{middle}");

    // **A second verb waits**, and the stop is asked all the same.
    let waits = crate::verbs_tests::ask_hx(&o.rig, &o.bea_session, &o.karl, "load");
    let (load, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");
    let pressed = posted(&o, "stop", String::new());
    let (stop, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "stop");
    let busy = answer("stop", json!({"kind": "invocation_in_flight"}), 1);
    say(&mut o, stop, busy).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_fragment(&body);
    assert!(body.contains("busy with another command"), "{body}");
    assert!(!body.contains("hx-swap-oob"), "{body}");
    assert!(body.contains(r#"value="force-unload""#), "{body}");
    assert!(!body.contains("Stopped."), "{body}");
    let stands = asks(&body, "stop");
    assert_eq!(stands.len(), 1, "{body}");
    let (status, _, body) = read_at(&o, &stands[0]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "it runs still: {body}");
    let refused = answer("load", json!({"kind": "agent_running"}), 1);
    say(&mut o, load, refused).await;
    waits.await.unwrap();

    let pressed = posted(&o, "stop", String::new());
    let (stop, _, _) = take_verb(&mut o.admin_con).await;
    landed(
        &o,
        4,
        "t-1",
        "turn.closed",
        json!({"close": "stopped", "reason": "directive"}),
    );
    let stopped = close("stopped", None, Some("directive"), None);
    gate_closes(&mut gate, turn, ("run-1", "t-1"), stopped).await;
    let done = answer("stop", json!({"kind": "turn_aborted", "turn": "t-1"}), 0);
    say(&mut o, stop, done).await;
    let (_, _, body) = pressed.await.unwrap();
    assert!(
        body.contains(
            "The answer that was running is stopped. What had arrived of it stays. A message that waits behind it goes on."
        ),
        "{body}"
    );
    assert!(!body.contains("force-unload"), "{body}");
    let (status, _, body) = placed.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_fragment(&body);
    assert!(body.contains("the first half"), "{body}");
    assert!(body.contains("Stopped by a person."), "{body}");
    assert!(!body.contains(SAID), "the words are never answered back");

    let (status, body) = again(&o, &middle, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!has_stop(&body), "{body}");
    let (status, _, drawn) = read_at(&o, &turns[0]).await;
    assert_eq!(status, StatusCode::OK, "{drawn}");
    assert!(drawn.contains("the first half"), "{drawn}");
    assert!(drawn.contains("Stopped by a person."), "{drawn}");
    assert!(asks(&drawn, "turn").is_empty(), "drawn once: {drawn}");
    // What the failed stop said and offered goes with the turn.
    let (status, _, gone) = read_at(&o, &stands[0]).await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert_eq!(gone.trim(), r#"<div id="talk-not-stopped"></div>"#);
    let (status, _) = again(&o, &body, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "drawn once");

    let pressed = posted(&o, "stop", String::new());
    let (stop, _, _) = take_verb(&mut o.admin_con).await;
    say(&mut o, stop, answer("stop", json!({"kind": "at_rest"}), 0)).await;
    let (_, _, body) = pressed.await.unwrap();
    assert!(body.contains("Nothing was running."), "{body}");

    // **The forced unload is one `force-unload` of the person's own**, its
    // answer in plain words, a refusal's code last.
    for (exit, kind, words) in [
        (
            1,
            "save_point_not_taken",
            "The appliance's words: save_point_not_taken.",
        ),
        (0, "unloaded", "Load it again before you talk."),
    ] {
        let pressed = posted(&o, "force", String::new());
        let (force, verb, _) = take_verb(&mut o.admin_con).await;
        assert_eq!(verb, "force-unload");
        let done = answer("force-unload", json!({"kind": kind}), exit);
        say(&mut o, force, done).await;
        let (status, _, body) = pressed.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_fragment(&body);
        assert!(decoded(&body).contains(words), "{body}");
        assert_eq!(body.contains("status ok"), exit == 0, "{body}");
    }

    // One who may stop and not force is not offered the force.
    let s = o.rig.store().clone();
    sqlx::query("UPDATE role SET verbs = '{show,turn,stop}' WHERE name = 'observer'")
        .execute(&s.pool)
        .await
        .unwrap();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = crate::host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let uri = format!("/workbench/talk/{}/stop", o.karl);
    landed(&o, 5, "t-2", "turn.started", json!({}));
    let app = o.rig.app.clone();
    let pressed = tokio::spawn(async move {
        send_hx(&app, "POST", &uri, Some(String::new()), &cara_session).await
    });
    let (stop, _, _) = take_verb(&mut o.admin_con).await;
    let refused = answer("stop", json!({"kind": "unanswered"}), 1);
    say(&mut o, stop, refused).await;
    let (_, _, body) = pressed.await.unwrap();
    assert!(
        body.contains("not stopped</span> The answer may still run."),
        "{body}"
    );
    assert!(!body.contains("force-unload"), "{body}");

    // **A stop that failed once the turn had ended leaves no warning.**
    let pressed = posted(&o, "stop", String::new());
    let (stop, _, _) = take_verb(&mut o.admin_con).await;
    let clean = json!({"close": "clean"});
    landed(&o, 6, "t-2", "turn.closed", clean);
    let refused = answer("stop", json!({"kind": "unanswered"}), 1);
    say(&mut o, stop, refused).await;
    let (_, _, body) = pressed.await.unwrap();
    assert!(body.contains("The answer has ended."), "{body}");
    assert!(!body.contains("not stopped"), "{body}");
    assert!(asks(&body, "stop").is_empty(), "{body}");
}

async fn say(o: &mut Operated, id: u64, outcome: crate::link::frames::VerbOutcome) {
    let frame = FromClient::Verb {
        id,
        outcome: Some(outcome),
        error: None,
    };
    o.admin_con.send(frame).await;
}

/// **A stop not answered in the page's wait says so and offers the forced
/// unload in words** (Spec 6.6), and a person whose roles carry no `stop`
/// is told so where the Stop would stand, with their press refused.
///
/// Perturbations (each measured 2026-12-29): in `stop`, take a window with no
/// turn in flight for the turn's end, and the page says that it has ended; in
/// `stop_again`, the same, and the warning goes; there, know no later turn,
/// and it stays for ever; in `turn_again`, wait for an unloaded agent too, and
/// its place asks for ever.
#[tokio::test]
async fn a_stop_unanswered_offers_the_forced_unload_and_a_stop_not_held_is_said() {
    let ceiling = ["show", "stop", "force-unload"];
    let Some(mut o) = operated_with(&ceiling, Duration::from_secs(4)).await else {
        return;
    };
    let s = o.rig.store().clone();
    state_is(&o, "active").await;
    // **A window just begun again ends no turn**: what the page says of one
    // stays until the window tells.
    o.rig.listener.windows().mark(&o.karl, "the link came back");
    for of in ["stop", "turn"] {
        let uri = format!("/workbench/talk/{}/{of}?run=run-1&turn=t-1", o.karl);
        let (status, _, body) = read_at(&o, &uri).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{of}: {body}");
        // An unloaded agent sends it nothing more, so the place ends.
        state_is(&o, "unloaded").await;
        let (status, _, body) = read_at(&o, &uri).await;
        assert_eq!(status, StatusCode::OK, "{of}: {body}");
        assert!(asks(&body, of).is_empty(), "{body}");
        state_is(&o, "active").await;
    }
    // **Nor does a window that holds an earlier turn's close alone**: the
    // Stop names its own turn, and what became of that one is not known.
    landed(&o, 1, "t-0", "turn.started", json!({}));
    landed(&o, 2, "t-0", "turn.closed", json!({"close": "clean"}));
    let pressed = posted(&o, "stop", form(&[("run", "run-1"), ("turn", "t-1")]));
    let (_, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "stop");
    let (status, _, body) = outlasts(pressed, &mut [&mut o.admin_con]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert!(body.contains("The answer may still run."), "{body}");
    assert!(body.contains("must be loaded again"), "{body}");
    assert!(body.contains(r#"value="force-unload""#), "{body}");
    assert!(!body.contains("has ended"), "{body}");
    let stands = &asks(&body, "stop")[0];
    assert!(stands.contains("run=run-1&turn=t-1"), "{stands}");
    let gone = async || {
        let (status, _, body) = read_at(&o, stands).await;
        assert_eq!(status == StatusCode::OK, body.contains("talk-not-stopped"));
        status == StatusCode::OK
    };
    assert!(!gone().await, "an earlier turn's close ends no other");
    landed(&o, 3, "t-1", "turn.started", json!({}));
    assert!(!gone().await, "it runs");
    // Its own close was lost, and the agent serves another turn.
    landed(&o, 4, "t-2", "turn.started", json!({}));
    assert!(gone().await);

    sqlx::query("UPDATE role SET verbs = '{show,turn}' WHERE name = 'observer'")
        .execute(&s.pool)
        .await
        .unwrap();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = crate::host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    state_is(&o, "unloaded").await;
    let page = talk(&o, &cara_session).await;
    assert!(!page.contains("Load it again"), "{page}");
    assert!(page.contains("A person who may load it must"), "{page}");
    assert!(page.contains("The agent is not running."), "{page}");
    state_is(&o, "active").await;
    let page = talk(&o, &cara_session).await;
    assert!(!has_stop(&page), "{page}");
    assert!(page.contains("do not let you stop it"), "{page}");
    let uri = format!("/workbench/talk/{}/stop", o.karl);
    let (status, _, body) = send_as(&o.rig.app, "POST", &uri, None, &cara_session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    no_frame(&mut o.admin_con).await;
}

/// **A turn that outlasts the page's wait keeps its place** (Spec 6.6): its
/// answer says so where it stands and asks for itself there, and once it is
/// stopped what had arrived takes that place, the person's words, which the
/// page drew itself, not said again. Where another person's turn is the one
/// in flight, it asks for none.
///
/// Perturbation (each measured 2026-12-28): let the turn ask for none, and
/// what had arrived is never drawn; ask for the turn in flight whatever its
/// words, and another person's stands in this one's place; draw a turn the
/// gate closed whole from the trace, and what to do about it is gone
/// (measured 2026-12-29).
#[tokio::test]
async fn a_turn_past_the_pages_wait_keeps_its_place_and_what_arrived() {
    let Some(mut o) = operated_with(&["show", "stop"], Duration::from_secs(4)).await else {
        return;
    };
    state_is(&o, "active").await;
    let mut gate = dial_gate(&o).await;
    let begun = |o: &Operated, seq, turn: &str, words: &str| {
        landed(o, seq, turn, "turn.started", json!({"request": words}));
        landed(o, seq + 1, turn, "message.user", text("[found] and more"));
    };
    let placed = posted(&o, "turn", form(&[("text", SAID)]));
    take_turn(&mut gate).await;
    begun(&o, 1, "t-1", "another person's words");
    let (status, _, body) = outlasts(placed, &mut [&mut gate, &mut o.admin_con]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert!(asks(&body, "turn").is_empty(), "{body}");
    assert!(body.contains("Load this page again later"), "{body}");
    landed(&o, 3, "t-1", "turn.closed", json!({"close": "clean"}));

    let placed = posted(&o, "turn", form(&[("text", SAID)]));
    take_turn(&mut gate).await;
    begun(&o, 4, "t-2", SAID);
    landed(&o, 6, "t-2", "message.assistant", text("round and round"));
    let (status, _, body) = outlasts(placed, &mut [&mut gate, &mut o.admin_con]).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert_fragment(&body);
    assert!(!body.contains("hx-swap-oob"), "its place alone: {body}");
    let turns = asks(&body, "turn");
    assert_eq!(turns.len(), 1, "{body}");
    let (status, _, body) = read_at(&o, &turns[0]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let stopped = json!({"close": "stopped", "reason": "directive"});
    landed(&o, 7, "t-2", "turn.closed", stopped);
    let (status, _, body) = read_at(&o, &turns[0]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("round and round"), "{body}");
    assert!(body.contains("Stopped by a person."), "{body}");
    assert!(!body.contains(SAID), "the page drew the words: {body}");

    // **The gate's close before the trace's**: the turn asks for itself too,
    // so what arrives after the gate's close is still drawn.
    let placed = posted(&o, "turn", form(&[("text", SAID)]));
    let (turn, _) = take_turn(&mut gate).await;
    begun(&o, 8, "t-3", SAID);
    let failed = close("stopped", None, Some("the agent's loop failed"), None);
    gate_closes(&mut gate, turn, ("run-1", "t-3"), failed).await;
    let (_, _, body) = placed.await.unwrap();
    assert!(body.contains("You can send the message again"), "{body}");
    let turns = asks(&body, "turn");
    landed(&o, 10, "t-3", "message.assistant", text("late words"));
    let stopped = json!({"close": "stopped", "reason": "directive"});
    landed(&o, 11, "t-3", "turn.closed", stopped);
    let (_, _, body) = read_at(&o, &turns[0]).await;
    assert!(body.contains("late words"), "{body}");
    // Into a place of its own: what the gate's close says to do stays.
    assert!(body.trim().starts_with(r#"<div class="talk-did">"#));
    assert!(!body.contains("talk-note"), "{body}");
}

/// **Each turn takes its own answer, by its run and its name** (Spec 6.6):
/// two whose answers came before their traces ask apart, and the one that
/// closes first fills its own place. **The gate's answer stays**: what the
/// trace says is drawn under it, and neither a digest that stands for a long
/// text there, nor a turn of an earlier run that bears the same name, takes
/// its place. A turn the window never met asks too; one whose trace never
/// comes asks no more past its time, and keeps its words.
///
/// Perturbations (each measured 2026-12-29): in `turn`, take what runs now
/// for the turn a close names, and the turn never met asks for none; know a
/// close by its turn's name alone, and the older run's rows are drawn; in
/// `turn_again`, draw the trace's text of a kept turn too, and the answer is
/// said twice; drop the bound, and it asks for ever.
#[tokio::test]
async fn each_turn_takes_its_own_answer_and_the_gates_stays() {
    let Some(o) = operated_with(&["show", "stop"], Duration::from_secs(8)).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let row = |run: &str, seq: u64, turn: &str| {
        let row = json!({"table": "notes", "write": "add_note", "origin": "loop",
                         "values": {"note": format!("of {run} {turn}")}});
        landed_in(&o, run, seq, Some(turn), "state.change", row);
        let ask = json!({"ask": "change_state", "value": {"landed": true},
                         "written": {"run": run, "sequence": seq}});
        landed_in(&o, run, seq + 1, Some(turn), "loop.ask", ask);
    };
    // One's text stands in its trace, and the other's is a digest alone.
    let closes = |run: &str, seq: u64, turn: &str| {
        let said = format!("The answer of {turn}.");
        let digest = crate::link::admin_service::sha256_hex(said.as_bytes());
        let mut own = json!({"close": "clean", "reply": {"text_sha256": digest}});
        if turn == "t-2" {
            own["reply_text"] = json!(said);
        }
        landed_in(&o, run, seq, Some(turn), "turn.closed", own);
    };
    // An earlier run's turn of the first one's name.
    landed_in(&o, "run-1", 1, Some("t-1"), "turn.started", json!({}));
    row("run-1", 2, "t-1");
    closes("run-1", 4, "t-1");
    landed_in(&o, "run-2", 1, None, "load", json!({}));
    let mut places = Vec::new();
    for turn in ["t-1", "t-2"] {
        let placed = posted(&o, "turn", form(&[("text", SAID)]));
        let (id, _) = take_turn(&mut gate).await;
        let said = format!("The answer of {turn}.");
        let answers = close("answered", Some(said.as_str()), None, None);
        gate_closes(&mut gate, id, ("run-2", turn), answers).await;
        let (status, _, body) = placed.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains(&said), "{body}");
        assert!(!body.contains("talk-rows"), "{body}");
        let turns = asks(&body, "turn");
        assert_eq!(turns.len(), 1, "{body}");
        places.push(turns[0].clone());
    }
    let stands = async |place: &str| read_at(&o, place).await.0;
    assert_eq!(stands(&places[0]).await, StatusCode::NO_CONTENT);
    for (seq, i, turn) in [(10, 1, "t-2"), (20, 0, "t-1")] {
        landed_in(&o, "run-2", seq, Some(turn), "turn.started", json!({}));
        row("run-2", seq + 1, turn);
        assert_eq!(stands(&places[i]).await, StatusCode::NO_CONTENT);
        closes("run-2", seq + 3, turn);
        let (status, _, body) = read_at(&o, &places[i]).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains(&format!("of run-2 {turn}")), "{body}");
        // Its rows alone, its answer not said again, and the words over
        // them are the loop's own.
        assert!(body.trim().starts_with(r#"<div class="talk-did own">"#));
        assert!(!body.contains("talk-said"), "{body}");
        assert!(asks(&body, "turn").is_empty(), "{body}");
        if i == 1 {
            assert_eq!(stands(&places[0]).await, StatusCode::NO_CONTENT);
        }
    }

    let never = places[0].replace("turn=t-1", "turn=t-9");
    assert_eq!(stands(&never).await, StatusCode::NO_CONTENT);
    let (before, until) = never.split_once("until=").unwrap();
    let rest = until.trim_start_matches(|c: char| c.is_ascii_digit());
    let (status, headers, body) = read_at(&o, &format!("{before}until=1{rest}")).await;
    assert_eq!((status.as_u16(), body.as_str()), (286, ""));
    assert_eq!(headers["HX-Reswap"], "none");
}

/// **Where the live window lost lines of a turn, its answer is read by that**
/// (Spec 6.6), as in the run's file: the text before them is not drawn for
/// the decode after them. A connection that went and came again loses none
/// by itself.
///
/// Perturbations (each measured 2026-12-29): pass every mark over, and the
/// words before the tool are drawn; take every mark for a loss, and a
/// reconnect takes the answer away.
#[tokio::test]
async fn a_hole_in_the_live_window_is_not_read_over() {
    let Some(o) = operated(&["show", "stop"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let lost = format!("{}it went", crate::traceview::LINK_LOST);
    let marks = [
        (crate::traceview::RECONNECTED, true),
        (lost.as_str(), true),
        ("5 lines were not kept", false),
    ];
    for (i, (mark, told)) in marks.into_iter().enumerate() {
        let (turn, base) = (format!("t-{i}"), 10 * i as u64);
        landed(
            &o,
            base + 1,
            &turn,
            "turn.started",
            json!({"request": SAID}),
        );
        let page = talk(&o, &o.bea_session).await;
        landed(&o, base + 2, &turn, "message.assistant", text("I look."));
        o.rig.listener.windows().mark(&o.karl, mark);
        let ask = json!({"ask": "decode", "tag": 1, "value": {"decode": 1}});
        landed(&o, base + 3, &turn, "loop.ask", ask);
        let closed = json!({"close": "clean", "reply": {"decode": 1}});
        landed(&o, base + 4, &turn, "turn.closed", closed);
        let (_, _, body) = read_at(&o, &asks(&page, "turn")[0]).await;
        assert_eq!(body.contains("I look."), told, "{mark}: {body}");
        assert_eq!(body.contains("The trace does not tell"), !told, "{body}");
    }
}

/// **A turn is known by its run and its name** (Spec 6.6): a closed turn has
/// no Stop once the server's own mark or a new run's `load` follows it, and
/// a turn of the new run that bears an old one's name is drawn after it,
/// under a conversation of its own, and takes its own answer.
///
/// Perturbations (each measured 2026-12-28): walk the window from its end
/// whatever run stands there, and the closed turn has a Stop; know a turn by
/// its name alone, and the new run's is not drawn.
#[tokio::test]
async fn a_turn_is_known_by_its_run_and_its_name() {
    let Some(o) = operated(&["show", "stop"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    crate::past_talk_tests::two_runs(o.rig.store(), &o.rig.trace_store(), &o.karl).await;
    let in_last = |seq, kind: &str, payload| {
        landed_in(&o, "r-last", seq, Some("t"), kind, payload);
    };
    in_last(1, "turn.started", json!({}));
    in_last(2, "turn.closed", json!({"close": "clean"}));
    o.rig.listener.windows().mark(&o.karl, "the link came back");
    let page = talk(&o, &o.bea_session).await;
    assert!(!has_stop(&page), "{page}");
    landed_in(&o, "r-last", 3, Some("u"), "turn.started", json!({}));
    landed_in(&o, "r-new", 1, None, "load", json!({}));
    let page = talk(&o, &o.bea_session).await;
    assert!(!has_stop(&page), "the new run has no turn: {page}");

    let begun = json!({"request": "asked in the new run"});
    landed_in(&o, "r-new", 2, Some("t"), "turn.started", begun);
    let page = talk(&o, &o.bea_session).await;
    assert!(has_stop(&page), "{page}");
    assert_eq!(
        page.matches("A new conversation began").count(),
        3,
        "{page}"
    );
    let turns = asks(&page, "turn");
    assert_eq!(turns.len(), 1, "{page}");
    let old = page.find("what was answered last").expect("the old turn");
    let new = page.find("asked in the new run").expect("the new turn");
    let drawn = page.find("/turn?run=r-new").unwrap();
    assert!(old < drawn && drawn < new, "{page}");
    let clean = json!({"close": "clean"});
    landed_in(&o, "r-new", 3, Some("t"), "message.assistant", text("anew"));
    landed_in(&o, "r-new", 4, Some("t"), "turn.closed", clean);
    let (_, body) = again(&o, &page, &o.bea_session).await;
    assert!(!has_stop(&body), "{body}");
    let (_, _, body) = read_at(&o, &turns[0]).await;
    assert!(body.contains("anew"), "{body}");

    // **An agent that went down in the middle of a turn has neither Stop
    // nor Send**: the page says it does not run, and its main button leads
    // to Load, on the page already open too.
    landed_in(&o, "r-new", 5, Some("u"), "turn.started", json!({}));
    let before = talk(&o, &o.bea_session).await;
    assert!(has_stop(&before) && before.contains(">Send<"), "{before}");
    // The panel of an agent with no setup says its state in these words.
    assert!(before.contains("<dd>loaded</dd>"), "{before}");
    state_is(&o, "unloaded").await;
    let page = talk(&o, &o.bea_session).await;
    assert!(!has_stop(&page), "{page}");
    let load = format!(
        r#"<a class="btn primary" id="bench-go-to" href="/agents/{}">Load it again</a>"#,
        o.karl
    );
    let (_, foot) = again(&o, &before, &o.bea_session).await;
    for drawn in [&page, &foot] {
        assert!(drawn.contains("The agent is not running."), "{drawn}");
        assert!(
            drawn.contains(&load) && !drawn.contains(">Send<"),
            "{drawn}"
        );
        assert!(!has_stop(drawn), "{drawn}");
    }
    // Made on the Workbench, it leads an admin to the Load step.
    let s = o.rig.store().clone();
    let granted = crate::host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let setup = crate::workbench_build_tests::built(&o).await;
    let made = format!(r#"href="/workbench/make/{setup}?step=load">Load it again</a>"#);
    let theirs = talk(&o, &o.ada_session).await;
    assert!(theirs.contains(&made), "{theirs}");
    assert!(talk(&o, &o.bea_session).await.contains(&load));
}

/// **Talk opens on the past for every person with a grant** (Spec 6.6): an
/// observer, whose roles carry no `turn`, reads the agent's past turns
/// across its runs, a line where each began, and finds Send held with its
/// reason; the Agents list and the agent's page link it. A person without a
/// grant is answered 404 at the page, the foot, the turn, the stop and the force, as
/// for an unknown agent. An agent whose trace was never caught says so. Each
/// turn that ended leads to its place on the Analysis tab.
///
/// Perturbation (measured 2026-12-28): read the past only where `turn` is
/// carried, and the observer's page holds none.
#[tokio::test]
async fn talk_opens_on_the_past_for_every_person_with_a_grant() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = crate::host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = talk(&o, &cara_session).await;
    assert!(
        page.contains("has not sent Weaver Web a trace yet"),
        "{page}"
    );

    let store = &o.rig.trace_store();
    crate::past_talk_tests::two_runs(&s, store, &o.karl).await;
    let page = talk(&o, &cara_session).await;
    let order = [
        "A new conversation began",
        "what was asked first",
        "what was answered first",
        "A new conversation began",
        "what was asked last",
        "what was answered last",
        r#"id="chat-log""#,
    ];
    let mut at = 0;
    for words in order {
        let next = page[at..].find(words);
        at += next.unwrap_or_else(|| panic!("{words:?}: {page}")) + words.len();
    }
    let looks = format!(
        r#"<a href="/workbench/analysis/{}?run=r-last&turn=t">Look at this turn</a>"#,
        o.karl
    );
    assert!(decoded(&page).contains(&looks), "{page}");
    // What the agent does with earlier turns is said of a loop Weaver Web
    // knows, and of no other.
    let chat = &crate::template_library::TEMPLATES[0];
    assert!(!page.contains(chat.remembers), "{page}");
    let ran = |sha256: String| {
        sqlx::query("UPDATE agent SET loop_ran = $1, loop_ran_at = now() WHERE agent_id = $2")
            .bind(sha256)
            .bind(&o.karl)
            .execute(&s.pool)
    };
    ran(chat.loop_sha256.to_owned()).await.unwrap();
    crate::prepare_move_tests::laid(&o, crate::store::schema::TEMPLATE_1_V2_VERSION).await;
    let page = talk(&o, &cara_session).await;
    assert!(
        !page.contains(chat.remembers),
        "over another schema: {page}"
    );
    crate::prepare_move_tests::laid(&o, chat.version_id).await;
    let page = talk(&o, &cara_session).await;
    assert!(page.contains(chat.remembers), "{page}");
    ran("ab".repeat(32)).await.unwrap();
    let page = talk(&o, &cara_session).await;
    assert!(!page.contains(chat.remembers), "{page}");
    assert!(page.contains("whose roles carry turn"), "{page}");
    let link = format!(r#"href="/workbench/talk/{}""#, o.karl);
    for uri in ["/agents".to_owned(), format!("/agents/{}", o.karl)] {
        let page = drawn(&o.rig.app, &uri, &cara_session).await;
        assert!(page.contains(&link), "{uri}: {page}");
    }

    let (_, dora) = signed_in(&o.rig.app, &s, &mut authenticator(), "dora").await;
    for (method, to) in [
        ("GET", ""),
        ("GET", "/now"),
        ("GET", "/turn?run=r-last&turn=t"),
        ("GET", "/stop?run=r-last&turn=t"),
        ("POST", "/turn"),
        ("POST", "/stop"),
        ("POST", "/force"),
    ] {
        let uri = format!("/workbench/talk/{}{to}", o.karl);
        let fields = (method == "POST").then(|| form(&[("text", "hello")]));
        let (status, _, body) = send_as(&o.rig.app, method, &uri, fields, &dora).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
        assert!(!body.contains("what was asked"), "{body}");
    }
}

/// **A loop that failed and one that did not start are said with what to
/// do** (Spec 6.6), in the words of `weaver-gate-world-contract` section 3:
/// after the first the agent still runs, and after the second it needs a
/// loop that works. A fault that names no turn moves nothing on the page,
/// and any other reason is said as the agent spells it.
///
/// Perturbation (measured 2026-12-28): draw each close by its kind and its
/// reason alone, and neither says what to do.
#[tokio::test]
async fn a_loop_that_failed_or_did_not_start_is_said_with_what_to_do() {
    let Some(o) = operated(&["show", "stop"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let faulted = |seq, case: &str| {
        let fault = json!({"case": case, "account": {"reason": "a break"}});
        landed_in(&o, "run-1", seq, None, "fault", fault);
    };
    landed(&o, 1, "t-1", "turn.started", json!({"request": "before"}));
    landed(&o, 2, "t-1", "turn.closed", json!({"close": "clean"}));
    faulted(3, "loop_broken");
    faulted(4, "loop_not_started");
    let page = talk(&o, &o.bea_session).await;
    assert!(!has_stop(&page), "a fault is no turn: {page}");
    assert!(page.contains(">Send</button>"), "{page}");

    for (kind, reason, words) in [
        (
            "stopped",
            "the agent's loop failed",
            "The agent's loop stopped. You can send the message again: the agent starts its loop afresh.",
        ),
        (
            "refused",
            "the agent's loop did not start",
            "The agent did not read this message: its loop did not start. Send it again to try once more. If the loop still does not start, unload the agent, install a loop that works, and load it again.",
        ),
        (
            "stopped",
            "the agent's loop refused the turn",
            "The agent's loop refused this turn.",
        ),
        (
            "stopped",
            "the agent's loop reached its limit of 8 decodes in one turn",
            "The agent's loop reached its limit of 8 model calls in one turn. Ask for less at once, or install the loop again with a higher limit.",
        ),
        (
            "stopped",
            "the agent's loop reached its limit of 1 decode in one turn",
            "The agent's loop reached its limit of 1 model call in one turn.",
        ),
        (
            "stopped",
            "a reason of a later agent",
            "Stopped: a reason of a later agent.",
        ),
        (
            "stopped",
            "the agent is unloading",
            "The agent was unloaded before this turn ended.",
        ),
        (
            "stopped",
            "the operator stopped the turn",
            "Stopped by a person.",
        ),
        (
            "refused",
            "no model is resident",
            "The agent refused the message: no model is resident.",
        ),
    ] {
        let placed = posted(&o, "turn", form(&[("text", SAID)]));
        let (turn, _) = take_turn(&mut gate).await;
        gate.send(FromClient::Turn {
            id: turn,
            close: Some(close(kind, None, Some(reason), None)),
            error: None,
        })
        .await;
        let (_, _, body) = placed.await.unwrap();
        assert!(decoded(&body).contains(words), "{reason}: {body}");
    }
}

/// **The strip and the panel follow the agent** (Spec 6.6): on a page
/// already open, Load reads no longer done once the agent went down and done
/// again once it is back, or its gate-con is, drawn once each time. A person who is no admin has
/// no strip, and their panel follows alone.
///
/// Perturbations (each measured 2026-12-28): send the foot alone, and the open
/// page goes on saying that the agent is loaded; read the agent's state and
/// not its gate-con's, and the strip stays where gate-con went.
#[tokio::test]
async fn the_strip_and_the_panel_follow_an_agent_that_goes_down() {
    let Some(o) = crate::workbench_load_tests::made_to_load().await else {
        return;
    };
    // Load is done once the agent is loaded and gate-con is connected.
    let gate = dial_gate(&o).await;
    state_is(&o, "idle").await;
    let strip = r#"id="bench-strip" aria-label="Steps" hx-swap-oob="true""#;
    let panel = r#"id="bench-facts" hx-swap-oob="true""#;
    for (session, admin) in [(&o.ada_session, true), (&o.bea_session, false)] {
        let page = talk(&o, session).await;
        assert_eq!(page.contains("<small>loaded</small>"), admin, "{page}");
        assert!(page.contains("<dd>loaded</dd>"), "{page}");
        assert!(!page.contains(strip) && !page.contains(panel), "{page}");

        state_is(&o, "unloaded").await;
        let (_, down) = again(&o, &page, session).await;
        assert_eq!(down.contains(strip), admin, "{down}");
        assert!(down.contains(panel), "{down}");
        assert!(!down.contains("<small>loaded</small>"), "{down}");
        assert!(!down.contains("<dd>loaded</dd>"), "{down}");
        let (status, body) = again(&o, &down, session).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "drawn once: {body}");

        // A turn's own state is no reason to draw them again.
        state_is(&o, "active").await;
        let (_, back) = again(&o, &down, session).await;
        assert_eq!(back.contains("<small>loaded</small>"), admin, "{back}");
        assert!(back.contains("<dd>loaded</dd>"), "{back}");
        // What a forced unload said is over with it.
        let over = r#"<div id="talk-forced" hx-swap-oob="innerHTML"></div>"#;
        assert!(back.contains(over) && !down.contains(over), "{back}");
        state_is(&o, "idle").await;
        let (status, body) = again(&o, &back, session).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }

    // **Load is done with gate-con connected alone**, so the strip follows
    // that too.
    let page = talk(&o, &o.ada_session).await;
    let id: crate::store::AgentId = o.karl.parse().unwrap();
    let store = o.rig.store();
    drop(gate);
    for _ in 0..200 {
        if !store.agent(&id).await.unwrap().unwrap().gate.connected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let (_, gone) = again(&o, &page, &o.ada_session).await;
    assert!(gone.contains(strip), "{gone}");
    assert!(!gone.contains("<small>loaded</small>"), "{gone}");
    let _gate = dial_gate(&o).await;
    let (_, back) = again(&o, &gone, &o.ada_session).await;
    assert!(back.contains("<small>loaded</small>"), "{back}");
}

/// **An agent whose state stopped is said to have lost its memory until its
/// next load** (Spec 6.6): on an open page, drawn once, with the forced
/// unload where the person may ask it, in words of its own once it is
/// unloaded, and no more once its next run begins.
///
/// Perturbations (each measured 2026-12-28): leave the foot's read without
/// it, and an open page never says so; read any run of the agent's, and the
/// next load does not clear it; offer the forced unload to everybody, and a
/// person who may not ask it finds the button; go by the catalog alone, and
/// an agent just loaded is said to have lost its memory.
#[tokio::test]
async fn a_lost_memory_is_said_until_the_next_load() {
    let ceiling = ["show", "force-unload"];
    let Some(mut o) = operated_with(&ceiling, Duration::from_secs(4)).await else {
        return;
    };
    let s = o.rig.store().clone();
    sqlx::query("UPDATE role SET verbs = '{show,turn}' WHERE name = 'observer'")
        .execute(&s.pool)
        .await
        .unwrap();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = crate::host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let _gate = dial_gate(&o).await;
    state_is(&o, "idle").await;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place) \
         VALUES ('tf-00000000000000f1', $1, '00000000000000f1', 1)",
    )
    .bind(&o.karl)
    .execute(&s.pool)
    .await
    .unwrap();
    let begins = async |run_n: i64| {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n) \
             VALUES ('tf-00000000000000f1', $1, repeat('0', 64), $1 + 6)",
        )
        .bind(run_n)
        .execute(&s.pool)
        .await
        .unwrap();
    };
    begins(2).await;

    const SAYS: &str = "The agent no longer remembers this talk.";
    const FORCE: &str = r#"value="force-unload""#;
    let page = talk(&o, &o.bea_session).await;
    assert!(page.contains(r#"id="talk-lost""#), "{page}");
    assert!(!page.contains("memory lost"), "{page}");

    sqlx::query("UPDATE trace.run SET state_lost = 5 WHERE run_n = 2")
        .execute(&s.pool)
        .await
        .unwrap();
    let (_, said) = again(&o, &page, &o.bea_session).await;
    assert!(said.contains(SAYS) && said.contains(FORCE), "{said}");
    let (status, body) = again(&o, &said, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "drawn once: {body}");
    let page = talk(&o, &o.bea_session).await;
    assert!(page.contains(SAYS) && page.contains(FORCE), "{page}");
    let page = talk(&o, &cara_session).await;
    assert!(page.contains(SAYS) && !page.contains(FORCE), "{page}");
    assert!(
        page.contains("a person who may unload it by force"),
        "{page}"
    );

    // Where nobody can ask it from here, no person is told to.
    let held = "UPDATE agent SET admin_ceiling = $1";
    let lifts = async |verbs: &[&str]| {
        sqlx::query(held)
            .bind(verbs)
            .execute(&s.pool)
            .await
            .unwrap();
    };
    lifts(&["show"]).await;
    let page = talk(&o, &o.bea_session).await;
    assert!(page.contains("on the appliance itself"), "{page}");
    assert!(!page.contains(FORCE), "{page}");
    lifts(&ceiling).await;

    // The button asks the person's own `force-unload`.
    let pressed = posted(&o, "force", String::new());
    let (_, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "force-unload");
    let _ = outlasts(pressed, &mut [&mut o.admin_con]).await;

    state_is(&o, "unloaded").await;
    let (_, down) = again(&o, &said, &o.bea_session).await;
    assert!(down.contains("before it was unloaded"), "{down}");
    assert!(!down.contains(FORCE), "{down}");

    // **The agent reads loaded before the catalog names its new run**: the
    // window's run says that the loss is over.
    state_is(&o, "idle").await;
    sqlx::query("UPDATE trace.run SET run_id = 'run-1' WHERE run_n = 2")
        .execute(&s.pool)
        .await
        .unwrap();
    landed_in(&o, "run-1", 1, None, "load", json!({}));
    let page = talk(&o, &o.bea_session).await;
    assert!(page.contains(SAYS), "{page}");
    // What feeds a recorded run again has lost nothing while it stands, and
    // leaves the agent as it was.
    for (n, run) in [(2, "run-1-replay"), (3, "run-1-play-on")] {
        landed_in(&o, run, n, None, "load", json!({}));
        let page = talk(&o, &o.bea_session).await;
        assert!(!page.contains("memory lost"), "{run}: {page}");
        state_is(&o, "unloaded").await;
        let page = talk(&o, &o.bea_session).await;
        assert!(page.contains("before it was unloaded"), "{run}: {page}");
        state_is(&o, "idle").await;
    }
    landed_in(&o, "run-2", 4, None, "load", json!({}));
    let page = talk(&o, &o.bea_session).await;
    assert!(!page.contains("memory lost"), "{page}");
    begins(9).await;
    let (_, back) = again(&o, &down, &o.bea_session).await;
    assert!(back.contains(r#"id="talk-lost""#), "{back}");
    assert!(!back.contains("memory lost"), "{back}");
    let page = talk(&o, &o.bea_session).await;
    assert!(!page.contains("memory lost"), "{page}");
}

/// **The loop's own text keeps its lines and its spaces, in one width**
/// (Spec 6.6): where it is just answered, though the trace's close comes
/// after the gate's, its start too, and where the turn is read again. A decode's text is
/// drawn as the model's.
///
/// Perturbations (each measured 2026-12-29): wait for no close, and the
/// answer is drawn as a decode's; draw every reply alike, and neither is;
/// wait only for a turn that the window holds, and one whose start is late
/// is drawn as a decode's.
#[tokio::test]
async fn the_loops_own_text_keeps_its_columns() {
    const FOUND: &str = "Conversations 2 to 3 of 3, the newest first.\n No.  Date        Exchanges  Subject\n   3  2026-12-28         40  The code for the locker\nTo read one: /find conversation 3";
    let Some(o) = operated_with(&["show", "stop"], Duration::from_secs(8)).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let digest = crate::link::admin_service::sha256_hex(FOUND.as_bytes());
    let words = json!({"reply": {"text_sha256": digest}, "reply_text": FOUND});
    let replies = [
        (words.clone(), true),
        (json!({"reply": {"decode": 1}}), false),
        (words, true),
    ];
    for (i, (mut closes, own)) in replies.into_iter().enumerate() {
        let (turn, seq) = (format!("t-{i}"), 10 * i as u64);
        let placed = posted(&o, "turn", form(&[("text", "/find conversations")]));
        let (id, _) = take_turn(&mut gate).await;
        let asked = json!({"request": "/find conversations"});
        let late = i == 2;
        if !late {
            landed(&o, seq + 1, &turn, "turn.started", asked.clone());
        }
        let page = talk(&o, &o.bea_session).await;
        if !own {
            landed(&o, seq + 2, &turn, "message.assistant", text(FOUND));
            let ask = json!({"ask": "decode", "tag": 1, "value": {"decode": 1}});
            landed(&o, seq + 3, &turn, "loop.ask", ask);
        }
        let mut answers = close("answered", Some(FOUND), None, None);
        (answers.run, answers.turn) = (Some("run-1".into()), Some(turn.clone()));
        gate.send(FromClient::Turn {
            id,
            close: Some(answers),
            error: None,
        })
        .await;
        // The trace's close is late, and the answer waits for it.
        tokio::time::sleep(Duration::from_millis(200)).await;
        if late {
            landed(&o, seq + 1, &turn, "turn.started", asked);
        }
        closes["close"] = json!("clean");
        landed(&o, seq + 4, &turn, "turn.closed", closes);
        let (status, _, body) = placed.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        let drawn = match own {
            true => format!(r#"<p class="talk-said own">{FOUND}</p>"#),
            false => format!(r#"<p class="talk-said">{FOUND}</p>"#),
        };
        assert!(body.contains(&drawn), "{body}");
        // A page that drew the turn unanswered reads it as the past does.
        if !late {
            let (_, _, read) = read_at(&o, &asks(&page, "turn")[0]).await;
            assert!(read.contains(&drawn), "{read}");
        }
    }
}

/// **What a turn changed in the agent's tables stands under its answer**
/// (Spec 6.6): the row's old and new, as text and never as markup, as the
/// turn is answered and where it is read again. A refused change is never
/// drawn as made, a stopped turn keeps what it did, and an answer whose trace
/// comes later than the page waits is read again with its rows. Four are
/// folded under their count, and past twenty the page says how many more
/// stand in the trace.
///
/// Perturbations (each measured 2026-12-29): read no rows for the answer,
/// and it has none; none for the stopped one, and it has none; draw every
/// fold open, and the four are; draw a refused change's text as what stood
/// after; let no turn whose answer came whole ask, and the late one's rows
/// are never read.
#[tokio::test]
async fn a_changed_row_is_drawn_under_the_answer_with_its_old_and_its_new() {
    let Some(o) = operated_with(&["show", "stop"], Duration::from_secs(8)).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let landed_value = json!({"landed": true});
    let refused = json!({"refused": "landing-refused"});
    let cases = [
        (1_u64, &landed_value, "answered", false),
        (4, &landed_value, "answered", false),
        (21, &landed_value, "answered", false),
        (1, &refused, "answered", false),
        (1, &landed_value, "stopped", false),
        (1, &landed_value, "ended", false),
        (1, &landed_value, "answered", true),
    ];
    for (i, (rows, value, kind, late)) in cases.into_iter().enumerate() {
        let (turn, base) = (format!("t-{i}"), 100 * i as u64);
        let placed = posted(&o, "turn", form(&[("text", "/change note 7")]));
        let (id, _) = take_turn(&mut gate).await;
        let asked = json!({"request": "/change note 7"});
        landed(&o, base + 1, &turn, "turn.started", asked);
        let page = talk(&o, &o.bea_session).await;
        let changes = || {
            for n in 0..rows {
                let seq = base + 2 + 2 * n;
                let row = json!({"table": "notes", "write": "change_note", "origin": "loop",
                    "values": {"id": 7, "note": "In <b>the</b> drawer.", "at": "2026-12-29"},
                    "before": {"id": 7, "note": "Under the mat.", "at": "2026-12-28"}});
                landed(&o, seq, &turn, "state.change", row);
                let ask = json!({"ask": "change_state", "value": value,
                    "written": {"run": "run-1", "sequence": seq}});
                landed(&o, seq + 1, &turn, "loop.ask", ask);
            }
            let closes = json!({"close": "clean", "reply": null});
            landed(&o, base + 99, &turn, "turn.closed", closes);
        };
        if !late {
            changes();
        }
        let mut answers = close(kind, Some("Changed."), None, None);
        (answers.run, answers.turn) = (Some("run-1".into()), Some(turn.clone()));
        let close = Some(answers);
        let error = None;
        gate.send(FromClient::Turn { id, close, error }).await;
        let (status, _, mut body) = placed.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        if late {
            assert!(body.contains("Changed.") && !body.contains("talk-rows"));
            changes();
            body = read_at(&o, &asks(&body, "turn")[0]).await.2;
        } else {
            assert!(!body.contains("In <b>the</b>"), "{body}");
        }
        let (_, _, read) = read_at(&o, &asks(&page, "turn")[0]).await;
        let (said, after) = match *value == refused {
            true => ("It was refused, and nothing changed.", "Asked"),
            false => ("Changed a row of notes.", "After"),
        };
        for drawn in [body, read] {
            let drawn = decoded(&drawn);
            let open = r#"<details class="talk-rows" open>"#;
            assert_eq!(drawn.contains(open), rows == 1, "{kind} {late} {drawn}");
            let count = format!("in its tables: {rows}<");
            assert!(drawn.contains(&count), "{drawn}");
            assert_eq!(drawn.matches(said).count() as u64, rows.min(20));
            let old = "<b>Before</b> <span>Under the mat.</span>";
            let new = format!("<b>{after}</b> <span>In <b>the</b> drawer.</span>");
            assert!(drawn.contains(old) && drawn.contains(&new), "{drawn}");
            assert!(!drawn.contains("2026-12-28<"), "{drawn}");
            let more = drawn.contains("And 1 more, in the trace.");
            assert_eq!(more, rows == 21, "{drawn}");
        }
    }
}

/// **An answer too long to send is whole on Talk, and the page says so**
/// (Spec 6.6), at once where the trace came first and in its own place where
/// the gate's close did. Where no whole answer is drawn, and for any other
/// reason, the turn is said as stopped.
///
/// Perturbations: say it whatever the trace holds, and the first draw of the
/// late turn says that a missing answer is whole; leave `long` out of the
/// address, and the late answer comes with no word of it; take any reason for
/// this one, and a turn that a person stopped is called whole; take a part of
/// an answer for the whole, and it is called whole; draw the place only where
/// an answer stands, and a close whose answer the trace does not tell is said
/// by nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_too_long_to_send_is_said_to_be_whole_where_it_is() {
    const WHOLE: &str = "The answer is whole here. It was too long to send to the one who asked.";
    const STOPPED: &str = "Stopped: the answer is too long to send in one message.";
    let Some(o) = operated(&["show", "stop"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let long = format!("BEGIN{}FINISH", "x".repeat(49_500));
    let lines = |t: &str, seq: u64, reply: Value| {
        landed(&o, seq, t, "turn.started", json!({"request": SAID}));
        if reply.get("decode").is_some() {
            landed(&o, seq + 1, t, "message.assistant", text(&long));
            let ask = json!({"ask": "decode", "value": {"decode": 1}});
            landed(&o, seq + 2, t, "loop.ask", ask);
        }
        let closed = json!({"close": "clean", "reply": reply});
        landed(&o, seq + 3, t, "turn.closed", closed);
    };
    const LONG: &str = "the answer is too long to send in one message";
    const BY_HAND: &str = "the operator stopped the turn";
    let decoded_reply = json!({"decode": 1});
    let own_reply = json!({"text_sha256": "ab".repeat(32)});
    // The trace does not tell which text was the answer.
    let untold = json!({"decode": 2});
    for (t, seq, reply, late, why, whole) in [
        ("t-1", 1, &decoded_reply, false, LONG, true),
        ("t-2", 11, &decoded_reply, true, LONG, true),
        ("t-3", 21, &own_reply, false, LONG, false),
        ("t-4", 31, &own_reply, true, LONG, false),
        ("t-5", 41, &decoded_reply, false, BY_HAND, false),
        ("t-6", 51, &untold, false, LONG, false),
    ] {
        let placed = posted(&o, "turn", form(&[("text", SAID)]));
        let (id, _) = take_turn(&mut gate).await;
        if !late {
            lines(t, seq, reply.clone());
        }
        let close = close("stopped", None, Some(why), None);
        gate_closes(&mut gate, id, ("run-1", t), close).await;
        let (_, _, body) = placed.await.unwrap();
        let mut drawn = decoded(&body);
        if late {
            assert!(
                drawn.contains(STOPPED) && !drawn.contains(WHOLE),
                "{t}: {drawn}"
            );
            lines(t, seq, reply.clone());
            let uris = asks(&body, "turn");
            assert_eq!(uris.len(), 1, "{t}: {drawn}");
            drawn = decoded(&read_at(&o, &uris[0]).await.2);
        }
        assert_eq!(drawn.contains(WHOLE), whole, "{t}");
        assert_eq!(drawn.contains(STOPPED), !whole && t != "t-5", "{t}");
        assert_eq!(drawn.contains("Stopped by a person."), t == "t-5", "{t}");
        if whole {
            let at = |words: &str| drawn.find(words).expect("on the page");
            assert!(at("FINISH</p>") < at(WHOLE), "{t}: under the answer");
        }
    }

    // **A part of the answer is no whole one**: its close is not read yet.
    let placed = posted(&o, "turn", form(&[("text", SAID)]));
    let (id, _) = take_turn(&mut gate).await;
    landed(&o, 61, "t-7", "turn.started", json!({"request": SAID}));
    landed(&o, 62, "t-7", "message.assistant", text("the first part"));
    let close = close("stopped", None, Some(LONG), None);
    gate_closes(&mut gate, id, ("run-1", "t-7"), close).await;
    let drawn = decoded(&placed.await.unwrap().2);
    assert!(drawn.contains("the first part"), "{drawn}");
    assert!(drawn.contains(STOPPED) && !drawn.contains(WHOLE), "{drawn}");
}

/// The run that a page's form sends along.
fn run_of(page: &str) -> &str {
    let of = page.split_once(r#"id="talk-run" name="run" value=""#);
    let of = of.unwrap_or_else(|| panic!("no run: {page}")).1;
    of.split('"').next().unwrap()
}

/// The agent says which run is loaded, asked by the server.
async fn loaded(o: &mut Operated, run: &str, replay: Value) {
    let (listener, agent) = (o.rig.listener.clone(), o.karl.parse().unwrap());
    let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
    shows_as(o, run, replay).await;
    assert!(heard.await.unwrap().is_ok());
}

/// No turn left the server so far.
async fn no_turn_left(gate: &mut Connector) {
    let (frames, _) = gate.frames_within(Duration::from_millis(200)).await;
    let turn = |frame: &ToClient| matches!(frame, ToClient::Turn { .. });
    assert!(!frames.iter().any(turn));
}

/// **A message goes into the talk that its page showed and into no other.**
/// Where the agent was loaded again, a fork stands, or nobody knows the run that
/// is loaded, it is not sent, and the page is told so. Sent again, it goes into
/// the talk that the answer named.
///
/// Perturbations: send it whatever the page showed; judge it before its record
/// alone; say a load of a fork; send it where the run is not known; or leave
/// the page the run that it had.
#[tokio::test]
async fn a_message_goes_into_the_talk_that_its_page_showed() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let mut gate = dial_gate(&o).await;
    let page = talk(&o, &o.bea_session).await;
    assert_eq!(run_of(&page), "", "it is not known yet");
    loaded(&mut o, "run-1", Value::Null).await;
    let page = talk(&o, &o.bea_session).await;
    assert_eq!(run_of(&page), "run-1");
    let cycle = format!("/agents/{}/cycle", o.karl);
    let cycle = decoded(&drawn(&o.rig.app, &cycle, &o.bea_session).await);
    assert_eq!(run_of(&cycle), "run-1");
    let of = |run: &str| form(&[("text", SAID), ("run", run)]);

    let mut placed = posted(&o, "turn", of("run-1"));
    take_turn(&mut gate).await;

    // One that is under way as the agent is loaded again does not go either.
    let (reached, release) = o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let late = posted(&o, "turn", of("run-1"));
    reached.notified().await;
    loaded(&mut o, "run-1-again", Value::Null).await;
    release.notify_one();
    let (status, _, body) = late.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    no_turn_left(&mut gate).await;

    let source = json!({"session": "s", "run": "run-1", "through": 1});
    let certified = json!({"session": "s", "source": source, "turns": 1, "done": 1,
        "outcome": {"kind": "certified"}});
    for (run, replay, said) in [
        (
            "run-2",
            Value::Null,
            "The agent was loaded again since you opened this page",
        ),
        (
            "run-2-play-on",
            certified.clone(),
            "A fork stands on this agent now",
        ),
    ] {
        loaded(&mut o, run, replay).await;
        let (status, _, body) = posted(&o, "turn", of("run-1")).await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_fragment(&body);
        assert!(
            body.contains(said) && body.contains("Send it again"),
            "{body}"
        );
        assert!(
            body.contains(r#"hx-swap-oob="true""#) && !body.contains(SAID),
            "{body}"
        );
        no_turn_left(&mut gate).await;
        // The agent's own route judges it too, and says so in words.
        let to = format!("/agents/{}/turn", o.karl);
        let bare = send_as(&o.rig.app, "POST", &to, Some(of("run-1")), &o.bea_session);
        let (status, _, bare) = bare.await;
        assert_eq!(status, StatusCode::CONFLICT, "{bare}");
        assert!(bare.contains(said) && !bare.contains('<'), "{bare}");
        no_turn_left(&mut gate).await;
        assert_eq!(run_of(&body), run);
        placed.abort();
        placed = posted(&o, "turn", of(run_of(&body)));
        take_turn(&mut gate).await;
    }
    placed.abort();
    // One that is only fed again takes no message, and leads to none.
    let source = json!({"session": "s", "run": "run-1", "through": 1});
    let fed = json!({"session": "s", "source": source, "turns": 1, "done": 0});
    loaded(&mut o, "run-1-replay", fed).await;
    let (status, _, body) = posted(&o, "turn", of("run-1")).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("so it takes no message."), "{body}");
    assert!(!body.contains("talk-run"), "{body}");
    no_turn_left(&mut gate).await;
    loaded(&mut o, "run-2-play-on", certified).await;
    let failed = records(&o).await;
    let failed = failed
        .iter()
        .filter(|r| r.outcome.as_deref() == Some("failed"));
    assert_eq!(failed.count(), 6, "each has its record");

    // The appliance's line goes, and with it the name of what is loaded.
    o.admin_con.shut().await;
    let agent = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while o.rig.listener.run_loaded(&agent).is_some() {
        assert!(tokio::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let (status, _, body) = posted(&o, "turn", of("run-2-play-on")).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("is not known at this moment"), "{body}");
    assert!(!body.contains("talk-run"), "the form keeps its own: {body}");
    no_turn_left(&mut gate).await;
    // A page that knows none either sends as before.
    assert_eq!(run_of(&talk(&o, &o.bea_session).await), "");
    let last = posted(&o, "turn", of(""));
    take_turn(&mut gate).await;
    last.abort();
}

/// **A message says who typed it, in which talk and for which run**, to a
/// gate-con that takes the names and to no other (Spec 8). Where the page knew
/// no run, the message names its person alone. Where the agent's own gate gives
/// one back, since another run serves, it is told as one that this server did
/// not send, and its words stay in the box; any other refusal is as before.
///
/// Perturbations: send the names to every gate-con; leave one of the three
/// out; name a talk by the run's letters as they are; or show what the gate gave
/// back as any refusal.
#[tokio::test]
async fn a_message_names_its_person_its_talk_and_its_run() {
    const RUN: &str = "2026-12-31T12:00:00.000Z-karl-0000000000000001";
    const TALK: &str = "2026-12-31T12.00.00.000Z-karl-0000000000000001";
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    state_is(&o, "idle").await;
    let of = |run: &str| form(&[("text", SAID), ("run", run)]);
    let mut gate = dial_gate(&o).await;
    loaded(&mut o, RUN, Value::Null).await;
    let placed = posted(&o, "turn", of(RUN));
    assert_eq!(take_names(&mut gate).await.1, [None, None, None]);
    placed.abort();
    gate.shut().await;

    let mut gate = dial_gate_naming(&o).await;
    let mine = Some(o.bea.clone());
    let placed = posted(&o, "turn", of(""));
    assert_eq!(take_names(&mut gate).await.1, [mine.clone(), None, None]);
    placed.abort();
    let named = [mine, Some(TALK.to_owned()), Some(RUN.to_owned())];
    let gives = async |gate: &mut Connector, why: &str| {
        let placed = posted(&o, "turn", of(RUN));
        let (id, names) = take_names(gate).await;
        assert_eq!(names, named);
        let close = close("refused", None, Some(why), None);
        gate_closes(gate, id, (RUN, "t-1"), close).await;
        placed.await.unwrap()
    };
    let (status, _, body) = gives(&mut gate, "the context is full").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("the context is full"), "{body}");
    // The first gate went with a turn on its way, which raised two of its own.
    // A second refusal would raise this one's count, and add none beside it.
    let refused = |alerts: &[crate::store::alerts::Alert]| -> Vec<(String, i32)> {
        let failed = alerts.iter().filter(|a| a.kind == "failed");
        failed.map(|a| (a.detail.clone(), a.occurrences)).collect()
    };
    let once = vec![("the context is full".to_owned(), 1)];
    let raised = |alerts: &[_]| refused(alerts) == once;
    crate::alerts_tests::wait_alerts(&o.rig, &o.karl, "the refusal's alert", raised).await;
    let (status, _, body) = gives(&mut gate, "the line is meant for another run").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("is not known at this moment"), "{body}");
    assert!(!body.contains("talk-run"), "the form keeps its own: {body}");

    // Heard of by then, the run that serves is the page's next one.
    let placed = posted(&o, "turn", of(RUN));
    let (id, _) = take_names(&mut gate).await;
    loaded(&mut o, "run-2", Value::Null).await;
    let why = Some("the line is meant for another run");
    let close = close("refused", None, why, None);
    gate_closes(&mut gate, id, (RUN, "t-1"), close).await;
    let (status, _, body) = placed.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("The agent was loaded again"), "{body}");
    assert_eq!(run_of(&body), "run-2");
    let raised = crate::alerts_tests::alerts(&o.rig, &o.karl).await;
    assert_eq!(refused(&raised), once, "its page was told, and nobody else");
}
