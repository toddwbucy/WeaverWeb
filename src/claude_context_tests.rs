//! conforms: web-the-note-says-what-a-step-can-call-and-whether-the-agent-has-run
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The agent's facts reach Claude Code** (`src/surfaces/claude_context.rs`;
//! Spec 2.16): the saved loop, the system prompt and the prepared state named,
//! what a step can call of the SPU, whether the agent has run, and the note
//! within its bound, cut from its tail. Each test runs on a store of its own
//! with the verbs' rig: an admin, the agent `karl`, and `bea` holding
//! `operator` on it, and reads the note as a send fills it. No name is a real
//! one.

use crate::claude::asks::Context;
use crate::claude::run::CONTEXT_BOUND;
use crate::store::{AgentId, Store};
use crate::surfaces::claude_context::{
    AGENT_TEXT, CALLS_SAID, HAS_RUN, NO_LOOP, NOT_RUN, RESIDENCY_AT_LOAD, STE100_NOT_YET,
    SYSTEM_PROMPT_DEFAULT, agent_context, system_prompt_said,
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

/// **The bound holds, cut from the tail**: in a room that ends within the
/// system prompt's line, the note is within the room, says it is cut, keeps
/// the agent's name and its loop's line, and holds no selection line.
///
/// Perturbation: hand the note back unbounded, and it passes its room.
#[tokio::test]
async fn the_bound_holds_cut_from_the_tail() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let full = whole(&s, &karl).await;
    assert!(full.ends_with("Selected: nothing.\n"), "{full}");
    let bound = full.find(SYSTEM_PROMPT_DEFAULT).expect("the prompt's line") + 40;
    let said = note(&s, &karl, AGENT_TEXT.len() + bound).await;
    assert!(said.len() <= bound, "{} past {bound}", said.len());
    assert!(
        said.ends_with("(The note is cut here, for room.)\n"),
        "{said}"
    );
    assert!(said.contains("Agent: karl ("), "{said}");
    assert!(said.contains(NO_LOOP), "{said}");
    assert!(!said.contains("Selected: "), "{said}");
}

/// The lines under the calls' heading in `note`.
fn calls_of(note: &str) -> Vec<&str> {
    note.lines()
        .skip_while(|l| *l != CALLS_SAID)
        .skip(1)
        .take_while(|l| l.starts_with("- "))
        .collect()
}

/// **The note says what a step can call of the SPU** (Spec 2.16 and 6.3):
/// the decoder, which the decode ask calls; STE100, not callable yet, with
/// why; and residency, which no ask names.
///
/// Perturbation: say STE100 callable, and its line is not found.
#[tokio::test]
async fn the_note_says_what_a_step_can_call() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = whole(&s, &karl).await;
    assert_eq!(
        calls_of(&said),
        [
            "- the decoder: the decode ask calls it.",
            format!("- STE100, not callable yet: {STE100_NOT_YET}.").as_str(),
            format!("- residency, no ask reaches it: {}.", RESIDENCY_AT_LOAD).as_str(),
        ],
        "{said}"
    );
}

/// **The note says where the agent has run** (Spec 2.16; the Planner's
/// answer of 2026-12-08): one the register's row has ever seen loaded, by a
/// load's loop or a tuple a load wrote, says so and asks Claude Code to
/// name what a change touches before its install; one never seen loaded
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

/// **The app prompt says how the loop is changed** (Spec 2.16): the whole
/// file is written, from the loop as it stands, and a drawing file is
/// refused.
///
/// Perturbation: leave the drawing file's line out of the prompt, and it is
/// not found.
#[test]
fn the_app_prompt_says_how_the_loop_is_changed() {
    let prompt = crate::claude::run::APP_PROMPT;
    for rule in [
        "- `loop.py`, the whole wire file;",
        "ask the operator for its text before you change it.",
        "Write the whole file.",
        "A file `proposed-diagram.json` is refused, and your\n  turn on the page says so.",
        "Where the note says that the agent has run",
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
