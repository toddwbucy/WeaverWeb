//! conforms: web-a-talk-plays-on-only-once-it-is-fed-whole
//!
//! **A talk played on from an earlier turn** (Spec 6.8 and 7.16), over the real
//! listener and the analysis program itself, to connectors whose frames each
//! test writes. No test reaches an agent.

use std::time::Duration;

use axum::http::StatusCode;
use base64::Engine as _;
use serde_json::{Value, json};

use crate::adapters::gate::GateClose;
use crate::admin_tests::{form, send_as, signed_in};
use crate::agents_tests::Connector;
use crate::analysis_plan_tests::{THIRD, replayable};
use crate::analysis_press_tests::{answered, form_of};
use crate::analysis_tab_tests::{chained, holds, lacks, laid, page, talk_laid, turn, words};
use crate::analysis_tests::installed;
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{
    FromClient, Position, Principal, ToClient, TurnFault, VerbFault, capability,
};
use crate::link::keeping::Said;
use crate::link::listener::{AskPoint, Listener};
use crate::link::prompt_box::SavePoints;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::play_mark::lift;
use crate::replay_ask::Named;
use crate::replay_ask_tests::{next, says};
use crate::replay_page_tests::get;
use crate::store::AgentId;
use crate::store::play_mark::MarkRow;
use crate::surfaces::holds_talk;
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, answer, dial_gate, operated_saying, records, take_turn};

const LINES: [&str; 4] = ["show", "replay", "unload", "load"];
const NEW: &str = "And the basil, please?";

/// The talk whose run opened on a save point and lost nothing.
fn over_a_save_point() -> String {
    let point = "ab".repeat(32);
    let of = format!(
        r#""payload":{{"lineage":{{"save_point":"{point}","run":"r-before","sequence":9,"parent":"garden"}},"tee":{{"all_kinds":true,"keys":[]}},"#
    );
    let plain = replayable(THIRD);
    let events = plain.lines().filter_map(|line| {
        let event = line.split_once(r#""event":"#)?.1.strip_suffix('}')?;
        Some(match event.contains(r#""kind":"load""#) {
            true => event.replacen(r#""payload":{"#, &of, 1),
            false => event.to_owned(),
        })
    });
    let events: Vec<String> = events.collect();
    let events: Vec<&str> = events.iter().map(String::as_str).collect();
    chained(THIRD, &events, true)
}

/// The rig with that talk, its admin-con stating `states`.
async fn talked(test: &str, trace: &str, states: &[&str]) -> Option<Operated> {
    installed(test)?;
    let o = operated_saying(&LINES, states).await?;
    talk_laid(&o).await;
    laid(&o, 3, THIRD, trace, "").await;
    Some(o)
}

const BOTH: [&str; 2] = [capability::REPLAY, capability::PLAY_ON];

fn uri(o: &Operated) -> String {
    let of = turn(THIRD, "t-1");
    format!("/workbench/analysis/{}/replay{of}&on=yes", o.karl)
}

async fn shown(o: &Operated, session: &str) -> String {
    let (status, page) = get(o, &uri(o), session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

/// The page once it holds `said`, within ten seconds.
async fn until(o: &Operated, said: &str) -> String {
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let page = shown(o, &o.bea_session).await;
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

/// The words of the message's box.
fn boxed(page: &str) -> Option<String> {
    let rest = page.split_once("<textarea name=\"words\"")?.1;
    let rest = rest.split_once(">\n")?.1;
    Some(crate::page_words::decoded(
        rest.split("</textarea>").next()?,
    ))
}

async fn press(o: &Operated, session: &str, words: &str, unloads: bool) -> (StatusCode, String) {
    let mut fields = vec![
        ("run", THIRD),
        ("turn", "t-1"),
        ("on", "yes"),
        ("act", "replay"),
        ("words", words),
    ];
    fields.extend(unloads.then_some(("unloads", "yes")));
    let to = format!("/workbench/analysis/{}/replay", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "POST", &to, Some(form(&fields)), session).await;
    (status, page)
}

/// What the agent says of the talk's feeding.
fn stands(done: u64, outcome: Value) -> Value {
    let source = json!({"session": "garden", "run": THIRD, "through": 1});
    json!({"session": "garden", "source": source, "turns": 1, "done": done, "outcome": outcome})
}

/// The agent's answer to the next `show`, under the run `run`.
pub(crate) async fn shows_as(o: &mut Operated, run: &str, replay: Value) {
    let ToClient::Verb { id, verb, .. } = next(o).await else {
        panic!("a show is due");
    };
    assert_eq!(verb, "show");
    let state = json!({"kind": "state", "state": "active", "load": {"run": run}, "replay": replay});
    says(o, id, Ok(answer("show", state, 0))).await;
}

/// The same, under the run that the talk plays on in.
async fn shows(o: &mut Operated, replay: Value) {
    shows_as(o, &format!("{THIRD}-play-on"), replay).await;
}

/// The turns that reached the gate within `ms`.
async fn turns_within(gate: &mut Connector, ms: u64) -> Vec<String> {
    let (frames, _) = gate.frames_within(Duration::from_millis(ms)).await;
    let texts = frames.into_iter().filter_map(|frame| match frame {
        ToClient::Turn { text, .. } => Some(text),
        _ => None,
    });
    texts.collect()
}

/// bea plays on with [`NEW`]: the agent is unloaded and asked with the whole of
/// what it is fed. The ask, its `go_on` and its bytes.
async fn pressed(o: &mut Operated) -> (u64, Value, Vec<u8>) {
    let (app, session) = (o.rig.app.clone(), o.bea_session.clone());
    let to = format!("/workbench/analysis/{}/replay", o.karl);
    let fields = [
        ("run", THIRD),
        ("turn", "t-1"),
        ("on", "yes"),
        ("act", "replay"),
        ("unloads", "yes"),
        ("words", NEW),
    ];
    let body = form(&fields);
    let press = tokio::spawn(async move { send_as(&app, "POST", &to, Some(body), &session).await });
    shows(o, Value::Null).await;
    let (status, _, said) = press.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let mut first = next(o).await;
    // Where the agent keeps save points, this one is marked first.
    if let ToClient::KeepSavePoints { id, mark, .. } = &first {
        let mark = mark.as_ref().expect("a mark is put");
        assert!(mark.owner.starts_with("tp-"), "{mark:?}");
        let marks = json!([mark]);
        let kept = json!({"kind": "save_points_kept", "keep": 10, "marks": marks});
        says(o, *id, Ok(answer("keep-save-points", kept, 0))).await;
        first = next(o).await;
    }
    match first {
        ToClient::Verb { id, verb, .. } if verb == "unload" => {
            says(o, id, Ok(answer("unload", json!({"kind": "left"}), 0))).await;
        }
        other => panic!("the unload is due: {other:?}"),
    }
    let (ask, go_on, bytes) = match next(o).await {
        ToClient::Replay {
            id, go_on, bytes, ..
        } => (id, go_on, bytes),
        other => panic!("a replay's ask is due: {other:?}"),
    };
    let mut fed = Vec::new();
    let mut n = 0;
    while (fed.len() as u64) < bytes {
        o.admin_con
            .send(FromClient::ReplayHeld { id: ask, n })
            .await;
        let ToClient::ReplayPart { bytes, .. } = next(o).await else {
            panic!("a part is due");
        };
        let engine = base64::engine::general_purpose::STANDARD;
        fed.extend(engine.decode(&bytes.0).unwrap());
        n += 1;
    }
    (ask, go_on, fed)
}

/// The same, and the agent takes it.
async fn taken(o: &mut Operated) -> (Value, Vec<u8>) {
    let (ask, go_on, fed) = pressed(o).await;
    let source = json!({"session": "garden", "run": THIRD, "through": 1});
    let taken = json!({"kind": "replaying", "session": "garden", "source": source,
        "run": format!("{THIRD}-play-on"), "turns": 1});
    says(o, ask, Ok(answer("replay", taken, 0))).await;
    (go_on, fed)
}

async fn talk(o: &Operated) -> String {
    let to = format!("/workbench/talk/{}", o.karl);
    get(o, &to, &o.bea_session).await.1
}

/// **A message is taken anew and the talk goes on from it.** The box holds the
/// words as they were. What the agent is asked names the save point, the
/// message that stood there and the state's stream, which is the last of the
/// bytes. The message goes only once the agent says that every word came out
/// again, as the person's own turn, and then Talk takes the next one.
///
/// Perturbations: say nothing of the talk on a page that was open before, or
/// only where its button changed; offer to play on from a run that played on,
/// where only its name says so; send
/// the message at the `replaying`; name the whole stream
/// as the state's; take any outcome as certified; or leave Talk without its
/// composer.
#[tokio::test]
async fn a_message_is_taken_anew_and_the_talk_goes_on() {
    let Some(mut o) = talked("a_message_is_taken_anew", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let tab = page(&o, &turn(THIRD, "t-2")).await;
    assert!(tab.contains(">Play on from here</a>"), "{tab}");
    lacks(&page(&o, &turn(THIRD, "t-1")).await, &["Play on from here"]);

    let asks = shown(&o, &o.bea_session).await;
    holds(
        &asks,
        &[
            "The agent must not be in use, so it is unloaded first.",
            "Tools are off in it",
            "The new talk is a run of its own",
            "Files and the world are as they are now",
            "Unload the agent and play on",
            "up to its turn 1, and on from there",
        ],
    );
    let was = boxed(&asks).expect("the message's box");

    let (go_on, fed) = taken(&mut o).await;
    assert_eq!(go_on["tools"], "off");
    let change = json!({"at": 2, "what": "message", "from_sha256": sha256_hex(was.as_bytes())});
    assert_eq!(go_on["change"], change);
    assert_eq!(go_on["state"]["save_point"], "ab".repeat(32));
    let state = go_on["state"]["bytes"].as_u64().unwrap() as usize;
    assert!(state < fed.len());
    let state = &fed[fed.len() - state..];
    assert_eq!(go_on["state"]["sha256"], sha256_hex(state).as_str());
    let opener = state.split(|b| *b == b'\n').next().unwrap();
    let opener: Value = serde_json::from_slice(opener).unwrap();
    assert_eq!(opener["session"], "garden");

    shows(&mut o, stands(0, Value::Null)).await;
    let runs = until(&o, "0 of 1 turn").await;
    holds(&runs, &["Your message is sent waits"]);
    lacks(&runs, &["Go to Talk"]);
    assert!(!talk(&o).await.contains("<textarea"));
    assert_eq!(turns_within(&mut gate, 200).await, [""; 0]);

    // One of its asks may stand already, with no outcome yet.
    // And it is asked once more before the message goes.
    for _ in 0..2 {
        shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    }
    let (turn, text) = take_turn(&mut gate).await;
    assert_eq!(text, NEW);
    let opened = until(&o, "Your message is sent done").await;
    holds(
        &opened,
        &[
            "Every word came out again, and the agent talks on from there.",
            "Go to Talk",
        ],
    );
    let close = GateClose {
        kind: "answered".into(),
        run: Some(format!("{THIRD}-play-on")),
        turn: Some("t-2".into()),
        text: Some("It is well.".into()),
        finish: None,
        reason: None,
        raw: json!({"kind": "answered"}),
    };
    let (close, error) = (Some(close), None);
    gate.send(FromClient::Turn {
        id: turn,
        close,
        error,
    })
    .await;
    let talks = talk(&o).await;
    assert!(talks.contains("<textarea"), "{talks}");
    holds(
        &talks,
        &["This talk goes on from turn 1 of an earlier conversation. Tools are off"],
    );
    // A page of Talk that was open all the while is told so too.
    let foot = format!("/workbench/talk/{}/now?go=held", o.karl);
    let (_, foot) = get(&o, &foot, &o.bea_session).await;
    let said = r#"<div id="talk-held" hx-swap-oob="innerHTML"><p class="note">This talk goes on"#;
    assert!(foot.contains(said), "{foot}");
    // And where the button is as it was: the replay began and became a talk
    // between two of its reads.
    let reads = talks.split_once("hx-get=\"/workbench/talk/").unwrap().1;
    let reads = decoded(reads.split_once('"').unwrap().0);
    let reads = format!("/workbench/talk/{reads}");
    let (status, _) = get(&o, &reads, &o.bea_session).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{reads}");
    let (before, _) = reads.split_once("&on=1").expect("what the page says");
    let (_, foot) = get(&o, before, &o.bea_session).await;
    assert!(foot.contains(said) && !foot.contains("bench-go"), "{foot}");

    // A turn that was fed again is whose it was the first time.
    let run = format!("{THIRD}-play-on");
    let trace = over_a_save_point().replace(THIRD, &run);
    laid(&o, 9, &run, &trace, "").await;
    // Its name says what it is before its start is read.
    let named = crate::analysis_tab_tests::turn(&run, "t-2");
    lacks(&page(&o, &named).await, &["Play on from here"]);
    let facts = "UPDATE trace.run SET replay = 'play_on', replayed_run = $1, \
                 replayed_through = 1 WHERE run_id = $2";
    let facts = sqlx::query(facts).bind(THIRD).bind(&run);
    facts.execute(&o.rig.store().pool).await.unwrap();
    let (program, _) = crate::program_door_tests::made(&o, 5).await;
    assert!(!talk(&o).await.contains("a program of"));
    crate::program_shown_tests::sent(&o, &program, 1, THIRD, "Good morning.", Some("t-1")).await;
    let talks = decoded(&talk(&o).await);
    let named = talks.matches("example, a program of bea's").count();
    assert_eq!(
        named, 2,
        "beside the turn and beside the one fed again: {talks}"
    );

    let of = records(&o).await;
    let mut turns = of.iter().filter(|r| r.action == "turn");
    let of_bea = turns.any(|r| r.person_id.as_deref() == Some(o.bea.as_str()));
    assert!(of_bea, "{of:?}");
    for words in [NEW, was.as_str()] {
        assert!(!format!("{of:?}").contains(words));
    }
}

/// **A talk that is longer than Talk draws says so at its own turns**: the
/// agent's conversations stand between them and the page's first line.
///
/// Perturbation: leave the word out of the page.
#[tokio::test]
async fn a_long_talk_that_plays_on_says_what_it_left_out() {
    let Some(mut o) = talked("a_long_talk_that_plays_on", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    taken(&mut o).await;
    for _ in 0..2 {
        shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    }
    take_turn(&mut gate).await;
    until(&o, "Your message is sent done").await;
    let run = format!("{THIRD}-play-on");
    let trace = over_a_save_point().replace(THIRD, &run);
    let opens = |line: &&str| !(line.contains("\"turn.started\"") && line.contains("\"t-1\""));
    let trace: String = trace
        .lines()
        .filter(opens)
        .map(|l| format!("{l}\n"))
        .collect();
    laid(&o, 9, &run, &trace, "").await;
    let facts = "UPDATE trace.run SET replay = 'play_on', replayed_run = $1, \
                 replayed_through = 1 WHERE run_id = $2";
    let facts = sqlx::query(facts).bind(THIRD).bind(&run);
    facts.execute(&o.rig.store().pool).await.unwrap();
    let talks = words(&talk(&o).await);
    let (before, own) = talks
        .split_once("Earlier turns of this conversation are kept in the trace.")
        .unwrap_or_else(|| panic!("{talks}"));
    assert!(before.contains("Is it warm enough outside"), "{talks}");
    assert!(own.contains("Every Tuesday and Friday"), "{talks}");
}

/// **Where the earlier turns do not come out again there is no talk**: the
/// page says so in its place, no message leaves, and Talk takes none.
///
/// Perturbations: send the message at any outcome; or read the page no more
/// once the outcome is known.
#[tokio::test]
async fn a_talk_that_was_not_fed_whole_is_not_opened() {
    let Some(mut o) = talked("a_talk_that_was_not_fed", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    taken(&mut o).await;
    let parted = json!({"kind": "token_path", "position": 9, "recorded": 4, "recomputed": 5,
        "recorded_text": " basil", "recomputed_text": " thyme"});
    shows(
        &mut o,
        stands(1, json!({"kind": "diverged", "divergence": parted})),
    )
    .await;
    // The page reads on until the words are back on it.
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    let said = loop {
        let page = shown(&o, &o.bea_session).await;
        if words(&page).contains("This is what you wrote:") {
            break page;
        }
        assert!(page.contains("hx-get=\"/workbench/analysis"), "{page}");
        assert!(tokio::time::Instant::now() < within, "{page}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let not = "The talk was not opened, and your message was not sent.";
    holds(&said, &[not]);
    holds(
        &said,
        &[
            "it wrote \" thyme\", and the first time \" basil\"",
            "Load the agent again",
        ],
    );
    lacks(&said, &["Go to Talk"]);
    holds(&said, &["This is what you wrote:", NEW]);
    assert!(!talk(&o).await.contains("<textarea"));
    assert_eq!(turns_within(&mut gate, 300).await, [""; 0]);
}

/// **A message that could not go is given back to the one who wrote it**, and
/// to nobody else.
///
/// Perturbation: show it to whoever reads the page.
#[tokio::test]
async fn a_message_that_could_not_go_is_given_back() {
    let Some(mut o) = talked("a_message_that_could_not_go", &over_a_save_point(), &BOTH).await
    else {
        return;
    };
    taken(&mut o).await;
    shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    let said = until(&o, "This is what you wrote:").await;
    holds(
        &said,
        &[
            "The agent's gate is not connected, so your message was not sent.",
            NEW,
            "Go to Talk",
        ],
    );
    let granted = host::grant_add(o.rig.store(), &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    lacks(&shown(&o, &o.ada_session).await, &[NEW]);
}

/// **A message goes into its own talk and into no other.** While it waits for
/// the gate, Talk takes no message, which would be the first one. Another talk
/// from the same turn, or the agent's ordinary run, that stands once the gate is
/// back gets nothing of it, and its person gets it back.
///
/// Perturbations: look no more once the talk was certified; know the talk by its
/// source alone; give Talk its composer while the message waits; or take a turn
/// from another page meanwhile.
#[tokio::test]
async fn a_message_goes_into_no_other_talk() {
    let certified = || stands(1, json!({"kind": "certified"}));
    for (run, replay) in [("r-later-play-on", certified()), ("r-later", Value::Null)] {
        let trace = over_a_save_point();
        let Some(mut o) = talked("a_message_goes_into_no_other", &trace, &BOTH).await else {
            return;
        };
        taken(&mut o).await;
        shows(&mut o, certified()).await;
        until(&o, "Your message is on its way.").await;
        assert!(!talk(&o).await.contains("<textarea"));
        // And one that an older page sends is not taken.
        let to = format!("/agents/{}/turn", o.karl);
        let sent = Some(form(&[("text", "Good morning.")]));
        let (status, _, not) = send_as(&o.rig.app, "POST", &to, sent, &o.bea_session).await;
        assert_eq!(status, StatusCode::CONFLICT, "{not}");
        assert!(
            not.contains("the first message of it is still on its way"),
            "{not}"
        );
        let (listener, agent) = (o.rig.listener.clone(), o.karl.parse().unwrap());
        let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
        shows_as(&mut o, run, replay).await;
        assert!(heard.await.unwrap().is_ok());
        let mut gate = dial_gate(&o).await;
        assert_eq!(turns_within(&mut gate, 400).await, [""; 0], "{run}");
        let page = words(&shown(&o, &o.bea_session).await);
        assert!(page.contains(NEW), "{run}: {page}");
        assert!(page.contains("not sent"), "{run}: {page}");
    }
}

/// **Whoever holds the agents' last word of a replay waits for no other lock**:
/// a turn's frame holds the two others while it reads that word, so the two
/// would wait for each other for ever, and every page with them.
///
/// Perturbations: take the run's name from inside the change of the word, or
/// ask for the wait while the word is read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agents_last_word_is_never_held_over_another_lock() {
    let Some(mut o) = operated_saying(&LINES, &BOTH).await else {
        return;
    };
    let (listener, agent): (_, AgentId) = (o.rig.listener.clone(), o.karl.parse().unwrap());
    let (asks, of) = (listener.clone(), agent.clone());
    let heard = tokio::spawn(async move { asks.verb(&of, "show").await });
    shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    assert!(heard.await.unwrap().is_ok());

    let held = listener.holds_the_waits();
    let (asks, of) = (listener.clone(), agent.clone());
    let page = std::thread::spawn(move || holds_talk(&asks, &of));
    let free = stays_free(&listener, &agent);
    drop(held);
    assert!(free, "a page kept the word while it waited");
    assert!(!page.join().unwrap());

    let run = format!("{THIRD}-play-on");
    let raw = json!({"kind": "unload", "run": run, "wall_ms": 1, "payload": {}});
    let event = TraceEvent {
        seq: 1,
        mark: None,
        run: Some(run),
        turn: None,
        kind: Some("unload".into()),
        raw,
        replayed: false,
    };
    let position = Position {
        generation: "g-1".into(),
        offset: 100,
        digest: "d".into(),
    };
    let unload = FromClient::Event {
        position,
        replayed: false,
        event,
    };
    let held = listener.holds_the_names();
    o.admin_con.send(unload).await;
    let free = stays_free(&listener, &agent);
    drop(held);
    assert!(free, "an unload kept the word while it waited");
    while !matches!(o.admin_con.recv().await, Some(ToClient::Ack { .. })) {}
    assert_eq!(listener.run_loaded(&agent), None);
    let said = listener.replays_seen().borrow()[&agent].replay.clone();
    assert_eq!(said, Named::None);
}

/// Whether the word of `agent` can be written all through half a second. The
/// one who writes has a thread of its own, since it may never come back.
fn stays_free(listener: &Listener, agent: &AgentId) -> bool {
    let (tells, told) = std::sync::mpsc::channel();
    let (listener, agent) = (listener.clone(), agent.clone());
    std::thread::spawn(move || {
        for _ in 0..50 {
            listener.age_replay_word(&agent, Duration::ZERO);
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = tells.send(());
    });
    told.recv_timeout(Duration::from_secs(10)).is_ok()
}

/// **A message that the agent refused is told on the page that sent it**, which
/// reads on until the turn is closed.
///
/// Perturbation: take it as sent once the gate has it.
#[tokio::test]
async fn a_message_that_the_agent_refused_is_given_back() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("a_message_that_the_agent_refused", &trace, &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    taken(&mut o).await;
    for _ in 0..2 {
        shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
    }
    let (id, _) = take_turn(&mut gate).await;
    let given = until(&o, "Your message is sent done").await;
    assert!(given.contains("hx-get=\"/workbench/analysis"), "{given}");
    let close = GateClose {
        kind: "refused".into(),
        run: None,
        turn: None,
        text: None,
        finish: None,
        reason: Some("not_ready".into()),
        raw: json!({"kind": "refused"}),
    };
    let (close, error) = (Some(close), None);
    gate.send(FromClient::Turn { id, close, error }).await;
    let said = until(&o, "This is what you wrote:").await;
    holds(
        &said,
        &["The agent refused your message. It says: not_ready", NEW],
    );
}

/// **A program's world does not go back with the talk**, and a person is told
/// so where a program wrote in the conversation, and nowhere else.
#[tokio::test]
async fn a_programs_world_does_not_go_back() {
    let Some(o) = talked("a_programs_world", &over_a_save_point(), &BOTH).await else {
        return;
    };
    let (program, _) = crate::program_door_tests::made(&o, 5).await;
    let not_back = "such as a game, does not go back with the talk.";
    lacks(&shown(&o, &o.bea_session).await, &[not_back]);
    crate::program_shown_tests::sent(&o, &program, 1, THIRD, "Good morning.", Some("t-1")).await;
    holds(&shown(&o, &o.bea_session).await, &[not_back]);
}

/// **A lost answer is found by the source and by a run that was not known**
/// when it was asked, since the session is the source's own: a talk that played
/// on from the same turn before is not taken for this one.
///
/// Perturbation: find it by the source alone.
#[tokio::test]
async fn a_lost_answer_is_not_the_talk_before_it() {
    for (before, said) in [
        (None, "The model loads done"),
        (
            Some(1),
            "The answer was lost, and the agent says that no such replay stands.",
        ),
    ] {
        let trace = over_a_save_point();
        let Some(mut o) = talked("a_lost_answer_is_not", &trace, &BOTH).await else {
            return;
        };
        let run = format!("{THIRD}-play-on");
        if let Some(through) = before {
            laid(&o, 9, &run, &trace, "").await;
            sqlx::query(
                "UPDATE trace.run SET replay = 'play_on', replayed_run = $1, \
                 replayed_through = $2 WHERE run_id = $3",
            )
            .bind(THIRD)
            .bind(through)
            .bind(&run)
            .execute(&o.rig.store().pool)
            .await
            .unwrap();
        }
        pressed(&mut o).await;
        o.admin_con.shut().await;
        let stated = [&BOTH[..], &[capability::CLOSE_SHOW]].concat();
        let stated = stated.into_iter().map(str::to_owned).collect();
        o.admin_con = Connector::redial_saying(&o.admin_config, &LINES, Some(stated), None).await;
        let agent = json!({"kind": "state", "state": "active", "load": {"run": run},
            "replay": stands(0, Value::Null)});
        let within = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(ToClient::Verb { id, verb, .. }) =
                tokio::time::timeout(Duration::from_millis(100), next(&mut o)).await
            {
                assert_eq!(verb, "show");
                says(&mut o, id, Ok(answer("show", agent.clone(), 0))).await;
                o.admin_con.send(FromClient::CaughtUp).await;
            }
            let page = words(&shown(&o, &o.bea_session).await);
            if page.contains(said) {
                break;
            }
            assert!(tokio::time::Instant::now() < within, "{page}");
        }
    }
}

/// **Nothing is unloaded where a talk cannot go on**: from a conversation that
/// began on no save point, on an appliance that plays nothing on, of an agent
/// with no data plane, for a person who may not talk, or with an empty message. Each has its sentence, and what
/// was typed stays in the box.
///
/// Perturbations: offer it with no word of the appliance's; read no row before
/// the program is asked; offer it where the row does not hold how the
/// conversation began; ask no grant of a message; or send an empty one.
#[tokio::test]
async fn a_talk_goes_on_only_where_it_can() {
    let trace = over_a_save_point();
    let Some(mut old) = talked("a_talk_goes_on_only", &trace, &[capability::REPLAY]).await else {
        return;
    };
    lacks(
        &page(&old, &turn(THIRD, "t-2")).await,
        &["Play on from here"],
    );
    let (status, said) = press(&old, &old.bea_session, NEW, false).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &["does not play on yet. It needs a newer version"]);
    assert_eq!(boxed(&said).as_deref(), Some(NEW));
    asks_nothing(&mut old).await;

    // An agent that nobody can talk to is not unloaded for a talk.
    let Some(mut alone) = talked("a_talk_goes_on_only", &trace, &BOTH).await else {
        return;
    };
    sqlx::query(
        "UPDATE agent SET gate_fingerprint = NULL, gate_authority = NULL, gate_state = 'none' \
         WHERE agent_id = $1",
    )
    .bind(&alone.karl)
    .execute(&alone.rig.store().pool)
    .await
    .unwrap();
    let (status, said) = press(&alone, &alone.bea_session, NEW, true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &["This agent has no data plane"]);
    asks_nothing(&mut alone).await;

    let plain = replayable(THIRD);
    let Some(mut o) = talked("a_talk_goes_on_only", &plain, &BOTH).await else {
        return;
    };
    let why = "The agent had no save point when this conversation began";
    holds(&shown(&o, &o.bea_session).await, &[why]);
    let (status, said) = press(&o, &o.bea_session, NEW, true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &[why]);
    let (status, said) = press(&o, &o.bea_session, " \n", true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &["The message is empty."]);

    // By its row alone, so nobody unloads an agent to learn it.
    sqlx::query("UPDATE trace.run SET load_line = run_n + 1, end_reason = NULL, end_hash = NULL WHERE run_id = $1")
        .bind(THIRD)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    holds(&shown(&o, &o.bea_session).await, &[why]);

    // A row that does not hold how the conversation began knows neither.
    let unread = "UPDATE trace.run SET load_line = NULL, facts_read = false WHERE run_id = $1";
    let unread = sqlx::query(unread).bind(THIRD);
    unread.execute(&o.rig.store().pool).await.unwrap();
    let not_read = "Weaver Web does not know how this conversation began";
    holds(&shown(&o, &o.bea_session).await, &[not_read]);
    let (status, said) = press(&o, &o.bea_session, NEW, true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(&said, &[not_read]);

    let s = o.rig.store().clone();
    let set = host::role_set(
        &s,
        "observer",
        &["show".to_owned(), "replay".to_owned()],
        None,
    )
    .await;
    assert!(set.ok, "{}", set.value);
    let (cleo, session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cleo").await;
    let granted = host::grant_add(&s, &cleo, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, said) = press(&o, &session, NEW, false).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(
        &said,
        &["Your roles on this agent do not let you talk to it"],
    );
    let of = records(&o).await;
    let refused = of.iter().find(|r| r.action == "turn");
    assert!(refused.is_some(), "{of:?}");
    asks_nothing(&mut o).await;
}

/// **A talk whose save point the agent no longer has is not offered**, and a
/// press on an older page unloads nothing for it (Spec 6.8). A listing that was
/// cut and does not name it leaves the offer, with its word, and so does a role
/// that does not carry the listing, for which nothing is asked.
///
/// What moves on the page asks as the page does, a refused press asks once, and
/// an agent that refused the talk for it is not offered it again.
///
/// Perturbations: ask for no listing; take a cut one for whole; take a file that
/// does not load for one that does; ask after the unload; say nothing where it
/// is not known; ask again after a press that was refused for it; let the ask
/// wait on once the page went without it; or offer the talk again after the
/// agent's own refusal.
#[tokio::test]
async fn a_talk_whose_save_point_is_gone_is_not_offered() {
    let lines = ["show", "replay", "unload", "load", "list-save-points"];
    let states = [capability::REPLAY, capability::PLAY_ON, capability::PROMPT];
    if installed("a_talk_whose_save_point_is_gone").is_none() {
        return;
    }
    let Some(mut o) = operated_saying(&lines, &states).await else {
        return;
    };
    talk_laid(&o).await;
    laid(&o, 3, THIRD, &over_a_save_point(), "").await;
    let (own, other) = ("ab".repeat(32), "cd".repeat(32));
    let began =
        "UPDATE trace.run SET load_line = run_n + 1, from_save_point = $2 WHERE run_id = $1";
    let began = sqlx::query(began).bind(THIRD).bind(&own);
    began.execute(&o.rig.store().pool).await.unwrap();
    let listed = |of: &str, loadable: Value, cut: bool| {
        json!({"kind": "save_points", "cut": cut, "lines": [{
            "name": "0001-20261201T100000Z.save-point", "sha256": of, "ordinal": 1,
            "taken": "2026-12-01T10:00:00Z", "how": "published", "prompt": null,
            "loadable": loadable}]})
    };
    let gone = "The save point that this conversation began on is no longer kept, so it cannot be played on. It can still be replayed.";
    let broken = "The agent can no longer load the save point";
    let unknown = "It is not known here whether the agent still has the save point";
    let offers = |page: &str| page.contains("name=\"words\"") && !page.contains(" disabled");
    let yes = || Value::Bool(true);

    let page = opens(&mut o, &listed(&own, yes(), false)).await;
    lacks(&page, &["save point"]);
    assert!(offers(&page), "{page}");
    // One that says nothing within the page's time keeps no ask waiting.
    let page = opens(&mut o, &Value::Null).await;
    holds(&page, &[unknown]);
    assert!(offers(&page), "{page}");
    let page = opens(&mut o, &listed(&other, yes(), true)).await;
    holds(&page, &[unknown]);
    assert!(offers(&page), "{page}");
    for (said, listed) in [
        (gone, listed(&other, yes(), false)),
        (broken, listed(&own, "its file does not stand".into(), true)),
    ] {
        let page = opens(&mut o, &listed).await;
        holds(&page, &[said]);
        assert!(!offers(&page), "{page}");
        let to = uri(&o).replacen("/replay?", "/replay/now?", 1);
        let (status, page, lists) = listing(&mut o, &listed, "GET", &to, None).await;
        assert_eq!((status, lists), (StatusCode::OK, 1), "{page}");
        assert!(page.contains(said) && !offers(&page), "{page}");
        let to = format!("/workbench/analysis/{}/replay", o.karl);
        let fields = form(&[
            ("run", THIRD),
            ("turn", "t-1"),
            ("on", "yes"),
            ("act", "replay"),
            ("unloads", "yes"),
            ("words", NEW),
        ]);
        let (status, page, lists) = listing(&mut o, &listed, "POST", &to, Some(fields)).await;
        assert_eq!((status, lists), (StatusCode::CONFLICT, 1), "{page}");
        holds(&page, &[said]);
        assert_eq!(boxed(&page).as_deref(), Some(NEW));
    }

    let verbs = ["show", "replay", "unload", "load", "turn"].map(str::to_owned);
    let set = host::role_set(o.rig.store(), "operator", &verbs, None).await;
    assert!(set.ok, "{}", set.value);
    let listings = async || -> i64 {
        let asked = "SELECT count(*) FROM audit WHERE action = 'list-save-points'";
        let asked = sqlx::query_scalar(asked);
        asked.fetch_one(&o.rig.store().pool).await.unwrap()
    };
    let before = listings().await;
    assert!(before > 0);
    let page = shown(&o, &o.bea_session).await;
    holds(&page, &[unknown]);
    assert!(offers(&page), "{page}");
    assert_eq!(listings().await, before);
    asks_nothing(&mut o).await;

    let (ask, ..) = pressed(&mut o).await;
    let refusal = json!({"kind": "no_save_point"});
    says(&mut o, ask, Ok(answer("replay", refusal, 1))).await;
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    let page = loop {
        let to = uri(&o);
        let (_, page, lists) = listing(&mut o, &Value::Null, "GET", &to, None).await;
        assert_eq!(lists, 0);
        if words(&page).contains("The agent no longer has the save point") {
            break page;
        }
        assert!(tokio::time::Instant::now() < within, "{}", words(&page));
    };
    holds(&page, &[gone]);
    lacks(&page, &[unknown]);
    assert!(!offers(&page), "{page}");
}

/// The page of the offer, opened while the agent lists `listed`.
async fn opens(o: &mut Operated, listed: &Value) -> String {
    let to = uri(o);
    let (status, page, lists) = listing(o, listed, "GET", &to, None).await;
    assert_eq!((status, lists), (StatusCode::OK, 1), "{page}");
    page
}

/// What bea's request came to while the agent answers each `show`, and each
/// ask for its save points with `listed`, or with nothing where that is null,
/// and how often it was asked for them. It is asked nothing else.
async fn listing(
    o: &mut Operated,
    listed: &Value,
    method: &'static str,
    to: &str,
    body: Option<String>,
) -> (StatusCode, String, usize) {
    let (app, session, to) = (o.rig.app.clone(), o.bea_session.clone(), to.to_owned());
    let mut asks = tokio::spawn(async move { send_as(&app, method, &to, body, &session).await });
    let (mut lists, mut quiet) = (0, None);
    loop {
        tokio::select! {
            done = &mut asks => {
                let (status, _, page) = done.unwrap();
                if let Some(id) = quiet.take() {
                    comes_late(o, id).await;
                }
                return (status, page, lists);
            }
            // Nothing more is asked of one that did not answer.
            frame = next(o), if quiet.is_none() => {
                let ToClient::Verb { id, verb, .. } = frame else {
                    panic!("{frame:?}");
                };
                let said = match verb.as_str() {
                    "show" => json!({"kind": "state", "state": "active", "replay": null}),
                    "list-save-points" => {
                        lists += 1;
                        if listed.is_null() {
                            quiet = Some(id);
                            continue;
                        }
                        listed.clone()
                    }
                    other => panic!("{other} is not asked"),
                };
                says(o, id, Ok(answer(&verb, said, 0))).await;
            }
        }
    }
}

/// The agent's answer to a listing whose page went without it: nothing waits for
/// it here, and it is written as any other, so the next page may ask again.
async fn comes_late(o: &mut Operated, id: u64) {
    let (listener, agent) = (o.rig.listener.clone(), o.karl.parse().unwrap());
    let held = || listener.held_asks(&agent).unwrap();
    assert_eq!(held(), (0, 1));
    let listed = json!({"kind": "save_points", "cut": false, "lines": []});
    says(o, id, Ok(answer("list-save-points", listed, 0))).await;
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    while held().1 > 0 {
        assert!(tokio::time::Instant::now() < within, "never written");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn asks_nothing(o: &mut Operated) {
    let (frames, _) = o.admin_con.frames_within(Duration::from_millis(100)).await;
    assert!(frames.is_empty(), "{frames:?}");
}

/// **Only what proves that the agent never had the message gives it back as
/// unsent.** After any other fault it may have been answered, so nobody is told
/// to send it again.
///
/// Perturbations: take every fault of the gate for one that proves it; or for
/// a message that was sent.
#[tokio::test]
async fn a_message_that_may_have_arrived_is_not_called_unsent() {
    for (kind, given_back) in [("busy", true), ("delivery_lost", false)] {
        let trace = over_a_save_point();
        let Some(mut o) = talked("a_message_that_may_have", &trace, &BOTH).await else {
            return;
        };
        let mut gate = dial_gate(&o).await;
        taken(&mut o).await;
        for _ in 0..2 {
            shows(&mut o, stands(1, json!({"kind": "certified"}))).await;
        }
        let (id, _) = take_turn(&mut gate).await;
        let fault = TurnFault {
            kind: kind.to_owned(),
            message: "the line broke".to_owned(),
        };
        let (close, error) = (None, Some(fault));
        gate.send(FromClient::Turn { id, close, error }).await;
        if given_back {
            let said = until(&o, "This is what you wrote:").await;
            holds(&said, &["did not reach the agent: the line broke", NEW]);
        } else {
            // The page reads on until the answer is there.
            let within = tokio::time::Instant::now() + Duration::from_secs(10);
            let said = loop {
                let page = shown(&o, &o.bea_session).await;
                if !page.contains("hx-get=\"/workbench/analysis") {
                    break page;
                }
                assert!(tokio::time::Instant::now() < within, "{page}");
                tokio::time::sleep(Duration::from_millis(30)).await;
            };
            lacks(&said, &["did not reach", "This is what you wrote:"]);
            let why = "The answer of the agent's gate was lost, so it is not known";
            holds(&said, &["Your message is sent stopped", why, "Go to Talk"]);
        }
    }
}

/// **A turn that was asked before the talk stood does not go before its first
/// message**: it is judged at its frame, and answered as one asked later.
///
/// Perturbation: judge it only where it is asked.
#[tokio::test]
async fn a_turn_already_on_its_way_waits_for_the_first_message_too() {
    let Some(o) = operated_saying(&LINES, &BOTH).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let (reached, release) = o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let (app, session) = (o.rig.app.clone(), o.bea_session.clone());
    let to = format!("/agents/{}/turn", o.karl);
    let sent = Some(form(&[("text", "Good morning.")]));
    let sent = tokio::spawn(async move { send_as(&app, "POST", &to, sent, &session).await });
    reached.notified().await;
    let waits = o.rig.listener.first_waits(&o.karl.parse().unwrap());
    release.notify_one();
    let (status, _, not) = sent.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{not}");
    assert!(not.contains("is still on its way"), "{not}");
    assert_eq!(turns_within(&mut gate, 200).await, [""; 0]);
    let of = records(&o).await;
    let failed = of.iter().any(|r| r.outcome.as_deref() == Some("failed"));
    assert!(failed, "{of:?}");
    drop(waits);
}

/// **A press that was not taken leaves its message on the page**, beside what
/// is read again every two seconds while another replay runs.
///
/// Perturbations: write the refusal into what is read again; or leave the
/// message out.
#[tokio::test]
async fn a_refused_press_keeps_its_message_while_another_replay_runs() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("a_refused_press_keeps", &trace, &BOTH).await else {
        return;
    };
    let source = json!({"session": "garden", "run": THIRD, "through": 2});
    let other = json!({"session": "by-hand", "source": source, "turns": 9, "done": 1,
                       "outcome": null});
    let (listener, agent) = (o.rig.listener.clone(), o.karl.parse().unwrap());
    let heard = tokio::spawn(async move { listener.verb(&agent, "show").await });
    shows_as(&mut o, "r-replay", other).await;
    assert!(heard.await.unwrap().is_ok());
    let (status, said) = press(&o, &o.bea_session, NEW, true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    let (stays, moves) = said.split_once("<div id=\"replay-now\"").unwrap();
    assert!(moves.contains("hx-get="), "{said}");
    holds(
        stays,
        &[
            "a replay stands on this agent already",
            "This is what you wrote:",
            NEW,
        ],
    );
    lacks(moves, &["This is what you wrote:"]);

    // A browser ends a line in its own way, and a page has one form of it.
    let (_, said) = press(&o, &o.bea_session, "One.\r\nTwo.", true).await;
    assert!(
        said.contains("One.\nTwo.") && !said.contains('\r'),
        "{said}"
    );
}

/// **A press that the server is too full to take keeps its message too**, as
/// one that is refused does.
///
/// Perturbation: answer the shed with its sentence alone.
#[tokio::test]
async fn a_press_that_is_shed_keeps_its_message() {
    let trace = over_a_save_point();
    let Some(o) = talked("a_press_that_is_shed", &trace, &BOTH).await else {
        return;
    };
    let listener = &o.rig.listener;
    let places: Vec<_> = std::iter::from_fn(|| listener.admit_ask(&o.bea)).collect();
    assert!(!places.is_empty());
    let (status, said) = press(&o, &o.bea_session, NEW, false).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let why = crate::link::listener::VerbError::Shed.to_string();
    holds(&said, &[&why, "Unload the agent and play on"]);
    assert_eq!(boxed(&said).as_deref(), Some(NEW));
}

/// **A mark that is kept is answered as kept**, though the turn cannot be read
/// after it: playing on is then offered as before the press.
///
/// Perturbation: take a turn that was not read for one that nobody wrote.
#[tokio::test]
async fn a_kept_mark_is_answered_though_its_turn_is_not_read() {
    let trace = over_a_save_point();
    let Some(mut o) = talked("a_kept_mark_is_answered", &trace, &BOTH).await else {
        return;
    };
    let dir = crate::test_dir::tempdir().unwrap();
    let body = r#"case " $* " in *" --unsure "*) exit 9;; esac"#;
    crate::analysis_press_tests::stood_in(&mut o, &dir.path().join("program"), body);
    let marked = form_of(THIRD, "t-2", &[("press", "correct")]);
    let (status, _, column) = answered(&o, &o.bea_session, marked).await;
    assert_eq!(status, StatusCode::OK, "{column}");
    assert!(column.contains(">Play on from here</a>"), "{column}");
    assert_eq!(crate::analysis_press_tests::kept(&o).len(), 1);
}

/// **A mark's answer offers to play on where the whole page does**: only from a
/// turn whose message a person wrote.
///
/// Perturbation: offer it by the turn's place alone.
#[tokio::test]
async fn a_marks_answer_offers_no_message_that_nobody_wrote() {
    let typed = over_a_save_point();
    let asked = r#""request":"Every Tuesday and Friday, before breakfast.","#;
    let untyped = typed.replacen(asked, "", 1);
    assert_ne!(untyped, typed);
    let events: Vec<&str> = untyped
        .lines()
        .filter_map(|line| line.split_once(r#""event":"#)?.1.strip_suffix('}'))
        .filter(|e| !(e.contains(r#""turn":"t-2""#) && e.contains(r#""kind":"message.user""#)))
        .collect();
    let untyped = chained(THIRD, &events, true);
    for (trace, offers) in [(typed.clone(), true), (untyped, false)] {
        let Some(o) = talked("a_marks_answer_offers", &trace, &BOTH).await else {
            return;
        };
        let has = |page: &str| page.contains(">Play on from here</a>");
        assert_eq!(has(&page(&o, &turn(THIRD, "t-2")).await), offers);
        let marked = form_of(THIRD, "t-2", &[("press", "correct")]);
        let (status, _, column) = answered(&o, &o.bea_session, marked).await;
        // The program ties no mark to a turn whose question the trace lacks, and
        // the column comes back all the same.
        assert_eq!(status == StatusCode::OK, offers, "{column}");
        assert_eq!(has(&column), offers, "{column}");
    }
}

/// **A talk that is played on holds the save point it began on** through the
/// unload before it, by a mark whose number is never a person's. The mark
/// stays while that talk stands and goes once the agent says that none does,
/// or where nothing was begun. A lift with no answer is asked again. Where the
/// save point is gone, nothing is unloaded.
///
/// Perturbations: unload before the mark is asked; mark as a person's; lift
/// while the talk stands, or one that is just being begun, or by a word that is
/// older than the talk; take a lift with no
/// answer for one that is done; unload where the save point is gone, or where
/// the agent did something else; or leave the marks before a talk as they are.
///
/// conforms: web-the-save-point-of-a-played-on-talk-is-held
#[tokio::test]
async fn a_played_on_talk_holds_its_save_point() {
    if installed("a_played_on_talk_holds_its_save_point").is_none() {
        return;
    }
    let lines = ["show", "replay", "unload", "load", "keep-save-points"];
    let states = [
        capability::REPLAY,
        capability::PLAY_ON,
        capability::PROMPT,
        capability::KEEP,
    ];
    let Some(mut o) = operated_saying(&lines, &states).await else {
        return;
    };
    talk_laid(&o).await;
    laid(&o, 3, THIRD, &over_a_save_point(), "").await;
    let own = "ab".repeat(32);
    let began =
        "UPDATE trace.run SET load_line = run_n + 1, from_save_point = $2 WHERE run_id = $1";
    let began = sqlx::query(began).bind(THIRD).bind(&own);
    began.execute(&o.rig.store().pool).await.unwrap();
    let started = chrono::Utc::now() - chrono::TimeDelta::hours(1);

    // The agent refuses the talk: its mark goes at the next look.
    let (ask, ..) = pressed(&mut o).await;
    let begins = marks(&o).await;
    assert_eq!(begins.len(), 1, "{begins:?}");
    assert_eq!((begins[0].stands, begins[0].over), (None, false));
    lift(o.rig.store(), &o.rig.listener, started).await;
    asks_nothing(&mut o).await;
    says(
        &mut o,
        ask,
        Ok(answer("replay", json!({"kind": "io_error"}), 1)),
    )
    .await;
    // Known though the `show` after it has no answer yet.
    let over = rows_until(&o, |rows| rows[0].over).await;
    shows(&mut o, Value::Null).await;
    let first = over[0].mark_id.clone();
    let looks = lifting(&o, started);
    let lost = lifted(&mut o, &first, &own).await;
    let fault = json!({"kind": "invocation_in_flight"});
    says(&mut o, lost, Ok(answer("keep-save-points", fault, 1))).await;
    looks.await.unwrap();
    assert_eq!(marks(&o).await, over);
    let looks = lifting(&o, started);
    let id = lifted(&mut o, &first, &own).await;
    let person = json!([{"save_point": own, "owner": "person"}]);
    let kept = json!({"kind": "save_points_kept", "keep": 10, "marks": person});
    says(&mut o, id, Ok(answer("keep-save-points", kept.clone(), 0))).await;
    looks.await.unwrap();
    assert_eq!(marks(&o).await, []);

    // One that is taken keeps its mark while it stands.
    taken(&mut o).await;
    let stood = rows_until(&o, |rows| rows[0].stands.is_some()).await;
    // What the agent said last is older than this talk.
    lift(o.rig.store(), &o.rig.listener, started).await;
    assert_eq!(marks(&o).await, stood);
    let second = stood[0].mark_id.clone();
    assert_ne!(first, second);
    shows(&mut o, stands(0, Value::Null)).await;
    let line = json!({"name": "0001-20261201T100000Z.save-point", "sha256": own, "ordinal": 1,
        "taken": "2026-12-01T10:00:00Z", "how": "published", "prompt": null, "loadable": true,
        "marks": [second]});
    let listed = json!({"kind": "save_points", "keep": 10, "cut": false, "lines": [line]});
    let listed = Said::Listed(SavePoints::of(&listed).unwrap());
    let agent: AgentId = o.karl.parse().unwrap();
    let said = o.rig.store().points_said(&agent, &listed);
    said.await.unwrap();
    let to = format!("/agents/{}/trace/store", o.karl);
    let (_, page) = get(&o, &to, &o.bea_session).await;
    let named = "<td>a conversation that is played on</td>";
    assert!(page.contains(named), "{page}");
    lift(o.rig.store(), &o.rig.listener, started).await;
    assert_eq!(marks(&o).await, stood);

    // The next frame is the talk's own `show`, and no lift.
    shows(&mut o, Value::Null).await;
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    let seen = o.rig.listener.replays_seen();
    while seen.borrow().get(&agent).map(|seen| &seen.replay) != Some(&Named::None) {
        assert!(tokio::time::Instant::now() < within);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let looks = lifting(&o, started);
    let id = lifted(&mut o, &second, &own).await;
    says(&mut o, id, Ok(answer("keep-save-points", kept, 0))).await;
    looks.await.unwrap();
    assert_eq!(marks(&o).await, []);

    // One that a server before this one began is over as well.
    let store = o.rig.store();
    let left = "tp-00000000000000aa";
    store
        .begin_play_mark(left, &agent, &o.bea, &own)
        .await
        .unwrap();
    lift(store, &o.rig.listener, started).await;
    assert_eq!(marks(&o).await.len(), 1);
    // Taken since the agent's last word, which tells nothing of it.
    store.play_mark_stands(left).await.unwrap();
    lift(store, &o.rig.listener, started).await;
    assert!(!marks(&o).await[0].over);
    let looks = lifting(&o, chrono::Utc::now());
    let id = lifted(&mut o, left, &own).await;
    let none = json!({"kind": "save_points_kept", "keep": 10, "marks": []});
    says(&mut o, id, Ok(answer("keep-save-points", none, 0))).await;
    looks.await.unwrap();

    // The agent does something else, or the save point is gone: it is not
    // unloaded for the talk.
    let busy = json!({"kind": "invocation_in_flight"});
    let gone = json!({"kind": "save_point_not_here", "save_point": own});
    for (says_so, told) in [
        (
            Ok(answer("keep-save-points", busy, 1)),
            "It was not unloaded.",
        ),
        (Err(VerbFault::BUSY), "It was not unloaded."),
        (
            Ok(answer("keep-save-points", gone, 0)),
            "so it cannot be played on",
        ),
    ] {
        let id = presses(&mut o).await;
        says(&mut o, id, says_so).await;
        until(&o, told).await;
        asks_nothing(&mut o).await;
    }
    // Each was over at once, and a talk that is played on next ends any other.
    let store = o.rig.store();
    for number in ["tp-00000000000000ab", "tp-00000000000000ac"] {
        let begun = store.begin_play_mark(number, &agent, &o.bea, &own).await;
        begun.unwrap();
        let rows = marks(&o).await;
        assert!(rows.len() > 3, "{rows:?}");
        assert!(
            rows.iter().all(|m| m.over != (m.mark_id == number)),
            "{rows:?}"
        );
    }
}

/// bea presses to play on, and the agent is asked for the mark.
async fn presses(o: &mut Operated) -> u64 {
    let (app, session) = (o.rig.app.clone(), o.bea_session.clone());
    let to = format!("/workbench/analysis/{}/replay", o.karl);
    let fields = form(&[
        ("run", THIRD),
        ("turn", "t-1"),
        ("on", "yes"),
        ("act", "replay"),
        ("unloads", "yes"),
        ("words", NEW),
    ]);
    let press =
        tokio::spawn(async move { send_as(&app, "POST", &to, Some(fields), &session).await });
    shows(o, Value::Null).await;
    assert_eq!(press.await.unwrap().0, StatusCode::SEE_OTHER);
    match next(o).await {
        ToClient::KeepSavePoints { id, .. } => id,
        other => panic!("the mark is due: {other:?}"),
    }
}

/// The marks of played-on talks that are not off.
async fn marks(o: &Operated) -> Vec<MarkRow> {
    o.rig.store().play_marks().await.unwrap()
}

/// Those marks once `is` holds of them, within ten seconds.
async fn rows_until(o: &Operated, is: impl Fn(&[MarkRow]) -> bool) -> Vec<MarkRow> {
    let within = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let rows = marks(o).await;
        if is(&rows) {
            return rows;
        }
        assert!(tokio::time::Instant::now() < within, "{rows:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The server's look at them, beside which the agent answers.
fn lifting(o: &Operated, since: chrono::DateTime<chrono::Utc>) -> tokio::task::JoinHandle<()> {
    let (store, asker) = (o.rig.store().clone(), o.rig.listener.clone());
    tokio::spawn(async move { lift(&store, &asker, since).await })
}

/// The server asks for the lift of `number` on `save_point`, and of no other.
async fn lifted(o: &mut Operated, number: &str, save_point: &str) -> u64 {
    match next(o).await {
        ToClient::KeepSavePoints {
            id,
            principal: Principal::Server,
            keep: None,
            mark: None,
            unmark: Some(mark),
        } => {
            assert_eq!((&*mark.owner, &*mark.save_point), (number, save_point));
            id
        }
        other => panic!("a lift is due: {other:?}"),
    }
}
