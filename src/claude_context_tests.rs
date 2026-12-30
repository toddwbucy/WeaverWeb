//! conforms: web-the-note-names-the-objects-and-the-steps-without-code
//! conforms: web-the-note-says-what-a-step-can-call-and-whether-the-agent-has-run
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The agent's facts reach Claude Code** (`src/surfaces/claude_context.rs`;
//! Spec 2.16): each object at its head with its legs, asks and last test,
//! then each step with no code yet from an earlier drawing with the ends its
//! wires give it, a step whose object was saved said once, as the object, and
//! the note within its bound, cut from its tail, the steps cut before the
//! objects; no wire, place or proposal; what a step can call of the SPU and
//! whether the agent has run. No page draws a step, so the rows are laid
//! through the store. Each test runs on a store of its own with the
//! verbs' rig: an admin, the agent `karl`, and `bea` holding `operator` on
//! it, and reads the note as a send fills it. No name is a real one.

use crate::claude::asks::Context;
use crate::claude::run::CONTEXT_BOUND;
use crate::store::loop_object::NewObject;
use crate::store::loop_object::{Card, Symbol};
use crate::store::loop_text::Saved;
use crate::store::test_rows::save as save_object;
use crate::store::test_rows::wire;
use crate::store::test_rows::{card, draw};
use crate::store::{AgentId, Store};
use crate::surfaces::claude_context::{
    ADAPTER_NOT_YET, AGENT_TEXT, CALLS_SAID, ENDS_BY_WIRES_SAID, HAS_RUN, NO_STEPS, NOT_RUN,
    STE100_NOT_YET, SYSTEM_PROMPT_DEFAULT, agent_context, steps_said, system_prompt_said,
};
use crate::verbs_tests::operated;

/// The note for `agent`, in `room`, as its text.
async fn note(s: &Store, agent: &AgentId, room: usize) -> String {
    match agent_context(s, agent, Default::default(), room)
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

/// The note in the whole room a send can leave.
async fn whole(s: &Store, agent: &AgentId) -> String {
    note(s, agent, CONTEXT_BOUND).await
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

/// **A step with no code reaches the note** at its newest version: its name,
/// its version, its symbol, its two ends, each leg, and that it has no code
/// yet, under the steps' heading, which says an object can be saved under
/// its name; an earlier version is not said.
///
/// Perturbation: write no step's lines under the heading, and the note holds
/// no `check_room`, and it fails.
#[tokio::test]
async fn a_step_with_no_code_reaches_the_note() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl).await;
    assert!(said.contains(&format!("{NO_STEPS}\n")), "{said}");
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 1, "check_room", &card("the turn's text")).await;
    let said = whole(&s, &karl).await;
    assert!(said.contains("Its objects: none yet.\n"), "{said}");
    assert!(
        said.contains("Its steps with no code yet (1), from an earlier drawing: an object can be saved under each of these names.\n"),
        "{said}"
    );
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

/// **A step that became an object is said once, as the object**: once an
/// object of a step's name is saved, the note says the object with its test
/// and no step of that name.
///
/// Perturbation: drop the leaving out of a name an object bears
/// (`Store::sketch_heads` and `said_once`), and the note says `put_turn`
/// twice.
#[tokio::test]
async fn a_step_that_became_an_object_is_said_once() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let said = whole(&s, &karl).await;
    assert!(said.contains(&steps_said(1)), "{said}");
    object(&s, &o.bea, &karl, "put_turn").await;
    let said = whole(&s, &karl).await;
    assert_eq!(said.matches("- put_turn version").count(), 1, "{said}");
    assert!(said.contains(NO_STEPS), "{said}");
    let lines = item(&said, "put_turn");
    assert_eq!(
        lines.first().copied(),
        Some(
            "- put_turn version 1, process, from gate to decoder. Legs (when | verb | noun | ask | keeps):"
        ),
        "{said}"
    );
    assert!(lines.iter().any(|l| l.starts_with("  Test: ")), "{said}");
    assert!(!said.contains("no code yet. Legs"), "{said}");
}

/// **The bound still holds, cut from the tail, the steps cut before the
/// objects**: in a room that holds the note up to its steps and no further,
/// the note is within the room, says it is cut, keeps the object and holds no
/// step and no selection line.
///
/// Perturbations: hand the note back unbounded, and it passes its room; write
/// the steps before the objects, and the object is cut where the step stands.
#[tokio::test]
async fn the_bound_holds_with_objects_and_steps() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn").await;
    for name in ["check_room", "keep_state", "read_state"] {
        draw(&s, &o.bea, &karl, 0, name, &card("none")).await;
    }
    let full = whole(&s, &karl).await;
    assert!(full.ends_with("Selected: nothing.\n"), "{full}");
    let at = full.find(&steps_said(3)).expect("the steps");
    let bound = at + 40;
    let said = note(&s, &karl, AGENT_TEXT.len() + bound).await;
    assert!(said.len() <= bound, "{} past {bound}", said.len());
    assert!(
        said.ends_with("(The note is cut here, for room.)\n"),
        "{said}"
    );
    assert!(said.contains("- put_turn version 1"), "{said}");
    assert!(!said.contains("- check_room version"), "{said}");
    assert!(!said.contains("Selected: "), "{said}");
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

/// **A step's empty ends are said as its wires give them** (CodeRabbit on
/// #384, rounds 4 and 5), by the drafts' save's own rule: the
/// lowest-numbered flow wire in and out, written as the saved card writes
/// them, `turn-in` and `turn-ends`, never `gate`, a read wire from state
/// drawn before the flow wire in never the start. The note says no wire, no
/// work list, no place and no proposal, since no page draws.
///
/// Perturbations: take the first wire of any kind in drawn order, and the
/// step's start is read from state; say the gate's ends as `gate`, and the
/// ends line is not found.
#[tokio::test]
async fn a_steps_empty_ends_are_said_as_its_wires_give_them() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &bare(Symbol::Decision)).await;
    draw(&s, &o.bea, &karl, 0, "keep_state", &card("none")).await;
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
    let said = whole(&s, &karl).await;
    let check_lines = item(&said, "check_room");
    assert!(check_lines.contains(&"    none yet"), "{said}");
    assert!(check_lines.contains(&"  Asks: none yet."), "{said}");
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
    for gone in [
        "- wire ",
        "work list",
        "board",
        "placed at",
        "proposed-diagram",
    ] {
        assert!(!said.contains(gone), "{gone}: {said}");
    }
}

/// **A step a save would refuse is not offered for one** (a name kept from
/// before a step was never named for a fixed piece): the note leaves it out
/// of the steps and says the save's own sentence.
///
/// Perturbation: list every step, and the heading counts two and offers
/// `tee`.
#[tokio::test]
async fn a_step_named_for_a_fixed_piece_is_said_with_why() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "greet", &card("none")).await;
    // The store's write refuses the name now, so the older row is laid as it
    // was saved, a copy of greet's under the word.
    sqlx::query(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), agent_id, 'tee', 1, card, card_sha256, saved_by FROM loop_sketch",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let said = whole(&s, &karl).await;
    assert!(said.contains(&steps_said(1)), "{said}");
    assert!(item(&said, "tee").is_empty(), "{said}");
    let why = crate::store::loop_object::fixed_piece_name("tee");
    assert!(said.contains(&format!("{why}\n")), "{said}");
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

/// The lines under the calls' heading in `note`.
fn calls_of(note: &str) -> Vec<&str> {
    note.lines()
        .skip_while(|l| *l != CALLS_SAID)
        .skip(1)
        .take_while(|l| l.starts_with("- "))
        .collect()
}

/// **The note says what a step can call of the SPU** (Spec 2.16 and 6.3),
/// from the declaration saved under the agent's name: the decoder, which the
/// decode ask calls, with its adapter; the adapter and STE100 not callable
/// yet, each with why; the classifier and residency, which no ask names; with
/// no declaration, the record's decoder and STE100. No line says a port is
/// solid or dashed, or names a board.
///
/// Perturbations: say the adapter callable, and its line is not found; read
/// no declaration, and the decoder is not named.
#[tokio::test]
async fn the_note_says_what_a_step_can_call() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let residency = format!(
        "- residency, no ask reaches it: {}.",
        crate::surfaces::loop_parts::RESIDENCY_AT_LOAD
    );
    let ste100 = format!("- STE100, not callable yet: {STE100_NOT_YET}.");
    let said = whole(&s, &karl).await;
    assert_eq!(
        calls_of(&said),
        [
            "- the decoder: the decode ask calls it. No declaration is read under the agent's name, so it is the decoder the record names.",
            ste100.as_str(),
            residency.as_str(),
        ],
        "{said}"
    );

    declared(&s).await;
    let said = whole(&s, &karl).await;
    assert_eq!(
        calls_of(&said),
        [
            "- the decoder dec.gguf: the decode ask calls it, under its adapter style.gguf.",
            format!("- the adapter style.gguf, not callable yet: {ADAPTER_NOT_YET}.").as_str(),
            ste100.as_str(),
            format!(
                "- the classifier cls.gguf, no ask reaches it: {}.",
                crate::surfaces::loop_parts::CLASSIFIER_SCORING
            )
            .as_str(),
            residency.as_str(),
        ],
        "{said}"
    );
    for gone in ["solid", "dashed", "board", "port"] {
        assert!(
            !calls_of(&said).iter().any(|l| l.contains(gone)),
            "{gone}: {said}"
        );
    }
}

/// **The note says where the agent has run** (Spec 2.16; the Planner's
/// answer of 2026-12-08): one the register's row has ever seen loaded, by a
/// load's loop or a tuple a load wrote, says so and asks Claude Code to
/// name what a change touches before Assemble; one never seen loaded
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
    let said = whole(&s, &karl).await;
    assert!(said.contains(NOT_RUN), "{said}");
    assert!(!said.contains(HAS_RUN), "{said}");

    sqlx::query("UPDATE agent SET tuple = $1 WHERE agent_id = $2")
        .bind(serde_json::json!({"decoder": "dec.gguf"}))
        .bind(karl.as_str())
        .execute(&s.pool)
        .await
        .unwrap();
    let said = whole(&s, &karl).await;
    assert!(said.contains(HAS_RUN), "a tuple a load wrote: {said}");

    sqlx::query(
        "UPDATE agent SET tuple = NULL, loop_ran = 'compiled', loop_ran_at = now() WHERE agent_id = $1",
    )
    .bind(karl.as_str())
    .execute(&s.pool)
    .await
    .unwrap();
    let said = whole(&s, &karl).await;
    assert!(said.contains(HAS_RUN), "unloaded since: {said}");
    assert!(!said.contains(NOT_RUN), "{said}");
}

/// **The app prompt says which objects Claude Code may work on** (Spec 2.16):
/// no new object can be made, a drawing file is refused, and the
/// rules a draft is held to stay: an ask in a comment or a string counts as
/// made, a long string's lines are indented, and the only way between objects
/// is state (the operator's walk of 2026-12-10).
///
/// Perturbation: leave the drawing file's line out of the prompt, and it is
/// not found.
#[test]
fn the_app_prompt_says_which_objects_may_be_worked_on() {
    let prompt = crate::claude::run::APP_PROMPT;
    for rule in [
        "Your work is on the objects that this loop has.",
        "**No new object can be made here.**",
        "A file `proposed-diagram.json` is refused, and your\n  turn on the page says so.",
        "Where the note says that the agent has run",
        "so an ask written in a comment or a string\ncounts as made",
        "every line of a long string inside the function is\nindented too, or it counts as top level",
        "the only way\nbetween objects is state, one object's `write` and a later one's `read`.",
    ] {
        assert!(prompt.contains(rule), "{rule}");
    }
    assert!(!prompt.contains("The board comes first"), "{prompt}");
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
    let said = whole(&s, &karl).await;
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
    let said = whole(&s, &karl).await;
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

/// **A step's ends in words, in each of its four cases**: both
/// written, neither, the end alone and the start alone.
///
/// Perturbation (measured 2026-12-30): give the arm with the end alone the
/// other arm's words, and a card writing its end alone is said to start
/// there.
#[test]
fn a_steps_ends_are_said_in_each_case() {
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
