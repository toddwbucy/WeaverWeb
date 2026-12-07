//! **This agent's facts, as each turn carries them to Claude Code** (Spec
//! 2.16; the Planner's note of 2026-12-05 on the operator's ruling that Claude Code
//! be told what the application is, what the agent is and where it fits).
//! The app prompt (`src/claude/app-prompt.md`, given on the run's command
//! line) says what never changes; this note says what this agent is today, from
//! the store alone: its name, its confirmed deployment record (decoder,
//! adapter, context length), what it last reported loaded and its load
//! state, its state declaration, its saved loop and what it was assembled
//! from, its objects with their legs and tests, its drawn cards with their
//! legs (the board's cards with no code yet), where each object and drawn
//! card stands on the Loop page's board, and what is selected. It rides as
//! one named text after the person's own context, within the run's context
//! bound, and never enters the command line.
//!
//! **The order of cutting** (the Planner's brief of 2026-12-07): the note is
//! written in a fixed order and cut from its tail, so when room runs short
//! the selection's line goes first, then the drawn cards from the last by
//! name, then the objects from the last by name, then the loop, the state
//! declaration, the record and the agent's name last of all. An item's
//! place rides on the item's own lines and goes with it. No object or drawn
//! card past the bound is written. The objects come before the drawn cards
//! since an object is what a loop is assembled from and runs, and a drawn
//! card is only its card; the selection's line goes first since the
//! selected item's card already rides first in the run's context as a text
//! of its own.

use std::fmt::Write as _;

use crate::claude::asks::Context;
use crate::store::AgentId;
use crate::store::Store;

/// The note's name, as the run's standard input heads it.
pub const AGENT_TEXT: &str = "this agent, as Weaver Web knows it";

/// **The note's bound**, in bytes: past it the note is cut, saying so, so
/// an agent with many objects never crowds the person's own context out.
pub const AGENT_BOUND: usize = 32 << 10;

/// What the note says where no deployment record is confirmed.
pub const NO_RECORD: &str = "No deployment record is confirmed for this agent yet, so its decoder, adapter and context length are not known here.";

/// What the note says where no loop is saved.
pub const NO_LOOP: &str = "No loop is saved: the agent runs the default loop, which decodes the turn's text and ends the pass with that reply.";

/// **What the board's places mean**, said once before the items where the
/// board holds any object or drawn card: the units, the origin and which
/// way each coordinate grows (`src/surfaces/loop_board.rs` draws the board
/// with the gate's left edge at 0 and the frame's top near it), and that a
/// place is the centre of the item's symbol (migration `0050`).
pub const PLACES_SAID: &str = "Places on the Loop page's board are in the board's own drawing units: x counts rightward from the board's left edge, where the gate stands, and y counts downward from its top; each runs from 0 to 8000. A place is the centre of the item's symbol, where a person moved it. An item no person has placed stands where the board lays it out: the assembly's objects in calling order, then the other objects by name, then the drawn cards by name, one row each, top to bottom.";

/// What an item no person has placed says of its place.
pub const NOT_PLACED: &str =
    "  On the board: not placed by a person, so it stands where the board lays it out.";

/// **The least room the note is carried in**: where the person's own
/// context leaves less, the note is left out, and the send goes as the
/// person wrote it.
pub const AGENT_FLOOR: usize = 256;

/// **The note for the agent `id`**, `selected` the name of the object or
/// drawn card the person's selection names, if any, within `room`: the
/// bytes the run's context bound leaves beside the person's own context,
/// as the send's bound counts them (`claude_code::carried`). None where the room is under
/// [`AGENT_FLOOR`] beside the note's name.
pub async fn agent_context(
    store: &Store,
    id: &AgentId,
    selected: Option<&str>,
    room: usize,
) -> anyhow::Result<Option<Context>> {
    let bound = room.saturating_sub(AGENT_TEXT.len()).min(AGENT_BOUND);
    if bound < AGENT_FLOOR {
        return Ok(None);
    }
    let Some(row) = store.agent(id).await? else {
        anyhow::bail!("the agent a turn names is not in the register");
    };
    let mut text = String::new();
    let _ = writeln!(text, "Agent: {} ({}).", row.name, id.as_str());
    match row.load_state.as_deref() {
        Some("unloaded") => text.push_str("Load state: unloaded, in maintenance.\n"),
        Some(state) => {
            let _ = writeln!(text, "Load state: {state}.");
        }
        None => text.push_str("Load state: not read yet.\n"),
    }
    text.push('\n');
    let confirmed = match store.confirmed_setup_of_agent(id.as_str()).await? {
        Some(setup) => store.deployment_tuple(&setup.setup_id).await?,
        None => None,
    };
    match confirmed {
        Some(c) => {
            let t = &c.tuple;
            let model = |m: &crate::store::tuple::Model| {
                format!(
                    "{} at {}, {}",
                    m.repository,
                    m.commit.get(..12).unwrap_or(&m.commit),
                    m.choice
                )
            };
            let _ = writeln!(text, "Decoder: {}.", model(&t.decoder));
            match &t.adapter {
                Some(a) => {
                    let _ = writeln!(text, "Adapter: {}, scale {}.", model(&a.model), a.scale);
                }
                None => text.push_str("Adapter: none; the decoder runs its base alone.\n"),
            }
            let _ = writeln!(text, "Context length: {} tokens.", t.context_length);
            let _ = writeln!(text, "Turn context: {}.", t.turn_context);
        }
        None => {
            text.push_str(NO_RECORD);
            text.push('\n');
        }
    }
    match &row.tuple {
        Some(tuple) => {
            let _ = writeln!(text, "What it last reported loaded: {tuple}.");
        }
        None => text.push_str("What it last reported loaded: nothing reported yet.\n"),
    }
    text.push('\n');
    match store.declaration_named(&row.name).await? {
        Some(saved) => {
            let _ = writeln!(
                text,
                "State: a state declaration is saved under the agent's name ({}).",
                saved.de
            );
        }
        None => text.push_str("State: no state declaration is saved under the agent's name.\n"),
    }
    text.push('\n');
    match store.loop_head(id).await? {
        Some(head) => {
            let _ = write!(
                text,
                "Its loop: version {} saved, sha256 {}",
                head.version,
                head.sha256.get(..12).unwrap_or(&head.sha256)
            );
            match store.assembled_from(id, &head.sha256).await? {
                Some(objects) => {
                    let names: Vec<String> = objects
                        .iter()
                        .map(|(_, name, version)| format!("{name} version {version}"))
                        .collect();
                    let _ = writeln!(
                        text,
                        ", assembled from {} in calling order.",
                        names.join(", ")
                    );
                }
                None => text.push_str(", written as text, not assembled.\n"),
            }
        }
        None => {
            text.push_str(NO_LOOP);
            text.push('\n');
        }
    }
    text.push('\n');
    // **The drawn cards at their heads, then the objects** (CodeRabbit on
    // #369): the board's read of the drawn cards leaves out every name an
    // object version bears, so a drawn card whose object was saved is said
    // once, as the object. Read in this order, a card that becomes an object
    // between the two reads stands in both lists and never in neither, and
    // `said_once` keeps it as the object alone.
    let sketches = store.sketch_heads(id).await?;
    let heads = store.object_head_cards(id).await?;
    let objects: Vec<&str> = heads.iter().map(|h| h.name.as_str()).collect();
    let sketches = said_once(sketches, |k| k.name.as_str(), &objects);
    // **Each name's latest place**, by the board's own read.
    let places = store.places(id).await?;
    let place_of = |name: &str| {
        places
            .iter()
            .find(|p| p.name == name)
            .map(|p| format!("  On the board: placed at x {}, y {}.", p.x, p.y))
            .unwrap_or_else(|| NOT_PLACED.to_owned())
    };
    if !heads.is_empty() || !sketches.is_empty() {
        text.push_str(PLACES_SAID);
        text.push_str("\n\n");
    }
    if heads.is_empty() {
        text.push_str("Its objects: none yet.\n");
    } else {
        let _ = writeln!(
            text,
            "Its objects ({}), each at its newest version:",
            heads.len()
        );
        for h in &heads {
            // **The note stops at its bound**: no object past it is read.
            if text.len() > bound {
                break;
            }
            let (last, passed) = store.object_tested(&h.object_id).await?;
            let _ = writeln!(
                text,
                "- {} version {}, {}, from {} to {}. Legs (when | verb | noun | ask | keeps):",
                h.name,
                h.version,
                h.card.symbol.word(),
                h.card.from,
                h.card.to
            );
            for l in &h.card.legs {
                let _ = writeln!(
                    text,
                    "    {} | {} | {} | {} | {}",
                    l.when, l.verb, l.noun, l.ask, l.keeps
                );
            }
            let _ = writeln!(
                text,
                "  Test: {}",
                super::loop_page::tested_said(last.as_ref(), passed.as_ref())
            );
            text.push_str(&place_of(&h.name));
            text.push('\n');
        }
    }
    text.push('\n');
    if sketches.is_empty() {
        text.push_str("Its drawn cards: none.\n");
    } else {
        let _ = writeln!(
            text,
            "Its drawn cards ({}), each at its newest version: cards drawn on the board with no code yet, no Python and no test, until an object of the name is saved.",
            sketches.len()
        );
        for k in &sketches {
            // **The note stops at its bound**: no drawn card past it is
            // written.
            if text.len() > bound {
                break;
            }
            let _ = writeln!(
                text,
                "- {} version {}, {}, from {} to {}, no code yet. Legs (when | verb | noun | ask | keeps):",
                k.name,
                k.version,
                k.card.symbol.word(),
                k.card.from,
                k.card.to
            );
            for l in &k.card.legs {
                let _ = writeln!(
                    text,
                    "    {} | {} | {} | {} | {}",
                    l.when, l.verb, l.noun, l.ask, l.keeps
                );
            }
            text.push_str(&place_of(&k.name));
            text.push('\n');
        }
    }
    text.push('\n');
    match selected {
        Some(name) if sketches.iter().any(|k| k.name == name) => {
            let _ = writeln!(
                text,
                "Selected on the Loop page: the drawn card {name}, which has no code yet, whose card is in the context above."
            );
        }
        Some(object) => {
            let _ = writeln!(
                text,
                "Selected on the Loop page: the object {object}, whose card is in the context above."
            );
        }
        None => text.push_str("Selected on the Loop page: nothing.\n"),
    }
    Ok(Some(Context::Text {
        name: AGENT_TEXT.to_owned(),
        text: bounded(text, bound),
    }))
}

/// **The note within `bound`** bytes, cut at a character's boundary with a
/// line saying so.
pub fn bounded(mut text: String, bound: usize) -> String {
    const CUT: &str = "\n(The note is cut here, for room.)\n";
    if text.len() <= bound {
        return text;
    }
    let mut at = bound.saturating_sub(CUT.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text.truncate(at);
    text.push_str(CUT);
    text
}

/// **Each name said once**: the drawn cards whose name no object bears, in
/// their order. A drawn card read before its object was saved, and the
/// object read after, is said as the object.
fn said_once<S>(sketches: Vec<S>, name: impl Fn(&S) -> &str, objects: &[&str]) -> Vec<S> {
    sketches
        .into_iter()
        .filter(|k| !objects.contains(&name(k)))
        .collect()
}

#[cfg(test)]
mod said_once_tests {
    /// **A card that became an object between the two reads is said once,
    /// as the object**, and every other drawn card stays, in its order.
    ///
    /// Perturbation: hand the drawn cards back unfiltered, and
    /// `check_room` is said twice.
    #[test]
    fn a_card_that_became_an_object_between_the_reads_is_said_once() {
        let sketches = vec!["check_room", "greet", "route"];
        let kept = super::said_once(sketches, |k| k, &["check_room", "put_turn"]);
        assert_eq!(kept, ["greet", "route"]);
        let none: Vec<&str> = super::said_once(vec![], |k: &&str| k, &["x"]);
        assert!(none.is_empty());
    }
}
