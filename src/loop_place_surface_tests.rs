//! conforms: web-a-move-on-the-board-is-a-place-the-layout-takes
//!
//! **A move on the Loop page's board** (Spec 6.3; act J3, child 2), against
//! the real router with Claude Code's switch off: a move sent through htmx
//! answered 204 and from any other client 303, the board then drawing the
//! item at its place with a line from each end it declares; the script's
//! hooks, an operator's alone; and the move's refusals in a save's order,
//! a grant refusal one record and every other none.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_sketch_tests::{card, draw};
use crate::surfaces::loop_place::{NOT_ON_BOARD, NOT_THE_PLACE_FORM};
use crate::verbs_tests::{Operated, operated, send_hx};

/// The grid page for `session`, decoded.
async fn grid(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The move's address on karl.
fn place_uri(o: &Operated) -> String {
    format!("/agents/{}/loop/place", o.karl)
}

/// Every audit record whose target is a move, oldest first: its person
/// and its refusal.
async fn place_records(o: &Operated) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT person_id, refusal FROM audit WHERE target_kind = 'place' ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// The opening tag of the row named `name` on a page.
fn row_tag<'p>(page: &'p str, name: &str) -> &'p str {
    let at = page
        .find(&format!("data-name=\"{name}\""))
        .unwrap_or_else(|| panic!("the row {name}: {page}"));
    let from = page[..at].rfind("<a ").unwrap();
    let to = at + page[at..].find('>').unwrap();
    &page[from..=to]
}

/// **A move places the item, and the board draws it there**: sent through
/// htmx, as the script sends it, a move answers 204; from any other client
/// 303 to the board. The board then draws the drawn card's symbol at its
/// place, with a line from the gate's side to it and from it to the
/// decoder's, the gate and the decoder being the ends its card declares.
///
/// Perturbations: draw a placed row on its fixed row, and its centre is
/// not its place; answer htmx 303, and the script's move is not 204.
#[tokio::test]
async fn a_move_places_the_item_and_the_board_draws_it_there() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let before = grid(&o, &o.bea_session).await;
    assert!(
        !row_tag(&before, "put_turn").contains("data-x=\"640\""),
        "{before}"
    );

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("name", "put_turn"), ("x", "640"), ("y", "300")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session).await;
    let tag = row_tag(&page, "put_turn");
    assert!(tag.contains("data-x=\"640\" data-y=\"300\""), "{tag}");
    // The legs: from the gate's side, x 120 at the parts' middle, to the
    // symbol's facing side, then from its other side to the decoder's.
    let at = page.find(tag).unwrap();
    let row = &page[at..at + page[at..].find("</a>").unwrap()];
    assert!(row.contains("<path class=\"leg\" d=\"M120 "), "{row}");
    assert!(row.contains(" L"), "{row}");
    assert!(row.contains("marker-end=\"url(#arrow)\""), "{row}");

    let (status, headers, body) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("name", "put_turn"), ("x", "700"), ("y", "320")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers.get(axum::http::header::LOCATION).unwrap(),
        &format!("/agents/{}/loop#board", o.karl)
    );
    let page = grid(&o, &o.bea_session).await;
    assert!(
        row_tag(&page, "put_turn").contains("data-x=\"700\" data-y=\"320\""),
        "the latest move stands: {page}"
    );
    assert_eq!(place_records(&o).await.len(), 4, "two firsts, two outcomes");
}

/// **The script's hooks are an operator's alone**: the drawing names where
/// a move is sent and the page's own address for a person holding
/// `operator`, and not for an observer; every page marks the ends the
/// board draws and each row's name and centre.
///
/// Perturbation: name the move's address whatever the grant, and the
/// observer's drawing carries it.
#[tokio::test]
async fn the_boards_hooks_for_a_move_are_an_operators_alone() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let hook = format!(
        "data-place=\"/agents/{k}/loop/place\" data-wires=\"/agents/{k}/loop/wires\" data-remove=\"/agents/{k}/loop/remove\" data-undo=\"/agents/{k}/loop/undo\" data-page=\"/agents/{k}/loop\"",
        k = o.karl
    );
    let page = grid(&o, &o.bea_session).await;
    assert!(page.contains(&hook), "{page}");
    for end in ["gate", "decoder", "state", "trace"] {
        assert!(
            page.contains(&format!("<g data-end=\"{end}\">")),
            "{end}: {page}"
        );
    }
    assert!(row_tag(&page, "put_turn").contains("data-y=\""), "{page}");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = grid(&o, &cara_session).await;
    assert!(!page.contains("data-place="), "{page}");
    // **Nor the editor's** (child 4 of the board as the business
    // process): no write's address and no port to drag a wire from.
    for hook in ["data-wires=", "data-remove=", "data-undo=", "data-port="] {
        assert!(!page.contains(hook), "{hook}: {page}");
    }
    assert!(
        !page.contains("data-draw="),
        "no piece to draw with: {page}"
    );
    assert!(page.contains("<g data-end=\"gate\">"), "{page}");
}

/// **A move's refusals take a save's order**: a malformed form is 400 with
/// no record; an observer is 403 and a person without a grant 404 as an
/// unknown agent, each one refusal record; a name nothing on the board
/// bears is 422 with no record; nothing is placed.
///
/// Perturbations: drop the route's `operator` check, and the observer is
/// refused only inside the move's transaction, with no refusal record; drop
/// the route's check of the name, and the refusal leaves a record.
#[tokio::test]
async fn a_move_without_operator_is_refused_with_one_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let moved = form(&[("name", "put_turn"), ("x", "10"), ("y", "10")]);
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some("name=put_turn&x=1".to_owned()),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::BAD_REQUEST, NOT_THE_PLACE_FORM)
    );
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("name", "nothing_here"), ("x", "10"), ("y", "10")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, NOT_ON_BOARD)
    );
    assert!(place_records(&o).await.is_empty(), "no record for either");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(moved.clone()),
        &cara_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, stranger) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(moved.clone()),
        &dan_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, unknown) = send_as(
        &o.rig.app,
        "POST",
        "/agents/ag-ffffffffffffffff/loop/place",
        Some(moved),
        &dan_session,
    )
    .await;
    assert_eq!(stranger, unknown, "identical to an unknown agent's answer");
    let records = place_records(&o).await;
    let who: Vec<_> = records.iter().map(|r| r.0.clone().unwrap()).collect();
    assert_eq!(who, [cara, dan.clone(), dan]);
    assert!(records.iter().all(|r| r.1.is_some()), "{records:?}");
    assert!(s.places(&karl).await.unwrap().is_empty());
}
