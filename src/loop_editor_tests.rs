//! conforms: web-a-saved-wire-is-drawn-and-a-removed-one-is-not
//! conforms: web-a-step-is-named-at-its-drop
//! conforms: web-each-editor-act-has-a-keyboard-path
//! conforms: web-pieces-hold-what-the-operator-builds
//! conforms: web-a-card-dropped-on-the-board-is-saved-at-its-place
//! conforms: web-a-flow-symbol-looks-and-acts-a-button
//!
//! **The board's editor on the Loop page** (Spec 6.3; the board as the
//! agent's business process, child 4), against the real router: the saved
//! wires drawn on the board and a removed one or a removed step's not; a
//! drawn card saved with the place a symbol was dropped at, its name typed
//! in the box beside it and a refused name writing nothing; Pieces holding
//! what the operator builds, the shapes and the kinds of wire, and no fixed
//! piece; the ends a kind of wire lights being the ones the server admits;
//! and each act of the editor's script with its keyboard path and its write
//! to the drawing's own route, read as written, since no runtime runs the
//! module here.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_object::{Card, Leg, NewObject, Symbol, fixed_piece_name};
use crate::store::loop_object_tests::save as save_object;
use crate::store::loop_sketch_tests::{card, draw};
use crate::surfaces::loop_board::WIRED_SAID;
use crate::surfaces::loop_sketch::NOT_THE_SKETCH_FORM;
use crate::verbs_tests::{Operated, operated, send_hx};

/// The board's script, as the server serves it: the entry module and each
/// module it imports, in that order (`surfaces::BOARD_MODULES`), so a line
/// is found in whichever module holds it.
const BOARD_JS: &str = concat!(
    include_str!("../assets/surfaces/board.js"),
    include_str!("../assets/surfaces/board/rules.js"),
    include_str!("../assets/surfaces/board/view.js"),
    include_str!("../assets/surfaces/board/reading.js"),
    include_str!("../assets/surfaces/board/naming.js"),
    include_str!("../assets/surfaces/board/writing.js"),
);

/// The board's wiring rules, the module the lighting's table is read from.
const RULES_JS: &str = include_str!("../assets/surfaces/board/rules.js");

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
        "aria-label=\"wire 1 from turn in to check_room\"",
        "aria-label=\"wire 2 from check_room to put_turn, its way out yes\"",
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

/// **A card dropped on the board is saved at its place**: the name box's
/// form carries the place the script fills, and the card is saved and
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
    let page = grid(&o, &o.bea_session, "").await;
    assert!(
        page.contains("<input type=\"hidden\" name=\"x\" value=\"\"><input type=\"hidden\" name=\"y\" value=\"\">"),
        "the name box's place: {page}"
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

/// The name box's form on a page, from its tag to its end.
fn name_box(page: &str) -> Option<&str> {
    let mark = page.find("class=\"name-box\"")?;
    let at = page[..mark].rfind("<form")?;
    Some(&page[at..at + page[at..].find("</form>")?])
}

/// The names of a form's fields, in order.
fn fields(form: &str) -> Vec<&str> {
    form.split(" name=\"")
        .skip(1)
        .map(|f| &f[..f.find('"').unwrap()])
        .collect()
}

/// **A step is named at its drop** (Spec 6.3; #384, round 2): the name
/// box stands over the board for an operator alone, hidden until the
/// board's script opens it, a form posting to the drawn card's route with
/// the name and the six fields the route reads, its place's two among
/// them; posted as the script fills it, the step is saved under the name
/// typed and lands at the dropped place, answered 303 to the board with
/// its Contract card selected; a refused name (a fixed piece's word, a
/// name of no Python shape) answers 400 with its sentence and writes
/// nothing, no card, no place and no record.
///
/// Perturbations: drop the place after the card's save, and the step
/// stands in its row; offer the box whatever the grant, and the
/// observer's page holds it; record a refused name before checking it,
/// and the audit grows.
#[tokio::test]
async fn a_step_is_named_at_its_drop() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let page = grid(&o, &o.bea_session, "").await;
    let form = name_box(&page).unwrap_or_else(|| panic!("the name box: {page}"));
    assert!(
        form.starts_with(&format!(
            "<form method=\"post\" action=\"/agents/{}/loop/sketches\" class=\"name-box\" hidden",
            o.karl
        )),
        "{form}"
    );
    assert_eq!(
        fields(form),
        ["name", "symbol", "from", "to", "legs", "version", "x", "y"],
        "{form}"
    );
    assert!(
        form.contains("<input type=\"text\" name=\"name\" class=\"mono\" required"),
        "{form}"
    );
    assert!(
        form.contains("<input type=\"hidden\" name=\"version\" value=\"0\">"),
        "{form}"
    );
    // The form as the script posts it: the name typed, the symbol and the
    // place filled, the rest as they stand.
    let named = |name: &'static str| {
        crate::admin_tests::form(&[
            ("name", name),
            ("symbol", "decision"),
            ("from", ""),
            ("to", ""),
            ("legs", ""),
            ("version", "0"),
            ("x", "512"),
            ("y", "208"),
        ])
    };
    let audit = || async {
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit")
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
        n
    };
    let (status, headers, body) = send_as(
        &o.rig.app,
        "POST",
        &uri(&o, "sketches"),
        Some(named("check_room")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let location = headers
        .get(axum::http::header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let prefix = format!("/agents/{}/loop?object=dr-", o.karl);
    assert!(location.starts_with(&prefix), "{location}");
    let places: Vec<(String, i32, i32)> = s
        .places(&karl)
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.name, p.x, p.y))
        .collect();
    assert_eq!(places, vec![("check_room".to_owned(), 512, 208)]);
    let id = &location
        ["/agents/".len() + o.karl.len() + "/loop?object=".len()..location.len() - "#board".len()];
    let selected = grid(&o, &o.bea_session, &format!("object={id}")).await;
    assert!(
        board_of(&selected).contains("data-name=\"check_room\" data-x=\"512\" data-y=\"208\""),
        "{selected}"
    );
    assert!(
        selected.contains("<span class=\"pill\">check_room</span>"),
        "its Contract card: {selected}"
    );

    // **A refused name writes nothing**: 400 with its sentence, no card,
    // no place and no record.
    let before = audit().await;
    // **The gate's words too** (CodeRabbit on #384, round 5): `gate`,
    // `decoder` and `trace` by the step's rule, `turn-in` and `turn-ends`
    // by an object's name's shape.
    for (name, said) in [
        ("tee", Some(fixed_piece_name("tee"))),
        ("gate", Some(fixed_piece_name("gate"))),
        ("decoder", Some(fixed_piece_name("decoder"))),
        ("trace", Some(fixed_piece_name("trace"))),
        ("turn-in", None),
        ("turn-ends", None),
        ("Check Room", None),
    ] {
        let (status, _, body) = send_as(
            &o.rig.app,
            "POST",
            &uri(&o, "sketches"),
            Some(named(name)),
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}: {body}");
        if let Some(said) = said {
            assert_eq!(body, said);
        }
        assert!(
            !s.sketch_heads(&karl)
                .await
                .unwrap()
                .iter()
                .any(|k| k.name == name),
            "{name}"
        );
    }
    assert_eq!(audit().await, before, "no record for a refused name");
    assert_eq!(s.places(&karl).await.unwrap().len(), 1, "no place");

    // **An observer is offered no box.**
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = grid(&o, &cara_session, "").await;
    assert!(name_box(&page).is_none(), "{page}");
}

/// The whole opening tag of the step link named `name` on a board.
fn step_tag<'b>(board: &'b str, name: &str) -> &'b str {
    let mark = board
        .find(&format!("data-name=\"{name}\""))
        .unwrap_or_else(|| panic!("{name}: {board}"));
    let at = board[..mark].rfind("<a ").unwrap();
    &board[at..at + board[at..].find('>').unwrap()]
}

/// **Only a standing step is an end** (CodeRabbit on #384): code no step
/// drew stays drawn, its link carrying no mark of a standing step and no
/// port; a drawn step carries both. The board's script reads the mark at
/// every end it resolves, lights, offers to Tab or starts a wire from by C,
/// and a call's "place a step first" counts only standing steps.
///
/// Perturbations: mark every drawn object as standing, and the code's link
/// carries the mark; resolve a step's end without the mark, and its pin is
/// red.
#[tokio::test]
async fn only_a_standing_step_is_an_end() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "greet", &card("none")).await;
    let lone = Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: vec![Leg {
            when: "always".into(),
            verb: "put".into(),
            noun: "turn".into(),
            ask: "decode".into(),
            keeps: "none".into(),
        }],
    };
    let object = NewObject {
        name: "lone_code",
        card: &lone,
        python: "def lone_code(board, text):\n    board.decode([])\n",
        test: "import lone_code\n",
        prompt_sha256: None,
    };
    save_object(&s, &o.bea, &karl, 0, &object).await;
    let page = grid(&o, &o.bea_session, "").await;
    let board = board_of(&page);
    assert!(
        step_tag(board, "greet").ends_with(" data-stands"),
        "{board}"
    );
    assert!(
        !step_tag(board, "lone_code").contains("data-stands"),
        "{board}"
    );
    assert!(board.contains("data-port=\"greet\""), "{board}");
    assert!(!board.contains("data-port=\"lone_code\""), "{board}");
    for line in [
        "  if (step) return step.hasAttribute(\"data-stands\") ? step.dataset.name : null;",
        "...[...svg.querySelectorAll(\"a.object[data-stands]\")].map((a) => a.dataset.name)",
        ": svg.querySelector(`a.object[data-stands][data-name=\"${CSS.escape(end)}\"]`);",
        "      if (!step.hasAttribute(\"data-stands\")) {\n        say(`No step stands at ${step.dataset.name}: a wire reaches a standing step alone.`);",
        "if (drawing.kind === \"call\" && !svg.querySelector(\"a.object[data-stands]\")) {",
    ] {
        assert!(BOARD_JS.contains(line), "{line}");
    }
}

/// **The tee takes one wire** (CodeRabbit on #384): the tee's port carries
/// the mark of its wire once its wire to state stands and none before;
/// with it marked, the board's script lights nothing for "what the tee
/// keeps" and starts no drag from the tee's port, saying where its ends
/// change, while a wire's change of ends and its removal keep their paths.
///
/// Perturbations: never mark the tee's port, and the wired page lacks the
/// mark; drop the pick's guard, and its pin is red.
#[tokio::test]
async fn the_tee_takes_one_wire() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let port = "data-port=\"tee\" data-with=\"tee\"";
    let page = grid(&o, &o.bea_session, "").await;
    assert!(board_of(&page).contains(&format!("{port} cx=")), "{page}");
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri(&o, "wires"),
        Some(form(&[("from", "tee"), ("to", "state"), ("label", "")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let page = grid(&o, &o.bea_session, "").await;
    assert!(
        board_of(&page).contains(&format!("{port} data-wired cx=")),
        "{page}"
    );
    for line in [
        "const teeWired = () => Boolean(svg.querySelector('[data-port=\"tee\"][data-wired]'));",
        "const TEE_WIRED = \"The tee has its wire: change its ends on its card.\";",
        "    if (piece.dataset.wire === \"keeps\" && teeWired()) {\n      say(TEE_WIRED);\n      return;\n    }",
        "      if (port.dataset.port === \"tee\" && teeWired()) {\n        say(TEE_WIRED);\n        return;\n      }",
    ] {
        assert!(BOARD_JS.contains(line), "{line}");
    }
}

/// **Pieces holds what the operator builds** (Spec 6.3; the board as the
/// harness, child 5, the operator's walk of 2026-12-08): for a person
/// holding operator, the three shapes and the five kinds of wire, each a
/// button, none pressed before it is picked; no fixed piece, no legend and
/// no tool; the board marks the decoder's port as an end and carries a
/// port on the tee and on state. An observer sees the same
/// pieces and no button, and the board no port.
///
/// Perturbations: put the platform's legend back, and it fails; make a
/// kind of wire a button for an observer too, and it fails.
#[tokio::test]
async fn pieces_hold_what_the_operator_builds() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let pieces_of = |page: &str| -> String {
        let at = page.find("id=\"pieces\"").expect("the pieces");
        page[at..at + page[at..].find("</details>").unwrap()].to_owned()
    };
    let named = |pieces: &str, attribute: &str| -> Vec<String> {
        pieces
            .split(&format!("{attribute}=\""))
            .skip(1)
            .map(|rest| rest[..rest.find('"').unwrap()].to_owned())
            .collect()
    };
    let page = grid(&o, &o.bea_session, "").await;
    let pieces = pieces_of(&page);
    assert_eq!(
        named(&pieces, "data-draw"),
        ["process", "decision", "in_out"],
        "{pieces}"
    );
    assert_eq!(
        named(&pieces, "data-wire"),
        ["flow", "call", "write", "read", "keeps"],
        "{pieces}"
    );
    assert_eq!(pieces.matches("role=\"button\"").count(), 8, "{pieces}");
    assert_eq!(
        pieces.matches("aria-pressed=\"false\"").count(),
        8,
        "none pressed before it is picked: {pieces}"
    );
    for word in [
        "process",
        "decision",
        "in or out",
        "a flow",
        "a call",
        "a write",
        "a read",
        "what the tee keeps",
    ] {
        assert!(
            pieces.contains(&format!("</svg>{word}</div>")),
            "{word}: {pieces}"
        );
    }
    for gone in [
        "the platform",
        "</svg>gate</div>",
        "</svg>harness</div>",
        "</svg>SPU</div>",
        "</svg>tee</div>",
        "</svg>state</div>",
        "prompt at load",
        "an object's call",
        "<label>lines</label>",
        "tool",
    ] {
        assert!(!pieces.contains(gone), "{gone}: {pieces}");
    }
    let board = board_of(&page);
    for mark in [
        "data-end=\"decoder\"",
        "data-port=\"turn-in\"",
        "data-port=\"tee\"",
        "data-port=\"state\"",
    ] {
        assert!(board.contains(mark), "{mark}: {board}");
    }

    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let observed = grid(&o, &cara_session, "").await;
    let pieces = pieces_of(&observed);
    for word in ["process", "a flow", "what the tee keeps"] {
        assert!(
            pieces.contains(&format!("</svg>{word}</div>")),
            "{word}: {pieces}"
        );
    }
    for gone in ["role=\"button\"", "data-draw", "data-wire", "aria-pressed"] {
        assert!(!pieces.contains(gone), "{gone}: {pieces}");
    }
    assert!(
        !board_of(&observed).contains("data-port"),
        "no port for an observer"
    );
}

/// **The ends a kind of wire lights are the ends the server admits** (Spec
/// 6.3; the board as the harness, child 5 over child 3's ends): the
/// script's table of each kind's from and to ends, with its two rules (no
/// wire to itself, no flow from turn in straight to turn ends), offers a
/// pair exactly where `store::loop_diagram::check_ends` admits it, and
/// names the same kind; the end a node of the drawing stands for is a
/// step's name, the gate's turn in or turn ends by the side, the decoder's
/// port, the tee or state, and nothing else.
///
/// Perturbations: let a call start at turn in, and the server refuses a
/// pair the script lights; drop the rule of turn in to turn ends, and it
/// fails.
#[test]
fn the_lit_ends_are_the_ends_the_server_admits() {
    use crate::store::loop_diagram::{WireKind, check_ends};
    for line in [
        "const roleOf = (end) => (FIXED.includes(end) ? end : \"step\");",
        "const admitsFrom = (kind, from) => KINDS[kind].from.includes(roleOf(from));",
        "export const admits = (kind, from, to) =>\n  admitsFrom(kind, from) &&\n  KINDS[kind].to.includes(roleOf(to)) &&\n  from !== to &&\n  !(from === \"turn-in\" && to === \"turn-ends\");",
        "const kindOf = (from, to) => Object.keys(KINDS).find((kind) => admits(kind, from, to)) || null;",
        // The end a node stands for.
        "  if (step) return step.hasAttribute(\"data-stands\") ? step.dataset.name : null;",
        "  if (word === \"gate\") return side === \"from\" ? \"turn-in\" : \"turn-ends\";",
        "  if (word === \"decoder\") return \"spu.decoder\";",
        "  if (word === \"tee\" || word === \"state\") return word;\n  return null;",
        // The lit ends, by the side in hand.
        "if (end && (from ? admits(kind, from, end) : admitsFrom(kind, end))) node.classList.add(\"lit\");",
    ] {
        assert!(BOARD_JS.contains(line), "{line}");
    }
    let l = lighting();
    assert_eq!(
        l.fixed,
        ["turn-in", "turn-ends", "spu.decoder", "tee", "state"],
        "the fixed ends are the store's"
    );
    for end in &l.fixed {
        assert!(
            crate::store::loop_diagram::is_fixed(end),
            "{end} is a fixed end"
        );
    }
    let ends = [
        "check_room",
        "put_turn",
        "turn-in",
        "turn-ends",
        "spu.decoder",
        "tee",
        "state",
    ];
    let mut offered_n = 0;
    for from in ends {
        for to in ends {
            let offered = l.offered(from, to);
            let admitted = check_ends(from, to);
            assert_eq!(
                offered.is_some(),
                admitted.is_ok(),
                "{from} to {to}: lit {offered:?}, the server {admitted:?}"
            );
            if let (Some(kind), Ok(admitted)) = (offered, admitted) {
                offered_n += 1;
                let named = match kind {
                    "flow" => WireKind::Flow,
                    "call" => WireKind::Call,
                    "write" => WireKind::Write,
                    "read" => WireKind::Read,
                    "keeps" => WireKind::Keeps,
                    other => panic!("no such kind {other}"),
                };
                assert_eq!(named, admitted, "{from} to {to}");
            }
        }
    }
    assert!(offered_n >= 10, "pairs were offered: {offered_n}");
}

/// **The script's table of kinds**, read from the served script: each
/// kind's from and to roles, and the fixed ends.
pub(crate) struct Lighting {
    kinds: Vec<(String, Vec<String>, Vec<String>)>,
    fixed: Vec<String>,
}

impl Lighting {
    fn role(&self, end: &str) -> String {
        if self.fixed.iter().any(|f| f == end) {
            end.to_owned()
        } else {
            "step".to_owned()
        }
    }

    /// The kind the script offers for `from` to `to`, by its `admits`.
    pub(crate) fn offered(&self, from: &str, to: &str) -> Option<&str> {
        self.kinds
            .iter()
            .find(|(_, froms, tos)| {
                froms.contains(&self.role(from))
                    && tos.contains(&self.role(to))
                    && from != to
                    && !(from == "turn-in" && to == "turn-ends")
            })
            .map(|(kind, _, _)| kind.as_str())
    }
}

/// The words of a script array, `["a", "b"]`'s inside.
fn words(list: &str) -> Vec<String> {
    list.split(',')
        .map(|w| w.trim().trim_matches('"').to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}

pub(crate) fn lighting() -> Lighting {
    let at = RULES_JS
        .find("export const KINDS = {\n")
        .expect("the kinds");
    let table = &RULES_JS[at..at + RULES_JS[at..].find("\n};").expect("its end")];
    let between = |line: &str, open: &str| -> Vec<String> {
        let rest =
            &line[line.find(open).unwrap_or_else(|| panic!("{open}: {line}")) + open.len()..];
        words(&rest[..rest.find(']').unwrap()])
    };
    let kinds = table
        .lines()
        .skip(1)
        .map(|line| {
            let line = line.trim();
            let kind = line[..line.find(':').unwrap()].to_owned();
            (kind, between(line, "from: ["), between(line, "to: ["))
        })
        .collect();
    let at = RULES_JS
        .find("export const FIXED = [")
        .expect("the fixed ends")
        + "export const FIXED = [".len();
    let fixed = words(&RULES_JS[at..at + RULES_JS[at..].find(']').unwrap()]);
    Lighting { kinds, fixed }
}

/// **The server refuses every end the lighting does not offer** (Spec
/// 6.3; the board as the harness, child 5): each pair of ends the script
/// lights for no kind, among two drawn steps, the fixed ends, the SPU
/// itself, the harness and a dashed port, posted to the wire's route as
/// the script posts it, is refused 400 with no record and nothing drawn;
/// each pair it lights is the kind the board then draws.
///
/// Perturbation: let the route take a wire from the tee to a step, and it
/// fails.
#[tokio::test]
async fn the_server_refuses_every_end_the_lighting_does_not_offer() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 1, "put_turn", &card("none")).await;
    let l = lighting();
    let ends = [
        "check_room",
        "put_turn",
        "turn-in",
        "turn-ends",
        "spu.decoder",
        "tee",
        "state",
        "spu",
        "harness",
        "spu.ste100",
    ];
    let never = ["spu", "harness", "spu.ste100"];
    let mut refused = 0;
    for from in ends {
        for to in ends {
            let lit =
                !never.contains(&from) && !never.contains(&to) && l.offered(from, to).is_some();
            if lit {
                continue;
            }
            let (status, _, body) = send_hx(
                &o.rig.app,
                "POST",
                &uri(&o, "wires"),
                Some(form(&[("from", from), ("to", to), ("label", "")])),
                &o.bea_session,
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{from} to {to}: {body}");
            refused += 1;
        }
    }
    assert!(refused >= 60, "pairs were refused: {refused}");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit WHERE target_kind = 'wire'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "no record for any refusal");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM loop_wire")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(n, 0, "nothing drawn");
}

/// **Each act of the editor has a keyboard path, and writes through the
/// drawing's own route** (Spec 6.3, the editor): a symbol placed by Enter
/// on its piece, the arrows and Enter; a wire started by C on a selected
/// step, its other end picked by Tab and saved by Enter; a selected step
/// moved by the arrows; removed by Delete once confirmed; the person's last
/// act undone by Ctrl+Z; Escape stopping a placement or a wire. A kind of
/// wire (child 5 of the board as the harness) is picked by Enter on its
/// piece and its ends taken by Enter on each, a lit end's link; a shape
/// picked is put by a click on the board; Escape lets go of a picked
/// piece. The wire, the removal and the undo each post the values their
/// forms in Contract post, to the address the drawing names for it,
/// through the one guarded write, which sends to no other address.
///
/// Perturbations: drop the C that starts a wire, and its line is missing;
/// drop Enter on a kind of wire, and its line is missing.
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
        "if (to && kindOf(end, to)) wire(end, to);",
        // A kind of wire: Enter or Space on its piece picks it, Enter on a
        // lit end (a link's click) takes it, the second posts the wire.
        "for (const piece of document.querySelectorAll(\"#pieces [data-wire]\")) {\n      piece.addEventListener(\"click\", () => pick(piece));\n      piece.addEventListener(\"keydown\", (event) => {\n        if (event.key === \"Enter\" || event.key === \" \") {\n          event.preventDefault();\n          pick(piece);",
        "if (drawing.kind) chosen(event.target.closest(\"svg.flow [data-end], svg.flow a.object\") || event.target);",
        "    letGo();\n    wire(from, end);",
        // A shape picked, then a click on the board.
        "else dropAt(drawing.piece, inDrawing(event.clientX, event.clientY));",
        // Escape lets go of a picked piece and a wire half drawn.
        "if (event.key === \"Escape\" && drawing) {\n        letGo();",
        // A shape dropped, by the keyboard or the pointer, opens the name
        // box, focused, whose Enter names it (#384, round 2).
        "    pendAt(piece.dataset.draw, piece.textContent.trim(), { x: bounded(at.x), y: bounded(at.y) });",
        "        if (event.key === \"Enter\") {\n          event.preventDefault();\n          nameIt();",
        // C reaches the decoder's port and state too.
        "const ON_BOARD = { \"turn-ends\": \"gate\", \"spu.decoder\": \"decoder\", state: \"state\" };",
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
/// each kind of wire alike (child 5 of the board as the harness); a piece
/// in hand marked by the accent's border and an inset line, and an end a
/// kind in hand may take haloed in the ring; and a flat piece, an
/// observer's, takes none of it.
///
/// Perturbations: drop the hover rule, and it fails; drop the picked
/// piece's mark, and it fails.
#[test]
fn a_flow_symbol_looks_and_acts_a_button() {
    let css = include_str!("../assets/surfaces/instrument.css");
    let look = rule(css, ".loop-piece[data-draw], .loop-piece[data-wire]");
    for part in [
        "background: var(--panel);",
        "border-color: var(--line);",
        "box-shadow: var(--shadow-card);",
        "cursor: grab;",
    ] {
        assert!(look.contains(part), "{part}: {look}");
    }
    let hover = rule(
        css,
        ".loop-piece[data-draw]:hover, .loop-piece[data-wire]:hover",
    );
    assert!(hover.contains("border-color: var(--ring);"), "{hover}");
    assert!(hover.contains("background: var(--raise-2);"), "{hover}");
    let focus = rule(
        css,
        ".loop-piece[data-draw]:focus-visible, .loop-piece[data-wire]:focus-visible",
    );
    assert!(focus.contains("outline: 2px solid var(--ring);"), "{focus}");
    assert!(rule(css, ".loop-piece[data-draw]:active").contains("cursor: grabbing;"));
    // **A piece in hand is marked**, and **a lit end ringed** (child 5 of
    // the board as the harness), not by hue alone.
    let pressed = rule(css, ".loop-piece[aria-pressed=\"true\"]");
    assert!(
        pressed.contains("border-color: var(--accent);"),
        "{pressed}"
    );
    assert!(pressed.contains("box-shadow: inset"), "{pressed}");
    assert!(rule(css, "svg.flow .lit").contains("drop-shadow"));
    for body in [look, hover, focus, pressed] {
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
/// hand; a redraw waits while a wire is in hand, or a step is pending its
/// name, and runs once it is let go; a drop puts the shape pending at its
/// place and opens the name box beside it, focused, following it through
/// a pan or a zoom, one pending step at a time; Enter names it through the
/// box's form, the box closing and the step's Contract card selected only
/// once the save is answered 2xx; a refused name keeps the box open with
/// the refusal's sentence; Escape, or the box left empty at Enter or as
/// the focus leaves, takes the pending shape away and writes nothing, never
/// while its save is in flight (#384, round 2); one piece is
/// in hand at a time, a click on the board with one in hand being its own,
/// and the lit ends stand through a redraw and a selection; each node's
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
        // A redraw waits for the wire, and runs once it is let go: its wait
        // in `board/reading.js`, what it waits for in `board.js`.
        "      if (busy()) {\n        heldQuiet = !owed;\n        hold();\n        return;\n      }",
        "busy: () => moving || wiring || pending() || placing !== null || connecting !== null,",
        "    hold: () => {\n      waiting = true;\n    },",
        "      // **A redraw held for the wire** runs now that it is let go.\n      if (waiting) {\n        waiting = false;\n        redraw();\n      }",
        // **The name typed at the drop** (#384, round 2). The pending
        // shape, drawn on the board and held through a redraw.
        "    node.setAttribute(\"class\", \"pending-step\");",
        "    svg.append(node);\n    naming = { symbol, at, node, saving: false };",
        // One pending step at a time.
        "    if (naming && !unname()) {",
        // The box opened beside it, focused, and following it.
        "    nameForm.hidden = false;\n    boxAt();\n    nameField.focus();",
        "    if (pending()) boxAt();",
        // The view calls back once it has drawn (`board/view.js`), so the
        // name box follows its step through a pan or a zoom.
        "    if (readout) readout.textContent = `${Math.round(scale() * 100)}%`;\n    drawn();",
        // Enter names it.
        "        if (event.key === \"Enter\") {\n          event.preventDefault();\n          nameIt();",
        // Escape takes it away, never during its save.
        "        } else if (event.key === \"Escape\") {\n          event.preventDefault();\n          event.stopPropagation();\n          if (unname()) {",
        "  const unname = () => {\n    if (!naming || naming.saving) return false;\n    naming.node.remove();",
        // Empty at Enter, or as the focus leaves, takes it away.
        "    if (!name) {\n      unname();",
        "        if (!document.hasFocus() || nameField.value.trim()) return;\n        if (unname()) say(\"\");",
        // Saved: closed, its card selected, the board redrawn.
        "    if (status >= 200 && status < 300) {\n      unname();",
        "      await select(here + (talk ? `${object ? \"&\" : \"?\"}strip=talk` : \"\"));\n      redraw();",
        // Refused: the box stays open with the refusal's sentence.
        "    nameSaid.textContent = status === 409 ? TAKEN : status === 0 ? NOT_SENT : answer.responseText.trim();\n    nameField.focus();",
        // A redraw held for the pending step runs once it is gone.
        // The pending step taken away runs a redraw held for it: the call in
        // `board/naming.js`, what it runs in `board.js`.
        "    nameSaid.textContent = \"\";\n    released();\n    return true;",
        "    released: () => {\n      if (waiting) {\n        waiting = false;\n        redraw();\n      }\n    },",
        // One piece in hand: a pick lets the last go, and a piece picked
        // again is let go.
        "    stopEditing();\n    letGo();\n    const words = piece.textContent.trim();",
        "    if (drawing && drawing.piece === piece) {\n      letGo();",
        // A click on the board with a piece in hand is the piece's, never a
        // selection or a link followed.
        "    if (drawing && view.contains(event.target)) {\n      event.preventDefault();",
        // The lit ends stand through a redraw and a selection.
        "      // **The lit ends stand through a redraw**, on the new drawing.\n      light();",
        "    // **The lit ends stand through a selection**, whose marks replace a\n    // step's class.\n    light();",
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
        // A fixed piece's own marks move with it, and a drag from its port
        // starts where the port is drawn (CodeRabbit on #384).
        "    for (const one of [node, ...marks]) {",
        "const shift = owner ? shiftOf(owner) : { x: 0, y: 0 };",
        // A port clicked with a kind in hand is its end, the gate's by the
        // side asked (CodeRabbit on #384).
        "const port = node.closest(\"svg.flow [data-port]\");",
        "if (said === \"turn-in\") return side === \"from\" ? \"turn-in\" : \"turn-ends\";",
        // A fixed piece's link taken from the keyboard is its end; a dashed
        // port carries none (CodeRabbit on #384).
        "node.querySelector(\":scope > [data-end]\")",
        // A fold made while a selection's read was in flight stands, and
        // Details' own fold is the selection's (CodeRabbit on #384).
        "c !== \"fold-details\" && before.has(c) !== now.has(c) ? now.has(c) : fresh.has(c),",
        "take(page, classesBefore);",
        // A call picked with no step standing says to place one (the
        // operator's walk of 2026-12-08).
        "if (drawing.kind === \"call\" && !svg.querySelector(\"a.object[data-stands]\")) {\n      say(\"place a step first: a call runs from a step to the decoder\");",
    ] {
        assert!(BOARD_JS.contains(line), "{line}");
    }
    // **Each fixed piece's marks name it** (CodeRabbit on #384): the SPU's
    // port links, the gate's, the tee's and state's ports.
    let template = include_str!("surfaces/templates/loop_board.html");
    for mark in [
        "aria-label=\"{{ link.aria }}\" data-with=\"spu\">",
        "data-port=\"turn-in\" data-with=\"gate\"",
        "data-port=\"tee\" data-with=\"tee\"",
        "data-port=\"state\" data-with=\"state\"",
    ] {
        assert!(template.contains(mark), "{mark}");
    }
    assert!(
        !BOARD_JS.contains("if (from) form.querySelector"),
        "both ends set every time"
    );
}
