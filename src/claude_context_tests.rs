//! conforms: web-the-note-carries-the-wires-and-the-work-list
//! conforms: web-a-selected-fixtures-contract-reaches-claude-code
//! conforms: web-the-note-carries-the-wires-numbers-and-ports
//! conforms: web-a-cards-asks-and-its-wires-agree
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The board reaches Claude Code** (`src/surfaces/claude_context.rs`;
//! Spec 2.16; the Planner's brief of 2026-12-07): the agent's facts carry
//! each drawn card at its newest version with its legs and no code yet,
//! where each object and drawn card stands on the board, a selected drawn
//! card as a drawn card, a drawn card whose object was saved once, as the
//! object, and the note within its bound, cut from its tail, the drawn
//! cards cut before the objects; the drawing's wires and its work list,
//! a drawn card's asks with their contracts and the ends its wires give
//! it, and a selected piece of the platform with its contracts (child 7);
//! each wire by its number and kind, the SPU's ports, whether the agent has
//! run, and each difference between a card's asks and its wires (the board
//! as the harness, child 6).
//! Each test runs on a store of its own with the
//! verbs' rig: an admin, the agent `karl`, and `bea` holding `operator` on
//! it, and reads the note as a send fills it. No name is a real one.

use crate::claude::asks::Context;
use crate::claude::run::CONTEXT_BOUND;
use crate::store::loop_object::NewObject;
use crate::store::loop_object::{Card, Symbol};
use crate::store::loop_place::Placed;
use crate::store::loop_text::Saved;
use crate::store::test_rows::move_to;
use crate::store::test_rows::save as save_object;
use crate::store::test_rows::wire;
use crate::store::test_rows::{card, draw};
use crate::store::{AgentId, Store};
use crate::surfaces::claude_context::{
    ADAPTER_NOT_YET, AGENT_TEXT, ENDS_BY_WIRES_SAID, HAS_RUN, NO_WIRES, NO_WORK, NOT_PLACED,
    NOT_RUN, PLACES_SAID, PORTS_SAID, STE100_NOT_YET, SYSTEM_PROMPT_DEFAULT, WIRE_COMMENT,
    WIRES_DIFFER, WIRES_SAID, WORK_SAID, agent_context, system_prompt_said,
};
use crate::verbs_tests::operated;

/// The note for `agent` with `selected`, in `room`, as its text.
async fn note(s: &Store, agent: &AgentId, selected: Option<&str>, room: usize) -> String {
    match agent_context(s, agent, selected, None, Default::default(), room)
        .await
        .unwrap()
    {
        Some(Context::Text { name, text }) => {
            assert_eq!(name, AGENT_TEXT);
            text
        }
        other => panic!("no note: {other:?}"),
    }
}

/// The note for `agent` with a piece of the platform selected.
async fn note_of_part(s: &Store, agent: &AgentId, part: &str) -> String {
    match agent_context(
        s,
        agent,
        None,
        Some(part),
        Default::default(),
        CONTEXT_BOUND,
    )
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
/// wires give it by the drafts' save's own rule (CodeRabbit on #384, round
/// 4): the lowest-numbered flow wire in and out, written as the saved card
/// writes them, `turn-in` and `turn-ends`, a read wire from state drawn
/// before its flow wire in never its start; code no step drew
/// said to save its next version under its own name. With nothing drawn
/// the note says there are no wires and nothing to code.
///
/// Perturbations: read no wires and no states, and the note holds
/// neither; take the first wire of any kind in drawn order, the gate
/// written `gate`, as before, and the bare step's ends read from state.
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
        ("state", "check_room", None),
        ("turn-in", "check_room", None),
        ("check_room", "keep_state", Some("yes")),
        ("check_room", "turn-ends", Some("no")),
    ] {
        let (_, acted) = wire(&s, &o.bea, &karl, from, to, label).await;
        assert_eq!(
            acted,
            crate::store::loop_diagram::Acted::Done,
            "{from} to {to}"
        );
    }
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(WIRES_SAID), "{said}");
    assert!(
        said.contains("- wire 2, a flow: from turn in to check_room\n"),
        "{said}"
    );
    assert!(
        said.contains("- wire 3, a flow: from check_room to keep_state, labelled yes\n"),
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
        check_lines.contains(&format!("{ENDS_BY_WIRES_SAID} from turn-in to keep_state. Its flow wires in: turn-in; out: keep_state, turn-ends.").as_str()),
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

/// A declaration saved under the name `karl`: a decoder carrying an
/// adapter, a classifier, and a store elected.
async fn declared(s: &Store) {
    let body = serde_json::json!({
        "name": "karl",
        "boxes": [{
            "models": [
                {"function": "decoder", "artifact": "dec.gguf", "format": "gguf",
                 "adapter": {
                    "artifact": "style.gguf",
                    "sha256": "0123456789abcdef".repeat(4),
                    "base_blake3": "f".repeat(64),
                    "scale": 0.5,
                 }},
                {"function": "classifier", "artifact": "cls.gguf", "format": "gguf"},
            ],
            "gpu": {"card": "card-0"},
        }],
        "sampler": {
            "temperature": 0.7,
            "top_k": 40,
            "top_p": 0.95,
            "seed": 1,
            "repetition_penalty": 1.1,
            "repetition_window": 64,
            "max_tokens_per_turn": 512,
            "context_capacity": 4096,
        },
        "store": "sqlite",
        "gate": {"tools": []},
        "prompt": null,
        "turn_context": "continuous",
        "residual_readout_election": false,
        "surprisal_election": false,
    });
    sqlx::query(
        "INSERT INTO declaration (declaration_ref, name, body, corpus_commit, \
         parent_declaration_id, lineage_root_id, version, what_moved, \
         the_one_thing_that_moved, author) \
         VALUES ('de-00000000000000ab', 'karl', $1, $2, NULL, NULL, 1, '{}', NULL, NULL)",
    )
    .bind(body)
    .bind(crate::declaration::render::CORPUS_COMMIT)
    .execute(&s.pool)
    .await
    .unwrap();
}

/// The lines under the SPU's ports' heading in `note`.
fn ports_of(note: &str) -> Vec<&str> {
    note.lines()
        .skip_while(|l| *l != PORTS_SAID)
        .skip(1)
        .take_while(|l| l.starts_with("- "))
        .collect()
}

/// **The note carries each wire by its number, its kind and its ends, and
/// the SPU's ports** (Spec 2.16; the board as the harness, child 6): a
/// flow, a call to the decoder's port, a write to state, a read from it and
/// the tee's wire, each with its number and the ask it is, and the order to
/// name each wire by its number in the code; the SPU's ports as the
/// declaration gives them, the decoder's solid with its adapter, the
/// adapter's and STE100's dashed with why, the classifier and residency
/// with no port; with no declaration, the decoder's and STE100's.
///
/// Perturbations: drop the wire's number, and no line names wire 2; say
/// every model's port solid, and the adapter's port is not dashed; leave
/// out the order to comment, and the note holds none.
#[tokio::test]
async fn the_note_carries_the_wires_numbers_and_ports() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(!said.contains(WIRE_COMMENT), "no wire, no order: {said}");
    assert_eq!(
        ports_of(&said),
        [
            "- the decoder's port, solid: the one port a call ends on, the decode ask. No declaration is read under the agent's name, so the board draws the decoder the record names.",
            format!("- STE100's port, dashed, not callable yet: {STE100_NOT_YET}.").as_str(),
            format!(
                "- residency, no port: {}.",
                crate::surfaces::loop_parts::RESIDENCY_AT_LOAD
            )
            .as_str(),
        ],
        "{said}"
    );

    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    for (from, to) in [
        ("turn-in", "check_room"),
        ("check_room", "spu.decoder"),
        ("check_room", "state"),
        ("state", "check_room"),
        ("tee", "state"),
        ("check_room", "turn-ends"),
    ] {
        wire(&s, &o.bea, &karl, from, to, None).await;
    }
    declared(&s).await;
    let said = whole(&s, &karl, None).await;
    let wires = &said[said.find(WIRES_SAID).expect("the wires") + WIRES_SAID.len()..];
    for line in [
        "- wire 1, a flow: from turn in to check_room\n",
        "- wire 2, a call, the decode ask: from check_room to the decoder\n",
        "- wire 3, a write, the write ask: from check_room to state\n",
        "- wire 4, a read, the read or recall ask: from state to check_room\n",
        "- wire 5, what the tee keeps: from the tee to state\n",
        "- wire 6, a flow: from check_room to turn ends\n",
    ] {
        assert!(wires.contains(line), "{line}: {said}");
    }
    assert!(wires.contains(WIRE_COMMENT), "{said}");
    assert_eq!(
        ports_of(&said),
        [
            "- the decoder's port, dec.gguf, solid: the one port a call ends on, the decode ask, under its adapter style.gguf.",
            format!(
                "- the adapter style.gguf's port, dashed, not callable yet: {ADAPTER_NOT_YET}."
            )
            .as_str(),
            format!("- STE100's port, dashed, not callable yet: {STE100_NOT_YET}.").as_str(),
            format!(
                "- the classifier cls.gguf, no port: {}.",
                crate::surfaces::loop_parts::CLASSIFIER_SCORING
            )
            .as_str(),
            format!(
                "- residency, no port: {}.",
                crate::surfaces::loop_parts::RESIDENCY_AT_LOAD
            )
            .as_str(),
        ],
        "{said}"
    );
}

/// **The note says where the agent has run** (Spec 2.16; the Planner's
/// answer of 2026-12-08): one the register's row has ever seen loaded, by a
/// load's loop or a tuple a load wrote, says so and asks Claude Code to
/// name what a drawn change touches before Assemble; one never seen loaded
/// says it has not run.
///
/// Perturbation: read the loop that ran alone and not the tuple, and the
/// agent with a tuple and no load's loop is said not to have run.
#[tokio::test]
async fn the_note_says_where_the_agent_has_run() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    // The rig's hello may have landed a tuple: start from a row that has
    // seen no load.
    sqlx::query(
        "UPDATE agent SET tuple = NULL, loop_ran = NULL, loop_ran_at = NULL WHERE agent_id = $1",
    )
    .bind(karl.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(NOT_RUN), "{said}");
    assert!(!said.contains(HAS_RUN), "{said}");

    sqlx::query("UPDATE agent SET tuple = $1 WHERE agent_id = $2")
        .bind(serde_json::json!({"decoder": "dec.gguf"}))
        .bind(karl.as_str())
        .execute(&s.pool)
        .await
        .unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(HAS_RUN), "a tuple a load wrote: {said}");

    sqlx::query(
        "UPDATE agent SET tuple = NULL, loop_ran = 'compiled', loop_ran_at = now() WHERE agent_id = $1",
    )
    .bind(karl.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(said.contains(HAS_RUN), "unloaded since: {said}");
    assert!(!said.contains(NOT_RUN), "{said}");
}

/// **A card's asks and its wires agree, or the work list names each
/// difference** (Spec 6.3 and 2.16; the board as the harness, child 6): a
/// drawn card asking `decode` with no call wire is said with its step, and
/// a write wire from a step whose card asks no `write`; once a call wire
/// stands and the write wire's step asks `write`, nothing is said.
///
/// Perturbation: build the work list with no wires, and the call wire
/// drawn still leaves the step's `decode` said as unwired.
#[tokio::test]
async fn the_work_list_names_where_a_cards_asks_and_its_wires_differ() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "keep_state", &card("none")).await;
    wire(&s, &o.bea, &karl, "keep_state", "state", None).await;
    let said = whole(&s, &karl, None).await;
    let work = &said[said.find(WORK_SAID).expect("the work list")..];
    let line = |name: &str| -> String {
        work.lines()
            .find(|l| l.starts_with(&format!("- {name}: ")))
            .unwrap_or_else(|| panic!("{name}: {said}"))
            .to_owned()
    };
    assert_eq!(
        line("check_room"),
        format!(
            "- check_room: drawn, no code yet; write its Python pair. {WIRES_DIFFER} check_room asks decode, but no call wire runs from it to the decoder's port."
        ),
        "{said}"
    );
    assert_eq!(
        line("keep_state"),
        format!(
            "- keep_state: drawn, no code yet; write its Python pair. {WIRES_DIFFER} keep_state asks decode, but no call wire runs from it to the decoder's port. wire 1, from keep_state to state is a write, but its card asks no write."
        ),
        "{said}"
    );

    wire(&s, &o.bea, &karl, "check_room", "spu.decoder", None).await;
    let said = whole(&s, &karl, None).await;
    let work = &said[said.find(WORK_SAID).expect("the work list")..];
    assert!(
        work.contains("- check_room: drawn, no code yet; write its Python pair.\n"),
        "agreed: {said}"
    );
}

/// **The app prompt carries the board's rules** (Spec 2.16; the board as
/// the harness, child 6): each wire's kind and number, the order to name a
/// wire by its number in a comment at its call, the SPU's one callable
/// port, the asks and the wires agreeing, the order where the agent has run
/// to name what a drawn change touches before Assemble, and a proposal's
/// wire ending on `spu.decoder` or `state`.
///
/// The label's rule, that a refused file is said, and the three
/// sentences on asks in comments, long strings and the way between objects
/// (the operator's walk of 2026-12-10).
///
/// Perturbations: leave the proposal's fixed ends out of the prompt, and it
/// names no `spu.decoder` end; leave the label's rule out, and "Only a flow
/// carries a label" is not found (measured 2026-12-10).
#[test]
fn the_app_prompt_carries_the_boards_rules() {
    let prompt = crate::claude::run::APP_PROMPT;
    for rule in [
        "Each wire has a number, which never changes and is never reused",
        "a **call** runs from a step to the SPU's decoder port. It is the `decode` ask.",
        "a **write** runs from a step to state.",
        "a **read** runs from state to a step.",
        "in a comment there, as `# wire 3`.",
        "The decoder's port is the only port of the SPU a wire ends on.",
        "The\n  work list names each difference",
        "Where the note says the agent has run",
        "proposal, `turn-ends`, `spu.decoder` or `state`",
        "Leave out the numbers: a wire takes its number\nwhen the operator accepts it.",
        // **The label's rule and a refusal said** (the operator's walk of
        // 2026-12-10, item 8; D5), and the three sentences of the
        // Planner's answers of 2026-12-10.
        "Only a flow carries a label: a way out",
        "so `yes`,\n`no room` and `retry-2` are labels and `decode, T=0` is not.",
        "A label on a call, a write\nor a read is left out, and the rest kept.",
        "A file Weaver Web refuses is said, with why, on the board, in your turn's\nbox and in your next turn's note",
        "so an ask written in a comment or a string\ncounts as made",
        "every line of a long string inside the function is\nindented too, or it counts as top level",
        "the only way\nbetween objects is state, one object's `write` and a later one's `read`.",
    ] {
        assert!(prompt.contains(rule), "{rule}");
    }
}

/// **The note names the system prompt saved in Weaver Web** (Spec 2.16,
/// 6.3; the operator's word of 2026-12-08): the shipped default where none
/// is saved, then the latest saved version by its number and full digest,
/// and never its text.
///
/// Perturbation (measured 2026-12-09): write the default's line whatever
/// is saved, and version 2 is not found.
#[tokio::test]
async fn the_note_names_the_saved_system_prompt() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl, None).await;
    assert!(
        said.contains(&format!("{SYSTEM_PROMPT_DEFAULT}\n")),
        "{said}"
    );
    let text = "Answer as the harbour master.";
    let later = "Answer as the harbour master, briefly.";
    use crate::store::system_prompt::SaveOutcome;
    use crate::store::system_prompt_tests::save;
    assert_eq!(
        save(&s, &o.bea, &karl, 0, text).await.1,
        SaveOutcome::Done(1)
    );
    assert_eq!(
        save(&s, &o.bea, &karl, 1, later).await.1,
        SaveOutcome::Done(2)
    );
    let said = whole(&s, &karl, None).await;
    let digest = crate::link::admin_service::sha256_hex(later.as_bytes());
    let line = system_prompt_said(Some((2, digest.as_str())));
    assert_eq!(
        line,
        format!("System prompt: version 2 saved in Weaver Web, sha256 {digest}.")
    );
    assert!(said.contains(&format!("{line}\n")), "{said}");
    assert!(!said.contains(SYSTEM_PROMPT_DEFAULT), "{said}");
    assert!(!said.contains("harbour master"), "never the text: {said}");
}

/// **An object's tests are said with each test's Python and time**: the
/// last test that is a pass is said as the pass, even where a failure
/// shares its millisecond; a failure after a pass names its own Python
/// beside the pass's; a version never passed names its last test's.
///
/// Perturbation: take the last test as the pass where the two share their
/// time, and a failure recorded in the pass's millisecond is said as a
/// pass.
#[test]
fn an_objects_tests_are_said_with_each_ones_python() {
    use crate::store::loop_object::Tested;
    use crate::surfaces::claude_context::tested_said;
    let at = chrono::Utc::now();
    let pass = Tested {
        state: "passed".into(),
        python: "3.15".into(),
        at,
    };
    let failed = Tested {
        state: "failed".into(),
        python: "3.14".into(),
        at,
    };
    assert_eq!(tested_said(None, None), "Never tested.");
    assert!(tested_said(Some(&pass), Some(&pass)).starts_with("Passed under Python 3.15, "));
    let said = tested_said(Some(&failed), Some(&pass));
    assert!(
        said.starts_with("Last test failed under Python 3.14, ")
            && said.contains("; last passed under Python 3.15, "),
        "{said}"
    );
    let said = tested_said(Some(&failed), None);
    assert!(
        said.starts_with("Last test failed under Python 3.14, ")
            && said.ends_with("; never passed."),
        "{said}"
    );
}

/// **The work list says a coded step by whether its code agrees** (Spec
/// 6.3, drawing against code): an object whose drawn step it agrees with
/// is drawn and coded; one whose step is drawn to another end is coded and
/// the code says otherwise, the difference named.
///
/// Perturbation: say every coded step agrees, and the second is drawn and
/// coded too.
#[tokio::test]
async fn the_work_list_says_whether_the_code_agrees_with_its_step() {
    use crate::surfaces::claude_context::{CODE_SAYS_OTHERWISE, DRAWN_AND_CODED};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "agreed", &card("none")).await;
    object(&s, &o.bea, &karl, "agreed").await;
    let mut to_state = card("none");
    to_state.to = "state".into();
    draw(&s, &o.bea, &karl, 0, "other", &to_state).await;
    object(&s, &o.bea, &karl, "other").await;
    let said = whole(&s, &karl, None).await;
    let work = &said[said.find(WORK_SAID).expect("the work list")..];
    assert!(
        work.contains(&format!("- agreed: {DRAWN_AND_CODED}.")),
        "{said}"
    );
    assert!(
        work.contains(&format!(
            "- other: {CODE_SAYS_OTHERWISE}: The step is drawn to state and coded to decoder."
        )),
        "{said}"
    );
}

/// **A drawn card's ends in words, in each of its four cases**: both
/// written, neither, the end alone and the start alone.
///
/// Perturbation (measured 2026-12-30): give the arm with the end alone the
/// other arm's words, and a card writing its end alone is said to start
/// there.
#[test]
fn a_drawn_cards_ends_are_said_in_each_case() {
    use crate::surfaces::claude_context::{ENDS_BY_WIRES, step_ends_said};
    assert_eq!(step_ends_said("turn-in", "reply"), "turn-in to reply");
    assert_eq!(step_ends_said("", ""), ENDS_BY_WIRES);
    assert_eq!(
        step_ends_said("", "reply"),
        "to reply, its start by its wires"
    );
    assert_eq!(
        step_ends_said("turn-in", ""),
        "from turn-in, its end by its wires"
    );
}
