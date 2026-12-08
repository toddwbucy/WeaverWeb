//! conforms: web-a-saved-wire-is-drawn-and-a-removed-one-is-not
//! conforms: web-the-drawing-form-stands-with-a-drawing-in-hand
//! conforms: web-each-editor-act-has-a-keyboard-path
//! conforms: web-the-pieces-hold-the-loops-symbols-alone
//! conforms: web-a-card-dropped-on-the-board-is-saved-at-its-place
//! conforms: web-a-flow-symbol-looks-and-acts-a-button
//!
//! **The board's editor on the Loop page** (Spec 6.3; the board as the
//! agent's business process, child 4), against the real router: the saved
//! wires drawn on the board and a removed one or a removed step's not; a
//! drawn card saved with the place a symbol was dropped at; the pieces
//! holding the loop's symbols and no fixture; and each act of the editor's
//! script with its keyboard path and its write to the drawing's own route,
//! read as written, since no runtime runs the module here.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as};
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::loop_sketch_tests::{card, draw};
use crate::surfaces::loop_board::WIRED_SAID;
use crate::surfaces::loop_sketch::NOT_THE_SKETCH_FORM;
use crate::verbs_tests::{Operated, operated, send_hx};

/// The board's script, as the server serves it.
const BOARD_JS: &str = include_str!("../assets/surfaces/board.js");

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

/// The board's drawing on a page.
fn board_of(page: &str) -> &str {
    let mark = page
        .find("preserveAspectRatio=\"xMidYMid meet\"")
        .unwrap_or_else(|| panic!("the board: {page}"));
    let at = page[..mark].rfind("<svg").unwrap();
    &page[at..at + page[at..].find("</svg>").unwrap()]
}

/// A route's address on karl: `wires`, `remove` or `sketches`.
fn uri(o: &Operated, route: &str) -> String {
    format!("/agents/{}/loop/{route}", o.karl)
}

/// **A saved wire is drawn, and a removed one is not**: two wires added,
/// turn in to a step and that step to another with a way out's label, are
/// each drawn on the board as a line with its arrow and its words, the
/// label at its middle; the wired steps say their wires are drawn, no
/// longer their card's ends; a removed wire leaves the board, and so does
/// a wire whose step was removed; each step carries a port where a drag
/// starts a wire, and the gate one for turn in.
///
/// Perturbation: let the wires' read keep removed wires, and the removed
/// wire is still drawn.
#[tokio::test]
async fn a_saved_wire_is_drawn_and_a_removed_one_is_not() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    for (from, to, label) in [
        ("turn-in", "check_room", ""),
        ("check_room", "put_turn", "yes"),
    ] {
        let (status, _, body) = send_hx(
            &o.rig.app,
            "POST",
            &uri(&o, "wires"),
            Some(form(&[("from", from), ("to", to), ("label", label)])),
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let page = grid(&o, &o.bea_session, "").await;
    let board = board_of(&page);
    assert_eq!(board.matches("<path class=\"wire\"").count(), 2, "{board}");
    for mark in [
        "aria-label=\"a wire from turn in to check_room\"",
        "aria-label=\"a wire from check_room to put_turn, its way out yes\"",
        ">yes</text>",
        &format!(">{WIRED_SAID}</text>"),
        "no code yet, its wires drawn\"",
        "data-port=\"turn-in\"",
        "data-port=\"check_room\"",
        "data-port=\"put_turn\"",
    ] {
        assert!(board.contains(mark), "{mark}: {board}");
    }

    let labelled = s
        .wires(&karl)
        .await
        .unwrap()
        .into_iter()
        .find(|w| w.from == "check_room")
        .unwrap();
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "wire"), ("target", &labelled.wire_id)])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    let board = board_of(&page);
    assert_eq!(board.matches("<path class=\"wire\"").count(), 1, "{board}");
    assert!(!board.contains("its way out yes"), "{board}");
    assert!(
        board.contains("from gate to decoder, no code yet, its card's ends drawn\""),
        "put_turn's card's ends again: {board}"
    );

    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "remove"),
        Some(form(&[("kind", "step"), ("target", "check_room")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    let board = board_of(&page);
    assert!(!board.contains("<path class=\"wire\""), "{board}");
}

/// The legs a dropped card is saved with.
const LEGS: &str = "always | put | turn | decode | none\nalways | end | pass | end | none";

/// **A card dropped on the board is saved at its place**: the new card's
/// form carries the place the script filled, and the card is saved and
/// then placed there by a move of its own, drawn at that place; the form
/// with its place empty saves the card in its row and places nothing; a
/// form with one coordinate and not the other is refused with no record.
///
/// Perturbation: drop the place after the card's save, and the card stands
/// in its row.
#[tokio::test]
async fn a_card_dropped_on_the_board_is_saved_at_its_place() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let page = grid(&o, &o.bea_session, "draw=new").await;
    assert!(
        page.contains("<input type=\"hidden\" name=\"x\" value=\"\"><input type=\"hidden\" name=\"y\" value=\"\">"),
        "the new card's place: {page}"
    );
    let card_form = |name: &'static str, place: &[(&'static str, &'static str)]| {
        let mut pairs = vec![
            ("name", name),
            ("symbol", "decision"),
            ("from", "gate"),
            ("to", "decoder"),
            ("legs", LEGS),
            ("version", "0"),
        ];
        pairs.extend_from_slice(place);
        form(&pairs)
    };
    for (name, place) in [
        ("placed_card", &[("x", "400"), ("y", "336")][..]),
        ("plain_card", &[("x", ""), ("y", "")][..]),
    ] {
        let (status, _, body) = send_as(
            &o.rig.app,
            "POST",
            &uri(&o, "sketches"),
            Some(card_form(name, place)),
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{name}: {body}");
    }
    let places: Vec<(String, i32, i32)> = s
        .places(&karl)
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.x, p.y))
        .collect();
    assert_eq!(places, vec![("placed_card".to_owned(), 400, 336)]);
    let page = grid(&o, &o.bea_session, "").await;
    assert!(
        board_of(&page).contains("data-name=\"placed_card\" data-x=\"400\" data-y=\"336\""),
        "{page}"
    );

    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "sketches"),
        Some(card_form("half_card", &[("x", "400")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body, NOT_THE_SKETCH_FORM);
    assert!(
        !s.sketch_heads(&karl)
            .await
            .unwrap()
            .iter()
            .any(|k| k.name == "half_card")
    );
}

/// **The pieces hold the loop's symbols alone** (walk 2 of the look,
/// 2026-12-07): for a person holding operator, the three flow symbols are
/// the pieces a drag or the keyboard places, each a button; the platform
/// stands under them as a legend, no piece of it placeable, since nobody
/// places a fixture.
///
/// Perturbation: make the gate's legend piece a placeable one, and it
/// fails.
#[tokio::test]
async fn the_pieces_hold_the_loops_symbols_alone() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let page = grid(&o, &o.bea_session, "").await;
    let at = page.find("id=\"pieces\"").expect("the pieces");
    let pieces = &page[at..at + page[at..].find("</details>").unwrap()];
    let placeable: Vec<&str> = pieces
        .split("data-draw=\"")
        .skip(1)
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect();
    assert_eq!(placeable, ["process", "decision", "in_out"], "{pieces}");
    assert_eq!(
        pieces.matches("role=\"button\"").count(),
        3,
        "a button each: {pieces}"
    );
    let legend = &pieces[pieces
        .find("the platform, drawn as built")
        .expect("the legend")..];
    let legend = &legend[..legend.find("<label>lines</label>").expect("the lines")];
    for fixture in ["gate", "harness", "SPU", "tee", "state"] {
        assert!(
            legend.contains(&format!("</svg>{fixture}</div>")),
            "{fixture}: {legend}"
        );
    }
    assert!(!legend.contains("data-draw"), "{legend}");
    assert!(!legend.contains("role=\"button\""), "{legend}");
}

/// **Each act of the editor has a keyboard path, and writes through the
/// drawing's own route** (Spec 6.3, the editor): a symbol placed by Enter
/// on its piece, the arrows and Enter; a wire started by C on a selected
/// step, its other end picked by Tab and saved by Enter; a selected step
/// moved by the arrows; removed by Delete once confirmed; the person's last
/// act undone by Ctrl+Z; Escape stopping a placement or a wire. The wire,
/// the removal and the undo each post the values their forms in Details
/// post, to the address the drawing names for it, through the one guarded
/// write, which sends to no other address.
///
/// Perturbation: drop the C that starts a wire, and its line is missing.
#[test]
fn each_editor_act_has_a_keyboard_path() {
    for path in [
        // A symbol placed: Enter or Space on its piece starts a placement,
        // the arrows move its cursor, Enter drops it.
        "        if (event.key === \"Enter\" || event.key === \" \") {\n          event.preventDefault();\n          startPlacing(piece);",
        "placing.at = { x: placing.at.x + by[0] * GRID, y: placing.at.y + by[1] * GRID };",
        "        const { piece, at } = placing;\n        stopEditing();\n        dropAt(piece, at);",
        // A wire: C on the selected step, Tab and Shift+Tab, Enter.
        "} else if (event.key === \"c\" || event.key === \"C\") {",
        "connecting.i = (connecting.i + (event.shiftKey ? n - 1 : 1)) % n;",
        "        const { from, targets, i } = connecting;\n        stopEditing();\n        wire(from, targets[i]);",
        // A move: the arrows on the selected step, a grid step.
        "      nudge(step, by[0] * GRID, by[1] * GRID);",
        // A removal: Delete, confirmed.
        "} else if (event.key === \"Delete\") {",
        "if (sure) act(removeHref, { kind: \"step\", target: name }, `The removal of ${name}`);",
        // An undo: Ctrl+Z, but in a field being typed in.
        "if (event.key !== \"z\" && event.key !== \"Z\") return;",
        "if (event.target.closest && event.target.closest(\"input, textarea, select\")) return;",
        "act(undoHref, {}, \"The undo of your last act\");",
        // Escape stops a placement or a wire.
        "if (event.key === \"Escape\" && (placing || connecting)) {",
        // The wire's own write, with its form's values.
        "act(wiresHref, { from, to, label: \"\" }, `The wire from ${from} to ${to}`);",
        // The mouse's paths beside them: a drop from Pieces, a drag from a
        // port.
        "if (over) dropAt(piece, inDrawing(event.clientX, event.clientY));",
        "if (to && to !== end && !(end === \"turn-in\" && to === \"turn-ends\")) wire(end, to);",
        // The guarded write and its three addresses.
        "const WRITES = [wiresHref, removeHref, undoHref];",
        "if (!href || !WRITES.includes(href)) return;",
        "const wiresHref = svg.dataset.wires;",
        "const removeHref = svg.dataset.remove;",
        "const undoHref = svg.dataset.undo;",
    ] {
        assert!(BOARD_JS.contains(path), "{path}");
    }
    // **Each address is the route its form in Details posts to.**
    let template = include_str!("surfaces/templates/loop_board.html");
    assert!(
        template.contains(
            "data-wires=\"{{ wires_href }}\" data-remove=\"{{ remove_href }}\" data-undo=\"{{ undo_href }}\""
        ),
        "{template}"
    );
    let grid = include_str!("surfaces/loop_grid.rs");
    for (field, route) in [
        ("wires_href", "wires"),
        ("remove_href", "remove"),
        ("undo_href", "undo"),
    ] {
        assert!(
            grid.contains(&format!("{field}: format!(\"{{page_href}}/{route}\"),")),
            "{field}"
        );
    }
}

/// The rule of `selector` in the served stylesheet, its declarations.
fn rule<'c>(css: &'c str, selector: &str) -> &'c str {
    let head = format!("\n{selector} {{");
    let at = css
        .find(&head)
        .unwrap_or_else(|| panic!("no rule for {selector}"));
    let body = &css[at + head.len()..];
    &body[..body.find('}').unwrap()]
}

/// **The whole step is the grab target** (the Planner's headless drive of
/// 2026-12-08: the centre of a step's symbol hit another item's quiet
/// words): a step's symbol takes the pointer over its whole area, and the
/// board's quiet words, a wire's label and the chain note let it pass.
///
/// Perturbation: drop the quiet words' rule, and it fails.
#[test]
fn the_whole_step_is_the_grab_target() {
    let css = include_str!("../assets/surfaces/instrument.css");
    assert!(rule(css, "svg.flow .object .symbol").contains("pointer-events: all;"));
    let quiet = "svg.flow text.dim, svg.flow text.hold, svg.flow .wire text, svg.flow .chain-note";
    assert!(
        rule(css, quiet).contains("pointer-events: none;"),
        "{quiet}"
    );
}

/// **A flow symbol looks and acts a button** (Todd's walk of main,
/// 2026-12-08: the symbols were taken for dead): each placeable piece
/// stands raised on the panel's ground with the line's border and the
/// card's shadow, a hand over it; on hover its border is the ring's and
/// its ground lifts; at keyboard focus the ring stands round it; carried,
/// it grips; every value a token of the design system, no hue of its own;
/// and the legend's pieces, never placeable, take none of it.
///
/// Perturbation: drop the hover rule, and it fails.
#[test]
fn a_flow_symbol_looks_and_acts_a_button() {
    let css = include_str!("../assets/surfaces/instrument.css");
    let look = rule(css, ".loop-piece[data-draw]");
    for part in [
        "background: var(--panel);",
        "border-color: var(--line);",
        "box-shadow: var(--shadow-card);",
        "cursor: grab;",
    ] {
        assert!(look.contains(part), "{part}: {look}");
    }
    let hover = rule(css, ".loop-piece[data-draw]:hover");
    assert!(hover.contains("border-color: var(--ring);"), "{hover}");
    assert!(hover.contains("background: var(--raise-2);"), "{hover}");
    let focus = rule(css, ".loop-piece[data-draw]:focus-visible");
    assert!(focus.contains("outline: 2px solid var(--ring);"), "{focus}");
    assert!(rule(css, ".loop-piece[data-draw]:active").contains("cursor: grabbing;"));
    for body in [look, hover, focus] {
        assert!(
            !body.contains('#') && !body.contains("rgb"),
            "a token alone: {body}"
        );
    }
    let flat = rule(css, ".loop-piece");
    assert!(
        !flat.contains("cursor") && !flat.contains("box-shadow"),
        "{flat}"
    );
}

/// **The board's gestures keep apart and its moves build on each other**
/// (CodeRabbit on #370), pinned as the script's own lines, since the suite
/// runs no script: a press on a port starts no second wire while one is in
/// hand; a redraw waits while a wire is in hand and runs once it is let
/// go; a drop sets both ends, clearing an earlier drawing's; each node's
/// latest place sent is kept outside the nodes a redraw replaces, an arrow
/// building on it and a redraw standing the node there, dropped once
/// settled or refused; the focus follows its node through a redraw; and a
/// selection's marks are taken for wires and fixtures as for steps.
///
/// Perturbation: drop any of the lines, and its pin is red.
#[test]
fn the_boards_gestures_keep_apart() {
    for line in [
        // One wire in hand.
        "placeHref && !drawing && !wiring && held.size === 0 && !moving && event.target.closest(\"svg.flow [data-port]\");",
        // A redraw waits for the wire, and runs once it is let go.
        "      if (moving || wiring) {\n        waiting = true;\n        return;\n      }",
        "      // **A redraw held for the wire** runs now that it is let go.\n      if (waiting) {\n        waiting = false;\n        redraw();\n      }",
        // A drop sets both ends.
        "form.querySelector('input[name=\"from\"]').value = from || \"\";",
        "form.querySelector('input[name=\"to\"]').value = to || \"\";",
        // The latest place sent, kept outside the nodes.
        "const sentPlaces = new Map();",
        "    sentPlaces.set(key, sent);",
        "      if (sentPlaces.get(key) === sent) sentPlaces.delete(key);",
        "    turn.then(settled, settled);",
        "const from = sentPlaces.get(keyOf(node)) || {",
        "      for (const [key, at] of sentPlaces) {",
        "    return kept;\n  };",
        // The focus follows its node.
        "const had = document.activeElement && svg.contains(document.activeElement) ? keyOf(document.activeElement) : null;",
        "if (had !== null && lost) (nodeOf(had) || view).focus();",
        // A selection's marks for every selectable drawing.
        "svg.querySelectorAll(\"a.object, a.staged, a.wire, a[data-fixture]\")",
    ] {
        assert!(BOARD_JS.contains(line), "{line}");
    }
    assert!(
        !BOARD_JS.contains("if (from) form.querySelector"),
        "both ends set every time"
    );
}
