//! **This agent's facts, as each turn carries them to Claude Code** (Spec
//! 2.16; the Planner's note of 2026-12-05 on the operator's ruling that Claude Code
//! be told what the application is, what the agent is and where it fits).
//! The app prompt (`src/claude/app-prompt.md`, given on the run's command
//! line) says what never changes; this note says what this agent is today, from
//! the store alone: its name, its confirmed deployment record (decoder,
//! adapter, context length), what it last reported loaded and its load
//! state, its state declaration, its saved loop and what it was assembled
//! from, its objects with their legs and tests, and what is selected. It
//! rides as one named text after the person's own context, within the
//! run's context bound, and never enters the command line.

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

/// **The least room the note is carried in**: where the person's own
/// context leaves less, the note is left out, and the send goes as the
/// person wrote it.
pub const AGENT_FLOOR: usize = 256;

/// **The note for the agent `id`**, `selected` the object the person's
/// selection names, if any, within `room`: the bytes the run's context
/// bound leaves beside the person's own context, as the send's bound counts
/// them (`claude_code::carried`). None where the room is under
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
    let heads = store.object_head_cards(id).await?;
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
        }
    }
    text.push('\n');
    match selected {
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
