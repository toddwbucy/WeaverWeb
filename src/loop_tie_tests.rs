//! conforms: web-a-selection-ties-claude-code-to-its-object
//! conforms: web-a-drawn-cards-empty-ends-are-its-wires
//!
//! **A drawn card, its object and Claude Code** (Spec 6.3; act J3, child
//! 3), against the real router with the switch on and the services one
//! fake at its socket: a send tied to a card carries it as a named text;
//! the drafts saved as the drawn card's object, tested and assembled from
//! the panes page's routes; and what the save takes from the wires, with
//! its refusals. No test starts a service, Claude Code or a Python.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as};
use crate::claude::asks::TestState;
use crate::claude::client::Client;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::loop_object_surface_tests::{LEGS, PYTHON, RUN, TEST, tested, url_encoded, written};
use crate::store::loop_object::{Card, Symbol};
use crate::store::test_rows::{draw, wire};
use crate::store::{AgentId, Store};
use crate::surfaces::claude_code_pages::card_text_name;
use crate::verbs_tests::{Operated, operated};

/// The rig: ada holding admin and operator on karl, bea operator alone.
async fn rigged() -> Option<Operated> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some(o)
}

/// Both services at one socket: a send starts [`RUN`], which wrote the
/// pair; the pair reads as [`PYTHON`] and [`TEST`]; a test passes.
async fn serving() -> Fake {
    Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let file = |path: &str, text: &str| {
            let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, text);
            serde_json::json!({"file": {"path": path, "size": text.len(), "bytes": encoded}})
                .to_string()
        };
        match (asked["ask"].as_str(), asked["path"].as_str()) {
            (Some("send"), _) => format!(r#"{{"sent":{{"run":"{RUN}"}}}}"#),
            (Some("lay_state"), _) => r#"{"laid":{"written":0,"removed":0}}"#.to_owned(),
            (Some("read"), Some("put_turn.py")) => file("put_turn.py", PYTHON),
            (Some("read"), Some("test_put_turn.py")) => file("test_put_turn.py", TEST),
            (Some("run"), _) => serde_json::to_string(&written(
                &[("put_turn.py", PYTHON), ("test_put_turn.py", TEST)],
                true,
            ))
            .unwrap(),
            (Some("test"), _) => {
                serde_json::to_string(&tested(TestState::Passed, 0, Some("3.13"), TEST)).unwrap()
            }
            _ => panic!("an ask the fake does not answer: {line}"),
        }
    })
    .await
}

fn switched_on(o: &Operated, fake: &Fake) -> axum::Router {
    o.rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()))
}

/// The card [`PYTHON`] answers: a process from the gate to the decoder with
/// [`LEGS`].
fn card() -> Card {
    Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: crate::surfaces::loop_object::legs_of(LEGS).unwrap(),
    }
}

/// The first `ob-` identity of `name`'s head, which stands.
async fn head_of(s: &Store, agent: &AgentId, name: &str) -> String {
    s.object_heads(agent)
        .await
        .unwrap()
        .iter()
        .find(|h| h.name == name)
        .unwrap_or_else(|| panic!("the object {name}"))
        .object_id
        .clone()
}

/// The drafts' save of `put_turn`, its card `symbol` with `from`, `to`
/// and `legs`, the version read 0.
fn draft(symbol: &str, from: &str, to: &str, legs: &str) -> String {
    form(&[
        ("name", "put_turn"),
        ("symbol", symbol),
        ("from", from),
        ("to", to),
        ("legs", legs),
        ("version", "0"),
        ("run", ""),
    ])
}

/// **A send tied to a card carries it first**: the composer's members
/// `object` and `card` give Claude Code the card first in the run's
/// context, under its name, the person's own context after it and the
/// agent's facts after that; the turn keeps the card's name as its chip.
///
/// Perturbation: drop the card from the send, and the context's first
/// text is not the card's.
#[tokio::test]
async fn a_send_tied_to_a_card_carries_it_first() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let text = card().text().unwrap();
    let turn = format!("/agents/{}/claude/turn", o.karl);
    let body = format!(
        "message=Write+its+Python+and+test.&context=notes.md&object=put_turn&card={}",
        url_encoded(&text)
    );
    let (status, _, answer) = send_as(&app, "POST", &turn, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    // The turn rides with the selection's chip (child 5c).
    let chip: Option<String> = sqlx::query_scalar("SELECT chip FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(chip.as_deref(), Some("put_turn"));
    // The prepared state is laid before the send (Spec 6.4).
    let seen = fake.seen();
    let laid: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(laid["ask"], "lay_state");
    let asked: serde_json::Value = serde_json::from_str(&seen[1]).unwrap();
    assert_eq!(asked["ask"], "send");
    assert_eq!(
        asked["context"][0]["text"]["name"],
        card_text_name("put_turn")
    );
    assert_eq!(asked["context"][0]["text"]["text"], text.as_str());
    // The person's own context stays, after the card (the review of
    // 2026-12-04).
    assert_eq!(asked["context"][1]["file"], "notes.md");
    // Then the agent's facts (Spec 2.16).
    assert_eq!(
        asked["context"][2]["text"]["name"],
        crate::surfaces::claude_context::AGENT_TEXT
    );
    assert_eq!(asked["context"].as_array().unwrap().len(), 3);
}

/// **From a drawn card to an assembled loop**: the drafts saved as the
/// drawn card's object lands on the panes page, its test passed lands
/// there too, and Assemble takes its name. The save's two reads and the
/// test name the agent, whose folder holds the drafts (child 5d).
///
/// Perturbation (measured 2026-12-05): name no agent in the object's
/// test, and its ask names none.
#[tokio::test]
async fn a_drawn_card_becomes_an_assembled_object() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let panes = crate::surfaces::loop_page::PANES_PATH.replace("{agent}", &o.karl);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let body = format!(
        "name=put_turn&symbol=process&from=gate&to=decoder&legs={}&version=0&run={RUN}",
        url_encoded(LEGS)
    );
    let (status, headers, answer) =
        send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(headers[axum::http::header::LOCATION], panes.as_str());
    let saved = head_of(&s, &karl, "put_turn").await;
    let test = format!("/agents/{}/loop/objects/{saved}/test", o.karl);
    let (status, headers, answer) = send_as(&app, "POST", &test, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(headers[axum::http::header::LOCATION], panes.as_str());
    let assemble = format!("/agents/{}/loop/assemble", o.karl);
    let (status, headers, answer) = send_as(
        &app,
        "POST",
        &assemble,
        Some("version=0&order=put_turn".to_owned()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(headers[axum::http::header::LOCATION], panes.as_str());
    assert!(s.loop_head(&karl).await.unwrap().is_some());
    let asked: Vec<serde_json::Value> = fake
        .seen()
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|ask: &serde_json::Value| ask["ask"] == "read" || ask["ask"] == "test")
        .collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    for ask in &asked {
        assert_eq!(ask["agent"], o.karl.as_str(), "{ask}");
    }
}

/// A step `put_turn` with no ends, drawn as bea: with `legs` or bare.
fn endless(legs: &str) -> Card {
    Card {
        symbol: Symbol::Process,
        from: String::new(),
        to: String::new(),
        legs: if legs.is_empty() {
            Vec::new()
        } else {
            crate::surfaces::loop_object::legs_of(legs).unwrap()
        },
    }
}

/// **A step drawn with no ends takes its draft by its wires**
/// (CodeRabbit on #384, round 3; Spec 6.3): a save before any wire is
/// refused with its start and its end, a bare card with its leg too (round
/// 4), and with a flow wire in and one out the object lands with its ends
/// from turn in to turn ends. The step's own drawn card still writes no
/// ends.
///
/// Perturbations: take no end from the wires at the save, and the last
/// save is refused; check a draft's leg at the form, as round 3 did, and
/// the bare card answers 400 on its leg alone; write the filled ends onto
/// a new version of the step's card at the save, and the step's card holds
/// ends.
#[tokio::test]
async fn a_step_with_no_ends_takes_its_draft_by_its_wires() {
    use crate::store::loop_object::{LACKS_END, LACKS_LEG, LACKS_START};
    use crate::surfaces::loop_object::DRAFT_LACKS;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let (sketch, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &endless(LEGS)).await;

    for (body, lacks) in [
        (
            draft("process", "", "", ""),
            vec![LACKS_START, LACKS_END, LACKS_LEG],
        ),
        (draft("process", "", "", LEGS), vec![LACKS_START, LACKS_END]),
    ] {
        let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
        assert!(said.starts_with(DRAFT_LACKS), "{said}");
        for lack in lacks {
            assert!(said.contains(lack), "{lack}: {said}");
        }
    }

    wire(&s, &o.bea, &karl, "turn-in", "put_turn", None).await;
    let body = draft("process", "", "", LEGS);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(
        said.contains(LACKS_END) && !said.contains(LACKS_START),
        "{said}"
    );

    wire(&s, &o.bea, &karl, "put_turn", "turn-ends", None).await;
    let body = draft("process", "", "", LEGS);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let saved = head_of(&s, &karl, "put_turn").await;
    let heads = s.object_heads(&karl).await.unwrap();
    let put = heads
        .iter()
        .find(|h| h.object_id == saved)
        .expect("the object");
    assert_eq!(
        (put.card.from.as_str(), put.card.to.as_str()),
        ("turn-in", "turn-ends")
    );
    // **The step's own card keeps its ends empty** (CodeRabbit on #384,
    // round 4): read through `drawn_steps`, which keeps a name an object
    // bears, where `sketch_heads` leaves it out and so checks nothing.
    let drawn = s.drawn_steps(&karl).await.unwrap();
    let step: Vec<_> = drawn.iter().filter(|k| k.name == "put_turn").collect();
    assert_eq!(step.len(), 1, "the step put_turn is drawn once: {drawn:?}");
    assert_eq!(step[0].sketch_id, sketch, "its latest drawn card");
    assert!(
        step[0].card.no_ends(),
        "the step's card keeps its ends empty: {:?}",
        step[0].card
    );
}

/// **A card whose wires would take an end from a step named for a fixed
/// piece is refused** (CodeRabbit on #384, round 5; Spec 6.3): a step
/// named `gate`, kept from before the rule that refuses the name, wired to
/// `put_turn`, would give `put_turn`'s card the start `gate`, which is the
/// fixed gate and not the step. A save answers 422 with the sentence and
/// writes nothing.
///
/// Perturbation: take every end the wires give, as round 4 did, and the
/// save lands (measured 2026-12-08).
#[tokio::test]
async fn a_card_wired_from_a_step_named_for_a_fixed_piece_is_refused() {
    use crate::store::loop_object::wired_end_fixed;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    draw(&s, &o.bea, &karl, 0, "put_turn", &endless(LEGS)).await;
    // **The step `gate`, kept from before the rule**: a row as the save
    // wrote one then, its card complete.
    sqlx::query(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), agent_id, 'gate', 1, card, card_sha256, saved_by \
         FROM loop_sketch WHERE agent_id = $1 AND name = 'put_turn'",
    )
    .bind(karl.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    for (from, to) in [("gate", "put_turn"), ("put_turn", "turn-ends")] {
        wire(&s, &o.bea, &karl, from, to, None).await;
    }
    let body = draft("process", "", "", LEGS);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.contains(&wired_end_fixed("start", "gate")), "{said}");
    assert!(
        s.object_heads(&karl).await.unwrap().is_empty(),
        "nothing saved"
    );
}

/// **A card too long once its wires fill it is refused as input**
/// (CodeRabbit on #384, round 4; Spec 6.3): a step whose card is within
/// the card's bound with its ends empty, wired from and to two steps of
/// 64-byte names, is past the bound once filled. A save answers 422 with
/// the bound's sentence and writes nothing, never a fault.
///
/// Perturbation: take the filled card at the save without checking it
/// whole, as round 3 did, and the save answers 500.
#[tokio::test]
async fn a_card_too_long_once_its_wires_fill_it_is_refused_as_input() {
    use crate::store::loop_object::CARD_MOST;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let field = "a".repeat(251);
    let leg = |ask: &str| format!("{field} | {field} | {field} | {ask} | {field}");
    let mut legs: Vec<String> = vec![leg("fullness"), leg("end")];
    legs.extend(std::iter::repeat_n(leg("decode"), 14));
    let legs = legs.join("\n");
    let big = Card {
        symbol: Symbol::Decision,
        from: String::new(),
        to: String::new(),
        legs: crate::surfaces::loop_object::legs_of(&legs).unwrap(),
    };
    draw(&s, &o.bea, &karl, 0, "put_turn", &big).await;
    let (a, b) = (
        format!("a{}", "1".repeat(63)),
        format!("b{}", "2".repeat(63)),
    );
    for name in [&a, &b] {
        draw(&s, &o.bea, &karl, 0, name, &endless("")).await;
    }
    for (from, to) in [(a.as_str(), "put_turn"), ("put_turn", b.as_str())] {
        wire(&s, &o.bea, &karl, from, to, None).await;
    }
    let filled = Card {
        from: a.clone(),
        to: b.clone(),
        ..big.clone()
    };
    assert!(
        big.check_step().is_ok(),
        "within the bound with its ends empty"
    );
    assert!(filled.check().is_err(), "past the bound once filled");

    let body = draft("decision", "", "", &legs);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(
        said.starts_with(&format!("The card is longer than {CARD_MOST} bytes.")),
        "{said}"
    );
    assert!(
        s.object_heads(&karl).await.unwrap().is_empty(),
        "nothing saved"
    );
}

/// **No object is saved under a fixed piece's name** (CodeRabbit on #384,
/// round 4): a draft's save naming `state` is refused 400 with the name's
/// sentence, and nothing is saved.
///
/// Perturbation: check the name by an object's rule alone, and the save
/// is not refused for it.
#[tokio::test]
async fn a_fixed_pieces_name_takes_no_drafts_save() {
    use crate::store::loop_object::fixed_piece_name;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let body = draft("process", "gate", "decoder", LEGS).replace("name=put_turn", "name=state");
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert!(said.contains(&fixed_piece_name("state")), "{said}");
    assert!(
        s.object_heads(&karl).await.unwrap().is_empty(),
        "nothing saved"
    );
}
