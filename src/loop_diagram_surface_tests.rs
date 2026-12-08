//! conforms: web-a-wire-joins-two-standing-ends-of-the-drawing
//! conforms: web-a-removal-is-a-recorded-act-never-a-deletion
//! conforms: web-an-undo-reverses-the-persons-own-last-act
//!
//! **The loop's drawing as records on the Loop page** (Spec 6.3; the board
//! as the agent's business process, child 3), against the real router with
//! Claude Code's switch off: a wire added and removed through Details, a
//! drawn card removed leaving the board and its undo bringing it back, a
//! removed object's step saying so, the latest acts listed, and each
//! route's refusals in a save's order, a grant refusal one record and every
//! other none.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_object::NewObject;
use crate::store::loop_object_tests::save;
use crate::store::loop_sketch_tests::{card, draw};
use crate::surfaces::loop_diagram::{END_NOT_STANDING, NOT_THE_WIRE_FORM, NOTHING_TO_UNDO};
use crate::verbs_tests::{Operated, operated, send_hx};

/// The grid page for `session`, a query after `?` where given, decoded.
async fn grid(o: &Operated, session: &str, query: &str) -> String {
    let uri = if query.is_empty() {
        format!("/agents/{}/loop", o.karl)
    } else {
        format!("/agents/{}/loop?{query}", o.karl)
    };
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The selected step's wiring box on a page.
fn wiring_of(page: &str) -> &str {
    let at = page
        .find("id=\"wiring\"")
        .unwrap_or_else(|| panic!("the wiring: {page}"));
    &page[at..at + page[at..].find("</details>").unwrap()]
}

/// A route's address on karl: `wires`, `remove` or `undo`.
fn uri(o: &Operated, route: &str) -> String {
    format!("/agents/{}/loop/{route}", o.karl)
}

/// Every audit record whose target is one of the drawing's, oldest first:
/// its kind, its person and its refusal.
async fn records(o: &Operated) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT target_kind, person_id, refusal FROM audit \
         WHERE target_kind IN ('wire', 'removal', 'undo') ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **A wire is added and removed through Details, and the latest acts are
/// listed**: a drawn card selected offers a wire from it to a select of the
/// standing steps and turn ends, and its removal; the wire, once added
/// through htmx (204), is listed at both its steps with its label and a
/// form removing it; removed from a plain form (303 to the board), it
/// leaves the list; with nothing selected the latest acts stand under the
/// objects, newest first, with who.
///
/// Perturbation: answer htmx 303, and the wire's addition is not 204.
#[tokio::test]
async fn a_wire_is_added_and_removed_through_details() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let heads = s.sketch_heads(&karl).await.unwrap();
    let check = heads.iter().find(|k| k.name == "check_room").unwrap();
    let page = grid(&o, &o.bea_session, &format!("object={}", check.sketch_id)).await;
    let wiring = wiring_of(&page);
    assert!(
        wiring.contains("<option value=\"turn-ends\">turn ends</option>"),
        "{wiring}"
    );
    assert!(
        wiring.contains("<option value=\"put_turn\">put_turn</option>"),
        "{wiring}"
    );
    assert!(
        !wiring.contains("<option value=\"check_room\">"),
        "no wire to itself: {wiring}"
    );
    assert!(wiring.contains("Remove this step"), "{wiring}");

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(form(&[
            ("from", "check_room"),
            ("to", "put_turn"),
            ("label", "yes"),
        ])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let wire = s.wires(&karl).await.unwrap().remove(0);
    let page = grid(&o, &o.bea_session, &format!("object={}", check.sketch_id)).await;
    assert!(page.contains("check_room to put_turn"), "{page}");
    assert!(page.contains("<span class=\"pill\">yes</span>"), "{page}");
    assert!(
        page.contains(&format!("name=\"target\" value=\"{}\"", wire.wire_id)),
        "{page}"
    );

    let (status, headers, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "wire"), ("target", &wire.wire_id)])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers.get(axum::http::header::LOCATION).unwrap(),
        &format!("/agents/{}/loop#board", o.karl)
    );
    assert!(s.wires(&karl).await.unwrap().is_empty());

    let page = grid(&o, &o.bea_session, "").await;
    let at = page.find("id=\"history\"").expect("the latest acts");
    let history = &page[at..at + page[at..].find("</details>").unwrap()];
    let removed = history.find("removed wire check_room to put_turn").unwrap();
    let wired = history.find("wired check_room to put_turn (yes)").unwrap();
    assert!(removed < wired, "newest first: {history}");
    assert!(history.contains("by bea"), "{history}");
    assert!(page.contains("Undo my last act"), "{page}");
}

/// **A removed drawn card leaves the board, and undo brings it back**: the
/// step removed from its Details form is gone from the board's rows and
/// the objects list; "Undo my last act" restores it; a removed step an
/// object bears stays on the board, its Details saying its step was
/// removed and its code kept.
///
/// Perturbation: let the drawn cards' read ignore removals, and the removed
/// card's row stays on the board.
#[tokio::test]
async fn a_removed_drawn_card_leaves_the_board_and_undo_restores_it() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    assert!(
        grid(&o, &o.bea_session, "")
            .await
            .contains("data-name=\"put_turn\"")
    );

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "step"), ("target", "put_turn")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    assert!(!page.contains("data-name=\"put_turn\""), "{page}");
    assert!(
        page.contains("removed step put_turn"),
        "the act stays in the history: {page}"
    );

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "undo"),
        Some(String::new()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    assert!(page.contains("data-name=\"put_turn\""), "restored: {page}");
    assert!(page.contains("restored step put_turn, an undo"), "{page}");

    // An object's step removed: its row stays, its Details says so.
    let kept = card("none");
    let object = NewObject {
        name: "check_room",
        card: &kept,
        python: "def check_room(board, text):\n    return None\n",
        test: "import check_room\n",
        prompt_sha256: None,
    };
    let (object_id, _, _) = save(&s, &o.bea, &karl, 0, &object).await;
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "step"), ("target", "check_room")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, &format!("object={object_id}")).await;
    assert!(
        page.contains("data-name=\"check_room\""),
        "code stays: {page}"
    );
    assert!(page.contains("step removed: code no step drew"), "{page}");
}

/// **The drawing's refusals take a save's order**: a malformed form is 400
/// with no record; a wire to an end no step bears is 422 with no record;
/// an undo with no act is 422 with no record; an observer is 403 and a
/// person without a grant 404 as an unknown agent, each one refusal
/// record; the observer's Details offers no form; nothing is written.
///
/// Perturbations: drop the route's `operator` check, and the observer's
/// undo is answered as having no act to undo (422, not 403), the wire and
/// the removal refused only inside their transactions; drop the route's
/// check of the ends, and the refused wire leaves a record.
#[tokio::test]
async fn the_drawings_routes_refuse_in_a_saves_order() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "undo"),
        Some(String::new()),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, NOTHING_TO_UNDO)
    );
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some("from=turn-in&to=put_turn".to_owned()),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::BAD_REQUEST, NOT_THE_WIRE_FORM)
    );
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(form(&[
            ("from", "put_turn"),
            ("to", "nothing_here"),
            ("label", ""),
        ])),
        &o.bea_session,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, END_NOT_STANDING)
    );
    assert!(records(&o).await.is_empty(), "no record for any");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let wired = form(&[("from", "turn-in"), ("to", "put_turn"), ("label", "")]);
    let removal = form(&[("kind", "step"), ("target", "put_turn")]);
    for (route, body) in [
        ("wires", &wired),
        ("remove", &removal),
        ("undo", &String::new()),
    ] {
        let (status, _, _) = send_as(
            &o.rig.app,
            "POST",
            &uri(&o, route),
            Some(body.clone()),
            &cara_session,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{route}");
    }
    let (status, _, stranger) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(wired.clone()),
        &dan_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, unknown) = send_as(
        &o.rig.app,
        "POST",
        "/agents/ag-ffffffffffffffff/loop/wires",
        Some(wired),
        &dan_session,
    )
    .await;
    assert_eq!(stranger, unknown, "identical to an unknown agent's answer");
    let got = records(&o).await;
    let who: Vec<_> = got.iter().map(|r| r.1.clone().unwrap()).collect();
    assert_eq!(who, [cara.clone(), cara.clone(), cara, dan.clone(), dan]);
    let kinds: Vec<_> = got.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(kinds, ["wire", "removal", "undo", "wire", "wire"]);
    assert!(got.iter().all(|r| r.2.is_some()), "{got:?}");
    assert!(s.wires(&karl).await.unwrap().is_empty());
    assert!(s.removed_steps(&karl).await.unwrap().is_empty());

    let heads = s.sketch_heads(&karl).await.unwrap();
    let page = grid(&o, &cara_session, &format!("object={}", heads[0].sketch_id)).await;
    let _ = wiring_of(&page);
    for form_action in ["/loop/wires\"", "/loop/remove\"", "/loop/undo\""] {
        assert!(!page.contains(form_action), "{form_action}: {page}");
    }
}

/// **A wire to a removed step leaves Details as it leaves the board**
/// (CodeRabbit on #370): a wire from check_room to put_turn is listed in
/// check_room's Details and selected by its `bw-` identity; once put_turn
/// is removed, check_room's Details lists no wire and the wire's address
/// selects nothing; the undo brings both back. A wire from turn in
/// straight to turn ends is refused 400 with no record.
///
/// Perturbations: list every wire of the step, and the removed step's wire
/// stays in Details; select any standing wire, and its Contract card
/// stands; drop the end rule, and the wire past every step is written.
#[tokio::test]
async fn a_wire_to_a_removed_step_leaves_details() {
    use crate::surfaces::loop_grid::PANEL_NOT_ON_BOARD;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(form(&[
            ("from", "check_room"),
            ("to", "put_turn"),
            ("label", ""),
        ])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let wire = s.wires(&karl).await.unwrap().remove(0);
    let check = s
        .sketch_heads(&karl)
        .await
        .unwrap()
        .into_iter()
        .find(|k| k.name == "check_room")
        .unwrap();
    let listed = |page: &str| {
        wiring_of(page).contains(&format!("name=\"target\" value=\"{}\"", wire.wire_id))
    };
    let picked = format!("object={}", check.sketch_id);
    let selected = format!("wire={}", wire.wire_id);
    assert!(listed(&grid(&o, &o.bea_session, &picked).await));
    assert!(
        !grid(&o, &o.bea_session, &selected)
            .await
            .contains(PANEL_NOT_ON_BOARD)
    );

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "step"), ("target", "put_turn")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, &picked).await;
    assert!(!listed(&page), "{}", wiring_of(&page));
    let page = grid(&o, &o.bea_session, &selected).await;
    assert!(page.contains(PANEL_NOT_ON_BOARD), "{page}");

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "undo"),
        Some(String::new()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(listed(&grid(&o, &o.bea_session, &picked).await));

    let before = records(&o).await.len();
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(form(&[
            ("from", "turn-in"),
            ("to", "turn-ends"),
            ("label", ""),
        ])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body, crate::store::loop_diagram::WIRE_PAST_EVERY_STEP);
    assert_eq!(records(&o).await.len(), before, "no record");
    assert_eq!(s.wires(&karl).await.unwrap().len(), 1);
}
