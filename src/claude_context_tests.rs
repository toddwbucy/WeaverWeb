//! conforms: web-the-note-carries-the-wires-and-the-work-list
//! conforms: web-a-selected-fixtures-contract-reaches-claude-code
//!
//! **The board reaches Claude Code** (`src/surfaces/claude_context.rs`;
//! Spec 2.16; the Planner's brief of 2026-12-07): the agent's facts carry
//! each drawn card at its newest version with its legs and no code yet,
//! where each object and drawn card stands on the board, a selected drawn
//! card as a drawn card, a drawn card whose object was saved once, as the
//! object, and the note within its bound, cut from its tail, the drawn
//! cards cut before the objects; the drawing's wires and its work list,
//! a drawn card's asks with their contracts and the ends its wires give
//! it, and a selected piece of the platform with its contracts (child 7).
//! Each test runs on a store of its own with the
//! verbs' rig: an admin, the agent `karl`, and `bea` holding `operator` on
//! it, and reads the note as a send fills it. No name is a real one.

use crate::claude::asks::Context;
use crate::claude::run::CONTEXT_BOUND;
use crate::store::loop_diagram_tests::wire;
use crate::store::loop_object::NewObject;
use crate::store::loop_object::{Card, Symbol};
use crate::store::loop_object_tests::save as save_object;
use crate::store::loop_place::Placed;
use crate::store::loop_place_tests::move_to;
use crate::store::loop_sketch_tests::{card, draw};
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::surfaces::claude_context::{
    AGENT_TEXT, ENDS_BY_WIRES_SAID, NO_WIRES, NO_WORK, NOT_PLACED, PLACES_SAID, WIRES_SAID,
    WORK_SAID, agent_context,
};
use crate::verbs_tests::operated;

/// The note for `agent` with `selected`, in `room`, as its text.
async fn note(s: &Store, agent: &AgentId, selected: Option<&str>, room: usize) -> String {
    match agent_context(s, agent, selected, None, room).await.unwrap() {
        Some(Context::Text { name, text }) => {
            assert_eq!(name, AGENT_TEXT);
            text
        }
        other => panic!("no note: {other:?}"),
    }
}

/// The note for `agent` with a piece of the platform selected.
async fn note_of_part(s: &Store, agent: &AgentId, part: &str) -> String {
    match agent_context(s, agent, None, Some(part), CONTEXT_BOUND)
        .await
        .unwrap()
    {
        Some(Context::Text { text, .. }) => text,
        other => panic!("no note: {other:?}"),
    }
}

/// The note in the whole room a send can leave.
async fn whole(s: &Store, agent: &AgentId, selected: Option<&str>) -> String {
    note(s, agent, selected, CONTEXT_BOUND).await
}

/// An object `name` saved at version 1, its card the drawn card's.
async fn object(s: &Store, person: &str, agent: &AgentId, name: &str) {
    let drawn = card("none");
    let python = format!("def {name}(board, text):\n    board.turn([])\n");
    let test = format!("import {name}\n");
    let object = NewObject {
        name,
        card: &drawn,
        python: &python,
        test: &test,
        prompt_sha256: None,
    };
    assert_eq!(
        save_object(s, person, agent, 0, &object).await.2,
        Saved::Done { version: 1 }
    );
}

/// The lines of the item `name` in `note`: its head line and the indented
/// lines under it.
fn item<'a>(note: &'a str, name: &str) -> Vec<&'a str> {
    let head = format!("- {name} version ");
    let mut lines = note.lines().skip_while(|l| !l.starts_with(&head));
    let Some(first) = lines.next() else {
        return Vec::new();
    };
    std::iter::once(first)
        .chain(lines.take_while(|l| l.starts_with(' ')))
        .collect()
}

/// **A drawn card reaches the note** at its newest version: its name, its
/// version, its symbol, its two ends, each leg, and that it has no code
/// yet, under the drawn cards' heading; an earlier version is not said.
///
/// Perturbation (measured 2026-12-07): write no drawn card's lines under
/// the heading, and the note holds no `check_room`, and it fails.
#[tokio::test]
async fn a_drawn_card_reaches_the_note() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(said.contains("Its drawn cards: none.\n"), "{said}");
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 1, "check_room", &card("the turn's text")).await;
    let said = whole(&s, &karl, None).await;
    assert!(said.contains("Its objects: none yet.\n"), "{said}");
    assert!(said.contains("Its drawn cards (1), each at its newest version: cards drawn on the board with no code yet, no Python and no test, until an object of the name is saved.\n"), "{said}");
    let lines = item(&said, "check_room");
    assert_eq!(
        lines.first().copied(),
        Some(
            "- check_room version 2, process, from gate to decoder, no code yet. Legs (when | verb | noun | ask | keeps):"
        ),
        "{said}"
    );
    assert!(
        lines.contains(&"    always | put | noun-marked-5e2a | decode | the turn's text"),
        "{said}"
    );
    assert!(
        lines.contains(&"    always | end | pass | end | none"),
        "{said}"
    );
    assert!(!said.contains("check_room version 1"), "{said}");
}

/// **A placed item says its place**: an object and a drawn card a person
/// moved each say the latest place of their name, in the board's units,
/// the meaning of the units said once before the items; an item no person
/// placed says it stands where the board lays it out.
///
/// Perturbation (measured 2026-12-07): read no places, every item said as
/// not placed, and it fails.
#[tokio::test]
async fn a_placed_item_says_its_place() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn").await;
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "keep_state", &card("none")).await;
    for (name, x, y) in [
        ("put_turn", 1200, 340),
        ("put_turn", 1500, 360),
        ("check_room", 40, 7000),
    ] {
        assert_eq!(move_to(&s, &o.bea, &karl, name, x, y).await.1, Placed::Done);
    }
    let said = whole(&s, &karl, None).await;
    assert_eq!(said.matches(PLACES_SAID).count(), 1, "{said}");
    assert!(
        said.find(PLACES_SAID) < said.find("- put_turn version"),
        "{said}"
    );
    let placed = |name: &str| item(&said, name).last().map(|l| (*l).to_owned());
    assert_eq!(
        placed("put_turn").as_deref(),
        Some("  On the board: placed at x 1500, y 360.")
    );
    assert_eq!(
        placed("check_room").as_deref(),
        Some("  On the board: placed at x 40, y 7000.")
    );
    assert_eq!(placed("keep_state").as_deref(), Some(NOT_PLACED));
    assert!(!said.contains("x 1200"), "{said}");
}

/// **A drawn card that became an object is said once, as the object**:
/// once an object of a drawn card's name is saved, the note says the
/// object with its test and no drawn card of that name, and the name's
/// place rides on the object.
///
/// Perturbation (measured 2026-12-07): drop the board read's leaving out of
/// a name an object bears (`Store::sketch_heads`), and the note says
/// `put_turn` twice, once as a drawn card, and it fails.
#[tokio::test]
async fn a_drawn_card_that_became_an_object_is_said_once() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    assert_eq!(
        move_to(&s, &o.bea, &karl, "put_turn", 600, 200).await.1,
        Placed::Done
    );
    let said = whole(&s, &karl, None).await;
    assert!(said.contains("Its drawn cards (1)"), "{said}");
    object(&s, &o.bea, &karl, "put_turn").await;
    let said = whole(&s, &karl, None).await;
    assert_eq!(said.matches("- put_turn version").count(), 1, "{said}");
    assert!(said.contains("Its drawn cards: none.\n"), "{said}");
    let lines = item(&said, "put_turn");
    assert_eq!(
        lines.first().copied(),
        Some(
            "- put_turn version 1, process, from gate to decoder. Legs (when | verb | noun | ask | keeps):"
        ),
        "{said}"
    );
    assert!(lines.iter().any(|l| l.starts_with("  Test: ")), "{said}");
    assert_eq!(
        lines.last().copied(),
        Some("  On the board: placed at x 600, y 200.")
    );
    assert!(!said.contains("no code yet. Legs"), "{said}");
}

/// **A selected drawn card is said as selected, as a drawn card**, and a
/// selected object as an object.
///
/// Perturbation (measured 2026-12-07): say every selection as an object,
/// and the drawn card is said as the object `check_room`, and it fails.
#[tokio::test]
async fn a_selected_drawn_card_is_said_as_selected() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn").await;
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    let said = whole(&s, &karl, Some("check_room")).await;
    assert!(
        said.ends_with("Selected on the Loop page: the drawn card check_room, which has no code yet, whose card is in the context above.\n"),
        "{said}"
    );
    let said = whole(&s, &karl, Some("put_turn")).await;
    assert!(
        said.ends_with(
            "Selected on the Loop page: the object put_turn, whose card is in the context above.\n"
        ),
        "{said}"
    );
}

/// **The bound still holds, cut from the tail, the drawn cards cut before
/// the objects**: in a room that holds the note up to its drawn cards and no
/// further, the note is within the room, says it is cut, keeps the
/// object and its place, and holds no drawn card and no selection line.
///
/// Perturbations (measured 2026-12-07): hand the note back unbounded, and
/// it passes its room, and it fails; write the drawn cards before the
/// objects, and the object is cut where the drawn card stands, and it
/// fails.
#[tokio::test]
async fn the_bound_holds_with_drawn_cards_and_places() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn").await;
    for name in ["check_room", "keep_state", "read_state"] {
        draw(&s, &o.bea, &karl, 0, name, &card("none")).await;
        assert_eq!(
            move_to(&s, &o.bea, &karl, name, 100, 100).await.1,
            Placed::Done
        );
    }
    assert_eq!(
        move_to(&s, &o.bea, &karl, "put_turn", 900, 300).await.1,
        Placed::Done
    );
    let full = whole(&s, &karl, Some("check_room")).await;
    let at = full.find("Its drawn cards (3)").expect("the drawn cards");
    let bound = at + 40;
    let said = note(&s, &karl, Some("check_room"), AGENT_TEXT.len() + bound).await;
    assert!(said.len() <= bound, "{} past {bound}", said.len());
    assert!(
        said.ends_with("(The note is cut here, for room.)\n"),
        "{said}"
    );
    assert!(said.contains("- put_turn version 1"), "{said}");
    assert!(
        said.contains("  On the board: placed at x 900, y 300."),
        "{said}"
    );
    assert!(!said.contains("- check_room version"), "{said}");
    assert!(!said.contains("Selected on the Loop page"), "{said}");
}

/// A bare step's card: a symbol, no ends and no legs.
fn bare(symbol: Symbol) -> Card {
    Card {
        symbol,
        from: String::new(),
        to: String::new(),
        legs: Vec::new(),
    }
}

/// **The note carries the drawing's wires and its work list** (child 7):
/// each wire standing with its ends as the page says them and its label;
/// each step in its state against its code, the steps drawn and not coded
/// first, with the order to write one pair each; a drawn card's asks with
/// what answers each and its contracts; and for a bare step, the ends its
/// wires give it, turn in and turn ends written as gate; code no step drew
/// said to save its next version under its own name. With nothing drawn
/// the note says there are no wires and nothing to code.
///
/// Perturbation: read no wires and no states, and the note holds neither.
#[tokio::test]
async fn the_note_carries_the_wires_and_the_states() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(NO_WIRES), "{said}");
    assert!(said.contains(NO_WORK), "{said}");

    draw(&s, &o.bea, &karl, 0, "check_room", &bare(Symbol::Decision)).await;
    draw(&s, &o.bea, &karl, 0, "keep_state", &card("none")).await;
    object(&s, &o.bea, &karl, "put_turn").await;
    for (from, to, label) in [
        ("turn-in", "check_room", None),
        ("check_room", "keep_state", Some("yes")),
        ("check_room", "turn-ends", Some("no")),
    ] {
        wire(&s, &o.bea, &karl, from, to, label).await;
    }
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(WIRES_SAID), "{said}");
    assert!(said.contains("- from turn in to check_room\n"), "{said}");
    assert!(
        said.contains("- from check_room to keep_state, labelled yes\n"),
        "{said}"
    );
    assert!(said.contains(WORK_SAID), "{said}");
    let work = &said[said.find(WORK_SAID).unwrap()..];
    let at = |line: &str| {
        work.find(line)
            .unwrap_or_else(|| panic!("{line} in the work list: {said}"))
    };
    let check = at("- check_room: drawn, no asks or code yet; write its Python pair.");
    let keep = at("- keep_state: drawn, no code yet; write its Python pair.");
    let put = at("- put_turn: code no step drew;");
    // **An object saved before saves its next version** with no drawn step
    // (Spec 6.3; CodeRabbit on #370), and the note never says otherwise.
    assert!(
        work.contains("- put_turn: code no step drew; it stands as saved, and its next version may be saved under its own name.\n"),
        "{said}"
    );
    assert!(!said.contains("needs a drawn step"), "{said}");
    assert!(check < put && keep < put, "the steps to code first: {said}");

    let check_lines = item(&said, "check_room");
    assert!(check_lines.contains(&"  Asks: none drawn yet."), "{said}");
    assert!(
        check_lines.contains(&format!("{ENDS_BY_WIRES_SAID} from gate to keep_state. Its wires in: gate; out: keep_state, gate.").as_str()),
        "{said}"
    );
    let keep_lines = item(&said, "keep_state");
    assert!(
        keep_lines.iter().any(
            |l| l.starts_with("    decode: answered by the SPU's decoder")
                && l.contains("weaver-harness-spu-decode-contract")
        ),
        "{said}"
    );
}

/// **A selected piece of the platform reaches the facts with its
/// contracts** (Todd's walk of main, 2026-12-08, item 4): the note's
/// selection line names the piece and each contract behind it, and a send
/// tied to it carries the piece's contract card first, built by the server
/// from its own copies; a piece not on the board is refused.
///
/// Perturbation: say nothing selected for a piece, and the note names no
/// contract.
#[tokio::test]
async fn a_selected_fixtures_contract_reaches_the_facts() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = note_of_part(&s, &karl, "gate").await;
    assert!(
        said.contains("Selected on the Loop page: the gate"),
        "{said}"
    );
    assert!(said.contains("- weaver-gate-world-contract: "), "{said}");
    assert!(said.contains("- weaver-harness-gate-contract: "), "{said}");

    let asked = crate::surfaces::claude_code_pages::send_ask(
        "What crosses here?".to_owned(),
        "",
        "",
        "",
        "gate",
        Some(o.karl.clone()),
    )
    .unwrap();
    let crate::claude::asks::ConsoleAsk::Claude(crate::claude::asks::Ask::Send { context, .. }) =
        asked
    else {
        panic!("a send: {asked:?}");
    };
    assert_eq!(
        crate::surfaces::claude_code_pages::part_of(&context),
        Some("gate")
    );
    match &context[0] {
        Context::Text { text, .. } => {
            assert!(text.contains("weaver-gate-world-contract"), "{text}");
        }
        other => panic!("the card first: {other:?}"),
    }
    assert!(
        crate::surfaces::claude_code_pages::send_ask("x".to_owned(), "", "", "", "kitchen", None)
            .is_err()
    );
}
