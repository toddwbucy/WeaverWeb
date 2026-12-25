//! conforms: web-a-steps-turn-stands-on-its-contract-card
//!
//! **A step's turn on its Contract card** (Spec 6.3; act J5, moved onto the
//! step's Contract card by the operator's walk 3 of 2026-12-08, where the
//! One turn box under the board left it): the selected object's or drawn
//! card's legs, each with the events the loop contract has its ask leave
//! and what it keeps, between the turn's opening and its close; no One
//! turn box under the board; with nothing selected no turn is drawn.
//! Run against a fresh store; no Claude Code is reached.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_assembly_tests::object;
use crate::store::loop_object::{Card, Symbol};
use crate::store::loop_sketch_tests::draw;
use crate::surfaces::loop_object::legs_of;
use crate::surfaces::loop_template::{A_TEMPLATE, CLOSES, OPENS};
use crate::verbs_tests::{Operated, operated};

/// The board at `query` for `session`, decoded: an empty `query` opens it
/// with nothing selected (`?board=open`), since the loop's bare address
/// answers 303 to the data cycle (Spec 6.5, act (e), R1).
async fn page(o: &Operated, session: &str, query: &str) -> String {
    let query = if query.is_empty() {
        "?board=open"
    } else {
        query
    };
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop{query}", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The step's turn on `page`: inside its Contract card, from the turn's
/// heading to the card's close.
fn turn(page: &str) -> &str {
    let card = page.find("id=\"contract\"").expect("the Contract card");
    let card = &page[card..card + page[card..].find("</details>").unwrap()];
    let at = card
        .find("<h3 id=\"turn\">")
        .expect("the step's turn on its card");
    &card[at..]
}

/// Each leg row's cells in order, as text with the tags taken out.
fn rows(template: &str) -> Vec<String> {
    template[..template.find("</table>").expect("its table")]
        .split("<tr>")
        .skip(2)
        .map(|row| {
            let mut text = String::new();
            let mut inside = false;
            for c in row.chars() {
                match c {
                    '<' => inside = true,
                    '>' => {
                        inside = false;
                        text.push('|');
                    }
                    _ if !inside => text.push(c),
                    _ => {}
                }
            }
            text.split('|')
                .filter(|cell| !cell.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .collect()
}

/// **A step's turn stands on its Contract card**: with an object selected,
/// its legs alone, each with the events the loop contract has its ask
/// leave and what it keeps, between the turn's opening and its close, said
/// to be a template; with a drawn card selected, the card's; no One turn
/// box stands under the board, assembled or not; with nothing selected no
/// turn is drawn. Every person who reads the page reads it, an observer too.
///
/// Perturbations (child 4 of the board as the harness, 2026-12-08): draw
/// the turn outside the step's Contract card, and the card holds no turn;
/// put the One turn box back under the board, and the page holds it.
#[tokio::test]
async fn a_steps_turn_stands_on_its_contract_card() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let karl: AgentId = o.karl.parse().unwrap();
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let card = Card {
        symbol: Symbol::Decision,
        from: "gate".into(),
        to: "state".into(),
        legs: legs_of("always | read | room | fullness | none\nif full | cut | context | flush | the kept turns").unwrap(),
    };
    let (sketch, _, _) = draw(&s, &o.bea, &karl, 0, "keep_note", &card).await;

    let none = page(&o, &o.ada_session, "").await;
    assert!(!none.contains("loop-timeline"), "no One turn box: {none}");
    assert!(
        !none.contains("<h3 id=\"turn\">"),
        "nothing selected, no turn: {none}"
    );

    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/assemble", o.karl),
        Some("version=0&order=put_turn%0Acheck_room".to_owned()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    for session in [&o.ada_session, &cara_session] {
        let whole = page(&o, session, "").await;
        assert!(
            !whole.contains("loop-timeline"),
            "assembled, no One turn box: {whole}"
        );
        assert!(!whole.contains("<h3 id=\"turn\">"), "{whole}");
        let one = page(&o, session, &format!("?object={}", room.object_id)).await;
        let t = turn(&one);
        assert!(t.contains("check_room's legs leave"), "{t}");
        assert!(t.contains(A_TEMPLATE), "{t}");
        assert_eq!(
            rows(t),
            [
                OPENS.to_owned(),
                "always: fullness / loop.ask / none".to_owned(),
                CLOSES.to_owned()
            ]
        );
        assert!(!t.contains(&put.name), "{t}");
    }

    let drawn = page(&o, &o.ada_session, &format!("?object={sketch}")).await;
    let t = turn(&drawn);
    assert!(t.contains("keep_note's legs leave"), "{t}");
    assert_eq!(
        rows(t),
        [
            OPENS.to_owned(),
            "always: fullness / loop.ask / none".to_owned(),
            "if full: flush / flush, or its refusal; then loop.ask / the kept turns".to_owned(),
            CLOSES.to_owned(),
        ]
    );
}

/// **A mark in a panel's cell wraps inside the right column** (the
/// Planner's browser check of 2026-12-04, where a drawn card's "no code
/// yet" line ran past the column behind a scrollbar): the stylesheet lets
/// a status, an absence or a pill in a panel's cell break its line.
///
/// Perturbation: drop the rule, and the mark keeps every pill's `nowrap`.
#[test]
fn a_mark_in_a_panels_cell_wraps_inside_the_column() {
    let css = include_str!("../assets/surfaces/instrument.css");
    assert!(
        css.contains(
            ".loop-box td .status, .loop-box td .absent, .loop-box td .pill { white-space: normal;"
        ),
        "the panel's marks wrap"
    );
}
