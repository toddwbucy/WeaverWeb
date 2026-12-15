//! conforms: web-a-move-on-the-board-is-a-place-the-layout-takes
//! conforms: web-a-fixture-is-moved-as-a-step-is
//! conforms: web-a-fixed-piece-carries-no-move-form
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
use crate::surfaces::loop_place::{NOT_A_FIXTURE, NOT_ON_BOARD, NOT_THE_PLACE_FORM};
use crate::verbs_tests::{Operated, operated, send_hx};

/// The grid page for `session`, decoded.
async fn grid(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop?board=open", o.karl),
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
        &format!("/agents/{}/loop?board=open#board", o.karl)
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
    for end in ["gate", "decoder", "tee", "state"] {
        assert!(
            page.contains(&format!("<g data-end=\"{end}\">")),
            "{end}: {page}"
        );
    }
    assert!(!page.contains("<g data-end=\"trace\">"), "{page}");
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

/// The opening tag of the fixture `word` on a page.
fn fixture_tag<'p>(page: &'p str, word: &str) -> &'p str {
    let at = page
        .find(&format!("data-fixture=\"{word}\""))
        .unwrap_or_else(|| panic!("the fixture {word}: {page}"));
    let from = page[..at].rfind("<a ").unwrap();
    let to = at + page[at..].find('>').unwrap();
    &page[from..=to]
}

/// **A fixed piece is moved as a step is, and its lines follow** (child 8
/// of the board as the agent's business process; the board as the
/// harness): an operator's move of the SPU, named under `fixture`, answers
/// 204 through htmx; the board then draws the SPU centred at its place,
/// its ports with it. **A retired word is refused**: a move naming the
/// harness, or an old connector, is 400 with no record, and a place stored
/// for one before this act stays in the record, unread. A fixed piece's
/// place is kept apart from a step's of the same word, audited as a move,
/// said in the latest acts, and undone as a step's move is.
///
/// Perturbations: ignore a fixed piece's stored place in the layout, and
/// the SPU stands at its fixed place; read the steps' and the fixtures'
/// places together, and the step named gate moves the gate; admit the
/// nine words of the board before, and the harness's move is taken.
#[tokio::test]
async fn an_operators_move_of_a_fixture_moves_it_and_its_lines_follow() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    // **A step named `gate`, kept from before the rule that refuses the
    // name** (CodeRabbit on #384, round 5): a row as the save wrote one
    // then, still moved as any step.
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    sqlx::query(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), agent_id, 'gate', 1, card, card_sha256, saved_by \
         FROM loop_sketch WHERE agent_id = $1 AND name = 'put_turn'",
    )
    .bind(karl.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    let before = grid(&o, &o.bea_session).await;
    assert!(
        !fixture_tag(&before, "spu").contains("data-x=\"1400\""),
        "{before}"
    );
    for retired in ["harness", "residency", "decoder", "classify", "ste100"] {
        let (status, _, body) = send_hx(
            &o.rig.app,
            "POST",
            &place_uri(&o),
            Some(form(&[("fixture", retired), ("x", "1400"), ("y", "300")])),
            &o.bea_session,
        )
        .await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::BAD_REQUEST, NOT_A_FIXTURE),
            "{retired}"
        );
    }
    assert!(place_records(&o).await.is_empty(), "no record");
    // **A place stored before this act stays, unread**: migration 0062
    // still admits the harness's word in the record.
    sqlx::query(
        "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by, kind) \
         VALUES ('bp-00000000000000aa', $1, 'harness', 1400, 300, $2, 'fixture')",
    )
    .bind(o.karl.as_str())
    .bind(o.bea.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    let kept = grid(&o, &o.bea_session).await;
    assert!(!kept.contains("data-fixture=\"harness\""), "{kept}");

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("fixture", "spu"), ("x", "1400"), ("y", "300")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session).await;
    let tag = fixture_tag(&page, "spu");
    assert!(tag.contains("data-x=\"1400\" data-y=\"300\""), "{tag}");
    // **Its ports follow**: the SPU, 300 wide, centred at x 1400, from
    // 1250; each port's round connector on its left side (the operator's
    // walk of 2026-12-08).
    assert!(page.contains("<rect class=\"part\" x=\"1250\""), "{page}");
    assert!(
        page.contains("<circle class=\"connector\" cx=\"1250\""),
        "{page}"
    );
    assert!(
        page.contains("<circle class=\"connector dormant\" cx=\"1250\""),
        "{page}"
    );

    // **A step of the same word is kept apart**: the step named gate moves
    // the step, and the gate stays where it stood.
    let gate_before = fixture_tag(&page, "gate").to_owned();
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("name", "gate"), ("x", "500"), ("y", "500")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session).await;
    assert_eq!(fixture_tag(&page, "gate"), gate_before);
    assert!(row_tag(&page, "gate").contains("data-x=\"500\" data-y=\"500\""));
    let steps = s.places(&karl).await.unwrap();
    let fixtures = s.fixture_places(&karl).await.unwrap();
    assert_eq!(
        steps
            .iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        [("gate", 500, 500)]
    );
    assert_eq!(
        fixtures
            .iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        [("harness", 1400, 300), ("spu", 1400, 300)]
    );

    // **Audited and said as a move, and undone as one**: a second move of
    // the SPU, then the person's undo, brings it back to the first.
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("fixture", "spu"), ("x", "1500"), ("y", "320")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let acts = s.history(&karl, 10).await.unwrap();
    assert!(
        acts.iter()
            .any(|a| a.what == "moved the fixture spu to 1500,320"),
        "{:?}",
        acts.iter().map(|a| &a.what).collect::<Vec<_>>()
    );
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/undo", o.karl),
        Some(String::new()),
        &o.bea_session,
    )
    .await;
    assert!(
        status.is_success() || status == StatusCode::SEE_OTHER,
        "{status}: {body}"
    );
    let page = grid(&o, &o.bea_session).await;
    assert!(
        fixture_tag(&page, "spu").contains("data-x=\"1400\" data-y=\"300\""),
        "{page}"
    );
    let records: Vec<(Option<String>,)> = sqlx::query_as(
        "SELECT refusal FROM audit WHERE target_kind = 'place' AND action LIKE 'board place fixture spu at %' ORDER BY at, audit_id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert!(!records.is_empty(), "a fixture's move is audited as a move");
}

/// **An observer cannot move a fixture**: refused 403 before the agent is
/// resolved, one refusal record, and nothing placed; a word no fixture
/// bears is 400 with no record; a person holding `operator` moves it.
///
/// Perturbation: drop the route's grant check, and the observer's move
/// leaves no refusal record (the transaction's own re-check refuses it
/// later, unrecorded as a refusal).
#[tokio::test]
async fn an_observer_cannot_move_a_fixture() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let moved = form(&[("fixture", "spu"), ("x", "900"), ("y", "200")]);
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("fixture", "put_turn"), ("x", "1"), ("y", "2")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::BAD_REQUEST, NOT_A_FIXTURE)
    );
    assert!(place_records(&o).await.is_empty(), "no record");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, _) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(moved.clone()),
        &cara_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let records = place_records(&o).await;
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].0.as_deref(), Some(cara.as_str()));
    assert!(records[0].1.is_some(), "a refusal: {records:?}");
    assert!(s.fixture_places(&karl).await.unwrap().is_empty());

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(moved),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(s.fixture_places(&karl).await.unwrap().len(), 1);
}

/// **A fixed piece's card carries no move form** (the operator's walk 3 of
/// 2026-12-08: "if we need to move a piece then we just grab and move it
/// where we need it to be"): with each piece selected, bea, holding
/// `operator`, reads its one Contract card and no form posting to the move's
/// route; the drag and the arrows remain, the script's hooks on the board
/// naming the route, and a move posted as the drag posts it is kept.
///
/// Perturbation (child 4 of the board as the harness, 2026-12-08): put the
/// move form back on a piece's card, and the selected page posts to the
/// move's route.
#[tokio::test]
async fn a_fixed_piece_carries_no_move_form() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    for piece in ["gate", "spu", "tee", "state"] {
        let uri = format!("/agents/{}/loop?part={piece}", o.karl);
        let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let page = decoded(&page);
        let at = page.find("id=\"loop-contract\"").expect("Contract");
        let column = &page[at..at + page[at..].find("</aside>").unwrap()];
        assert!(column.contains("id=\"contract\""), "{piece}: {column}");
        assert!(
            !column.contains(&format!("action=\"{}\"", place_uri(&o))),
            "{piece}: no move form: {column}"
        );
        assert!(!column.contains("name=\"fixture\""), "{piece}: {column}");
        assert!(
            page.contains(&format!("data-place=\"{}\"", place_uri(&o))),
            "the drag's hook stays: {piece}"
        );
    }
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &place_uri(&o),
        Some(form(&[("fixture", "gate"), ("x", "80"), ("y", "200")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let kept = s.fixture_places(&karl).await.unwrap();
    assert_eq!(
        kept.iter()
            .map(|p| (p.name.as_str(), p.x, p.y))
            .collect::<Vec<_>>(),
        [("gate", 80, 200)]
    );
}
