//! conforms: web-the-turns-trace-template-is-the-cards-reading
//!
//! **One turn's trace template on the Loop page** (Spec 6.3; act J5): the
//! timeline under the board (the unified design's LoopWide) draws what one
//! turn leaves on the trace as the cards declare it: the assembled loop's objects' legs in
//! calling order with nothing selected, the selected object's or drawn
//! card's legs alone, and why it holds none where no loop is assembled.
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
use crate::surfaces::loop_template::{A_TEMPLATE, CLOSES, NOT_ASSEMBLED, OPENS};
use crate::verbs_tests::{Operated, operated};

/// The Loop page at `query` for `session`, decoded.
async fn page(o: &Operated, session: &str, query: &str) -> String {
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

/// The timeline on `page`: from its opening to its close, the next region
/// after the board's and before the Claude column.
fn template(page: &str) -> &str {
    let open = "<section class=\"loop-timeline\" id=\"template\"";
    let at = page.find(open).expect("the timeline");
    let board = page
        .find("<section class=\"board\" id=\"board\"")
        .expect("the board");
    let strip = page.find("id=\"strip\"").expect("the Claude column");
    assert!(
        board < at && at < strip,
        "under the board, before the Claude column"
    );
    let board_end = board + page[board..].find("</section>").unwrap();
    assert!(
        page[board_end + "</section>".len()..at].trim().is_empty(),
        "the region right after the board's: {}",
        &page[board_end..at]
    );
    let end = at + page[at..].find("</section>").unwrap();
    &page[at..end]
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

/// **The timeline under the board draws one turn's trace template**: with no loop
/// assembled, its opening and close and why it reads no leg; once the loop
/// is assembled, each object's legs in calling order, each with the events
/// the loop contract has its ask leave and what it keeps; with an object
/// selected, its legs alone; with a drawn card selected, the card's. Every
/// person who reads the page reads it, an observer too.
///
/// Perturbations: draw the assembly's objects by name, and the rows are not
/// in calling order. That a selection through the board's script takes
/// the timeline is pinned in `loop_grid_tests`.
#[tokio::test]
async fn the_timeline_under_the_board_draws_one_turns_trace_template() {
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

    let unassembled = page(&o, &o.ada_session, "").await;
    let t = template(&unassembled);
    assert!(t.contains("<h2>One turn</h2>"), "{t}");
    assert!(t.contains(NOT_ASSEMBLED) && t.contains(A_TEMPLATE), "{t}");
    assert_eq!(rows(t), [OPENS, CLOSES]);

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
        let t = template(&whole);
        assert!(t.contains("One turn of the assembled loop"), "{t}");
        assert!(t.contains("<th>object</th>"), "{t}");
        assert!(!t.contains(NOT_ASSEMBLED), "{t}");
        assert_eq!(
            rows(t),
            [
                OPENS.to_owned(),
                "put_turn / always: decode / the decode's messages and model events, its tool rounds; then loop.ask / none".to_owned(),
                "put_turn / always: end / no loop.ask: the turn's close records it / none".to_owned(),
                "check_room / always: fullness / loop.ask / none".to_owned(),
                CLOSES.to_owned(),
            ]
        );
    }

    let one = page(&o, &o.ada_session, &format!("?object={}", room.object_id)).await;
    let t = template(&one);
    assert!(t.contains("What check_room's legs leave in a turn"), "{t}");
    assert!(!t.contains("<th>object</th>"), "{t}");
    assert_eq!(
        rows(t),
        [
            OPENS.to_owned(),
            "always: fullness / loop.ask / none".to_owned(),
            CLOSES.to_owned()
        ]
    );
    assert!(!t.contains(&put.name), "{t}");

    let drawn = page(&o, &o.ada_session, &format!("?object={sketch}")).await;
    let t = template(&drawn);
    assert!(t.contains("What keep_note's legs leave in a turn"), "{t}");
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
